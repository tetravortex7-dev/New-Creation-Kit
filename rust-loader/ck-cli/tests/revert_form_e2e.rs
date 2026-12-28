use ck_document::{
    CancelControl, Command as DocCommand, CommandOutput, Document, DocumentConfig, Error,
    LoadProfile, OpenRequest, PendingChangesQuery, PluginInput,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("revert-e2e-{label}-{}-{seq}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn record(tag: &[u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        tag.as_slice(),
        &[0; 12],
        body.as_slice(),
    ]
    .concat()
}

fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x2000u32.to_le_bytes(),
    ]
    .concat();
    let mut body = sub(b"HEDR", &hedr);
    for m in masters {
        body.extend(sub(b"MAST", m));
        body.extend(sub(b"DATA", &[0; 8]));
    }
    record(b"TES4", 0, flags, &body)
}

fn base_bytes() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let g1 = record(b"GLOB", 0x00000810, 0, &sub(b"EDID", b"GlobOne\0"));
    let f1 = record(
        b"FLST",
        0x00000820,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0x1, 4, &[]),
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

fn light_bytes() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"LightAlpha\0"));
    [tes4(0x201, 1, &[]), group(b"KYWD", &[k1])].concat()
}

fn multi_form_mod_bytes(include_light_master: bool, include_extra_records: bool) -> Vec<u8> {
    let mut masters: Vec<&[u8]> = vec![b"Base.esm\0"];
    let slot2_raw = if include_light_master {
        masters.push(b"Light.esl\0");
        0x01000801u32
    } else {
        0x00000802u32
    };
    let own_high = (masters.len() as u32) << 24;
    let flst_a = record(
        b"FLST",
        own_high | 0x00000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &slot2_raw.to_le_bytes()),
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        own_high | 0x00000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    if !include_extra_records {
        return [tes4(0, 2, &masters), group(b"FLST", &[flst_a, flst_b])].concat();
    }
    let clean_flst = record(
        b"FLST",
        own_high | 0x00000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let named_flst = record(
        b"FLST",
        own_high | 0x00000804,
        0,
        &[
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let own_kywd = record(
        b"KYWD",
        own_high | 0x00000805,
        0,
        &sub(b"EDID", b"OwnKywd\0"),
    );
    [
        tes4(0, 5, &masters),
        group(b"KYWD", &[own_kywd]),
        group(b"FLST", &[flst_a, flst_b, clean_flst, named_flst]),
    ]
    .concat()
}

fn q(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn run_script(dir: &Path, name: &str, lines: &[String]) -> (bool, String, String) {
    let script = dir.join(name);
    fs::write(&script, lines.join("\n")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .arg("--document-script")
        .arg(&script)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn parse_field<'a>(line: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    line.split_ascii_whitespace()
        .find_map(|tok| tok.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("missing {key}= in {line}"))
}

#[test]
fn cli_e2e_revert_form_selective_undo_redo_views_and_refusals() {
    let dir = ScratchDir::new("lifecycle");
    let base = dir.path().join("Base.esm");
    let light = dir.path().join("Light.esl");
    let child = dir.path().join("Mod.esp");
    let original_bytes = multi_form_mod_bytes(true, true);
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&light, light_bytes()).unwrap();
    fs::write(&child, &original_bytes).unwrap();

    let lines = vec![
        "expect_err revert-form 0:0 mod.esp:000801".into(),
        format!(
            "open active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "expect_err revert-form 1:0".into(),
        "expect_err revert-form 1:0 missing.esp:000801".into(),
        "expect_err revert-form 1:0 base.esm:000801".into(),
        "expect_err revert-form 1:0 mod.esp:000804".into(),
        "expect_err revert-form 1:0 mod.esp:000805".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "replace 1:1 mod.esp:000801 0 2".into(),
        "replace 1:2 mod.esp:000801 1 3".into(),
        "replace 1:3 mod.esp:000801 2 1".into(),
        "replace 1:4 mod.esp:000802 0 1".into(),
        "replace 1:5 mod.esp:000802 2 0".into(),
        "replace 1:6 mod.esp:000803 0 1".into(),
        "undo 1:7".into(),
        "select 1:8 mod.esp:000801".into(),
        "changes 1:8 limit=2".into(),
        "revert-form 1:8 mod.esp:000803".into(),
        "expect_err revert-form 1:7 mod.esp:000801".into(),
        "expect_err revert-form 1:8 base.esm:000820".into(),
        "expect_err revert-form 1:8 mod.esp:000804".into(),
        "status".into(),
        "changes-next limit=2".into(),
        "revert-form 1:8 mod.esp:000801".into(),
        "status".into(),
        "expect_err inspect".into(),
        "expect_err changes-next".into(),
        "expect_err redo 1:9".into(),
        "slots mod.esp:000801".into(),
        "slots mod.esp:000802".into(),
        "changes 1:9".into(),
        "inspect 1:9 mod.esp:000801".into(),
        "incoming 1:9 light.esl:000801".into(),
        "undo 1:9".into(),
        "status".into(),
        "slots mod.esp:000801".into(),
        "changes 1:10".into(),
        "redo 1:10".into(),
        "status".into(),
        "slots mod.esp:000801".into(),
        "revert-form 1:11 mod.esp:000802".into(),
        "status".into(),
        "changes 1:12".into(),
        format!("open {} {} {}", q(&base), q(&light), q(&child)),
        "expect_err revert-form 2:0 mod.esp:000801".into(),
        "close".into(),
        "expect_err revert-form 0:1 mod.esp:000801".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "lifecycle.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=NoDocument"));
    assert!(stdout.contains("error=InvalidSelection"));
    assert!(stdout.contains("error=FormNotFound"));
    assert!(stdout.contains("error=Edit reason=NotActiveOwnDefinition"));
    assert!(stdout.contains("error=Edit reason=IncompleteSchema"));
    assert!(stdout.contains("error=Edit reason=NoActiveFile"));
    assert!(stdout.contains("error=Edit reason=NoHistory"));
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains("error=StaleHandle"));
    assert!(stdout.contains("error=StaleCursor"));
    assert!(stdout.contains(
        "cmd=revert-form status=ok generation=1 edit_sequence=8 form=mod.esp:000803 reverted_slots=0 dirty=true changes=5 undo_depth=6 redo_depth=1"
    ));
    assert!(stdout.contains(
        "cmd=revert-form status=ok generation=1 edit_sequence=9 form=mod.esp:000801 reverted_slots=3 dirty=true changes=2 undo_depth=7 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=slots form=mod.esp:000801 count=4 raw=[00000801,00000810,01000801,00000820]"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000802 count=3 raw=[00000801,00000801,00000820]")
    );
    assert!(
        stdout.contains("cmd=inspect_slots total=4 offset=0 returned=4 has_more=false modified=0")
    );
    assert!(stdout.contains(
        "cmd=incoming_ref source_row=5 source=mod.esp:000801 source_class=regular source_scope=PartialFormList source_winner_plugin=mod.esp source_edid=unavailable(not_in_schema) slot=2 raw=01000801 original_raw=01000801 modified=false"
    ));
    assert!(
        stdout.contains("cmd=undo status=ok generation=1 edit_sequence=10 dirty=true changes=5")
    );
    assert!(stdout.contains(
        "cmd=slots form=mod.esp:000801 count=4 raw=[01000801,00000820,00000810,00000820]"
    ));
    assert!(stdout.contains(
        "cmd=redo status=ok generation=1 edit_sequence=11 dirty=true changes=2 undo_depth=7 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=revert-form status=ok generation=1 edit_sequence=12 form=mod.esp:000802 reverted_slots=2 dirty=false changes=0 undo_depth=8 redo_depth=0"
    ));
    assert_eq!(fs::read(&child).unwrap(), original_bytes);
}

#[test]
fn cli_e2e_revert_form_exact_namespaces_spaces_and_equals() {
    let dir = ScratchDir::new("namespaces");
    let base = dir.path().join("Base.esm");
    let plain_mod = dir.path().join("Mod.esp");
    let space_mod = dir.path().join(" Mod.esp");
    let eq_mod = dir.path().join("A=B.esp");
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&plain_mod, multi_form_mod_bytes(false, false)).unwrap();
    fs::write(&space_mod, multi_form_mod_bytes(false, false)).unwrap();
    fs::write(&eq_mod, multi_form_mod_bytes(false, false)).unwrap();

    let lines = vec![
        format!(
            "open \"active= Mod.esp\" {} {} {}",
            q(&base),
            q(&plain_mod),
            q(&space_mod)
        ),
        "replace 1:0 \" Mod.esp:000801\" 0 1".into(),
        "replace 1:1 \" Mod.esp:000801\" 1 2".into(),
        "expect_err revert-form 1:2 Mod.esp:000801".into(),
        "revert-form 1:2 \" MOD.ESP:000801\"".into(),
        "status".into(),
        format!("open discard active=A=B.esp {} {}", q(&base), q(&eq_mod)),
        "replace 2:0 A=B.esp:000801 0 1".into(),
        "revert-form 2:1 A=B.esp:000801".into(),
        "status".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "namespaces.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=Edit reason=NotActiveOwnDefinition"));
    assert!(stdout.contains(
        "cmd=revert-form status=ok generation=1 edit_sequence=3 form= mod.esp:000801 reverted_slots=2 dirty=false changes=0 undo_depth=3 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=revert-form status=ok generation=2 edit_sequence=2 form=a=b.esp:000801 reverted_slots=1 dirty=false changes=0 undo_depth=2 redo_depth=0"
    ));
}

#[test]
fn cli_e2e_revert_form_save_as_and_reopen_exact_byte_diff() {
    let dir = ScratchDir::new("save-reopen");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    let original_bytes = multi_form_mod_bytes(false, false);
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&child, &original_bytes).unwrap();

    let lines = vec![
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "replace 1:1 mod.esp:000801 0 2".into(),
        "replace 1:2 mod.esp:000801 1 3".into(),
        "replace 1:3 mod.esp:000801 2 0".into(),
        "replace 1:4 mod.esp:000802 0 1".into(),
        "replace 1:5 mod.esp:000802 2 0".into(),
        "revert-form 1:6 mod.esp:000801".into(),
        "changes 1:7".into(),
        format!("save_as 1:7 {} saved-after-revert", q(dir.path())),
        "undo 1:7".into(),
        format!("save_as 1:8 {} saved-after-undo", q(dir.path())),
        "redo 1:8".into(),
        format!("save_as_reopen 1:9 {} reopen-after-redo", q(dir.path())),
        "status".into(),
        "changes 2:0".into(),
        "slots mod.esp:000801".into(),
        "slots mod.esp:000802".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "save-reopen.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");

    let preview_rows: Vec<(usize, u32, u32)> = stdout
        .lines()
        .filter(|line| line.contains("cmd=change_row "))
        .map(|line| {
            let offset = parse_field(line, "offset").parse::<usize>().unwrap();
            let before_raw = u32::from_str_radix(parse_field(line, "before_raw"), 16).unwrap();
            let after_raw = u32::from_str_radix(parse_field(line, "after_raw"), 16).unwrap();
            (offset, before_raw, after_raw)
        })
        .collect();
    assert_eq!(preview_rows.len(), 2);

    assert_eq!(fs::read(&child).unwrap(), original_bytes);
    let saved_after_revert =
        fs::read(dir.path().join("saved-after-revert").join("Mod.esp")).unwrap();
    let saved_after_undo = fs::read(dir.path().join("saved-after-undo").join("Mod.esp")).unwrap();
    let reopen_after_redo = fs::read(dir.path().join("reopen-after-redo").join("Mod.esp")).unwrap();

    assert_eq!(saved_after_revert, reopen_after_redo);
    assert_eq!(saved_after_revert.len(), original_bytes.len());
    assert_ne!(saved_after_undo, saved_after_revert);

    let mut expected_reverted = original_bytes.clone();
    for &(offset, before_raw, after_raw) in &preview_rows {
        assert_ne!(before_raw, after_raw);
        assert_eq!(
            &expected_reverted[offset..offset + 4],
            &before_raw.to_le_bytes()
        );
        assert_eq!(
            &saved_after_revert[offset..offset + 4],
            &after_raw.to_le_bytes()
        );
        expected_reverted[offset..offset + 4].copy_from_slice(&after_raw.to_le_bytes());
    }
    assert_eq!(expected_reverted, saved_after_revert);

    assert!(stdout.contains("changed_slots=2 edit_sequence=7"));
    assert!(stdout.contains("changed_slots=5 edit_sequence=8"));
    assert!(stdout.contains(
        "cmd=status open=true generation=2 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=6 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=slots form=mod.esp:000801 count=4 raw=[00000801,00000810,00000802,00000820]"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000802 count=3 raw=[00000801,00000801,00000820]")
    );
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_readonly_selective_revert_with_builtin_and_physical_slots() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let synthetic_esp = [
        tes4(0, 2, &[b"Fallout4.esm\0"]),
        group(
            b"FLST",
            &[
                record(
                    b"FLST",
                    0x01000801,
                    0,
                    &[
                        sub(b"LNAM", &0x00000310u32.to_le_bytes()),
                        sub(b"LNAM", &0x000002D5u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(
                    b"FLST",
                    0x01000802,
                    0,
                    &[
                        sub(b"LNAM", &0x000002D5u32.to_le_bytes()),
                        sub(b"LNAM", &0x0000080Du32.to_le_bytes()),
                    ]
                    .concat(),
                ),
            ],
        ),
    ]
    .concat();

    let cfg = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246)
        .with_max_generations(1)
        .unwrap();
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(base, false).unwrap(),
                PluginInput::from_memory("RevertBuiltin.esp", synthetic_esp, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst_a = doc.find_form("revertbuiltin.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("revertbuiltin.esp", 0x00000802).unwrap();

    assert!(matches!(
        doc.revert_form_changes_by_key(&opened.revision, "fallout4.esm", 0x00000876),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(matches!(
        doc.revert_form_changes_by_key(&opened.revision, "fallout4.esm", 0x00000310),
        Err(Error::FormNotFound)
    ));

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(DocCommand::ReplaceListSlot {
            revision: opened.revision,
            form: flst_a,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let CommandOutput::Edited { revision: rev2, .. } = doc
        .execute(DocCommand::ReplaceListSlot {
            revision: rev1,
            form: flst_a,
            index: 1,
            original_value_from: 0,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let CommandOutput::Edited { revision: rev3, .. } = doc
        .execute(DocCommand::ReplaceListSlot {
            revision: rev2,
            form: flst_b,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };

    let CommandOutput::Edited {
        revision: rev4,
        is_dirty,
        change_count,
    } = doc
        .execute(DocCommand::RevertFormChanges {
            revision: rev3,
            form: flst_a,
        })
        .unwrap()
    else {
        panic!("expected revert");
    };
    assert!(is_dirty && change_count == 1);
    let page4 = doc
        .pending_changes(&rev4, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(page4.total_changed_forms, 1);
    assert_eq!(page4.total_changed_slots, 1);
    assert_eq!(page4.changes[0].source_handle, flst_b);

    let CommandOutput::Edited {
        revision: rev5,
        change_count: cnt5,
        ..
    } = doc.execute(DocCommand::Undo { revision: rev4 }).unwrap()
    else {
        panic!("expected undo");
    };
    assert_eq!(cnt5, 3);

    let CommandOutput::Edited {
        change_count: cnt6, ..
    } = doc.execute(DocCommand::Redo { revision: rev5 }).unwrap()
    else {
        panic!("expected redo");
    };
    assert_eq!(cnt6, 1);
}
