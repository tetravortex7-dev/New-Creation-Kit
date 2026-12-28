use ck_document::{
    CancelControl, Command as DocCommand, CommandOutput, Document, DocumentConfig, FourCc,
    LoadProfile, OpenRequest, PendingChangesCoverage, PendingChangesQuery, PluginInput,
    ProvenEditorIdStatus, Scope, SlotTargetOrigin, UsageEvidenceStatus,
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
            .join(format!("pending-e2e-{label}-{}-{seq}", std::process::id()));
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

fn multi_form_mod_bytes(include_light_master: bool) -> Vec<u8> {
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
        ]
        .concat(),
    );
    [tes4(0, 2, &masters), group(b"FLST", &[flst_a, flst_b])].concat()
}

fn bad_esp_bytes() -> Vec<u8> {
    let flst = record(
        b"FLST",
        0x01000801,
        0,
        &sub(b"LNAM", &0x00000999u32.to_le_bytes()),
    );
    [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst])].concat()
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
fn cli_e2e_pending_changes_lifecycle_pagination_undo_redo_and_refusals() {
    let dir = ScratchDir::new("lifecycle");
    let base = dir.path().join("Base.esm");
    let light = dir.path().join("Light.esl");
    let child = dir.path().join("Mod.esp");
    let bad = dir.path().join("Bad.esp");
    let original_bytes = multi_form_mod_bytes(true);
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&light, light_bytes()).unwrap();
    fs::write(&child, &original_bytes).unwrap();
    fs::write(&bad, bad_esp_bytes()).unwrap();

    let lines = vec![
        "expect_err changes".into(),
        "expect_err changes-next".into(),
        format!(
            "open active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "changes".into(),
        "expect_err changes limit=0".into(),
        "expect_err changes limit=257".into(),
        "expect_err changes unknown=1".into(),
        "expect_err changes-next".into(),
        "replace 1:0 mod.esp:000802 1 0".into(),
        "replace 1:1 mod.esp:000801 0 1".into(),
        "replace 1:2 mod.esp:000801 0 2".into(),
        "replace 1:3 mod.esp:000801 2 1".into(),
        "select 1:4 mod.esp:000801".into(),
        "changes 1:4 limit=2".into(),
        "expect_err changes-next ns=base.esm".into(),
        format!(
            "expect_err open discard cancel=Publish active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        format!(
            "expect_err open discard active=Bad.esp {} {}",
            q(&base),
            q(&bad)
        ),
        "replace 1:4 mod.esp:000801 0 2".into(),
        "expect_err replace 1:4 mod.esp:000801 99 0".into(),
        format!("save_as 1:4 {} non-reopen", q(dir.path())),
        "changes-next limit=2".into(),
        "inspect 1:4".into(),
        "expect_err changes-next".into(),
        "changes 1:4 limit=1".into(),
        "undo 1:4".into(),
        "expect_err changes-next".into(),
        "expect_err changes 1:4".into(),
        "changes 1:5 limit=1".into(),
        "redo 1:5".into(),
        "expect_err changes-next".into(),
        "changes 1:6".into(),
        "replace 1:6 mod.esp:000801 0 0".into(),
        "replace 1:7 mod.esp:000801 2 2".into(),
        "replace 1:8 mod.esp:000802 1 1".into(),
        "changes 1:9".into(),
        "undo 1:9".into(),
        "changes 1:10".into(),
        "redo 1:10".into(),
        "changes 1:11".into(),
        "undo 1:11".into(),
        "undo 1:12".into(),
        "changes 1:13 limit=1".into(),
        format!(
            "open discard active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "expect_err changes-next".into(),
        "changes 2:0".into(),
        "close".into(),
        "expect_err changes".into(),
        "expect_err changes-next".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "lifecycle.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=NoDocument"));
    assert!(stdout.contains("error=InvalidQuery"));
    assert!(stdout.contains("error=CursorFilterMismatch"));
    assert!(stdout.contains("error=Cancelled phase=Publish"));
    assert!(stdout.contains("error=OpenFailed phase=Validate"));
    assert!(stdout.contains("error=StaleCursor"));
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=0 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 start=0 next=0 returned=0 cumulative_returned=0 has_more=false"
    ));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=4 dirty=true active_plugin=mod.esp changed_forms=2 changed_slots=3 start=0 next=2 returned=2 cumulative_returned=2 has_more=true"
    ));
    assert!(stdout.contains(
        "cmd=changes-next status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=4 dirty=true active_plugin=mod.esp changed_forms=2 changed_slots=3 start=2 next=3 returned=1 cumulative_returned=3 has_more=false"
    ));
    assert!(stdout.contains(
        "source=mod.esp:000801 source_class=regular source_type=FLST source_scope=PartialFormList source_edid=unavailable(not_in_schema) slot=0"
    ));
    assert!(stdout.contains(
        "before_raw=00000801 before_origin=physical before_target=base.esm:000801 before_class=regular before_type=KYWD before_scope=NativeOnly(KYWD:v131) before_usage=not_supplied before_edid=unavailable(opaque_record)"
    ));
    assert!(stdout.contains(
        "after_raw=01000801 after_origin=physical after_target=light.esl:000801 after_class=light after_type=KYWD after_scope=NativeOnly(KYWD:v131) after_usage=not_supplied after_edid=unavailable(opaque_record)"
    ));
    assert!(stdout.contains(
        "after_raw=00000820 after_origin=physical after_target=base.esm:000820 after_class=regular after_type=FLST after_scope=PartialFormList after_usage=not_supplied after_edid=unavailable(not_in_schema)"
    ));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=9 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 start=0 next=0 returned=0 cumulative_returned=0 has_more=false"
    ));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=10 dirty=true active_plugin=mod.esp changed_forms=1 changed_slots=1 start=0 next=1 returned=1 cumulative_returned=1 has_more=false"
    ));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=11 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 start=0 next=0 returned=0 cumulative_returned=0 has_more=false"
    ));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=2 edit_sequence=0 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 start=0 next=0 returned=0 cumulative_returned=0 has_more=false"
    ));
    assert_eq!(fs::read(&child).unwrap(), original_bytes);
}

#[test]
fn cli_e2e_pending_changes_exact_namespaces_spaces_and_equals() {
    let dir = ScratchDir::new("namespaces");
    let base = dir.path().join("Base.esm");
    let plain_mod = dir.path().join("Mod.esp");
    let space_mod = dir.path().join(" Mod.esp");
    let eq_mod = dir.path().join("A=B.esp");
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&plain_mod, multi_form_mod_bytes(false)).unwrap();
    fs::write(&space_mod, multi_form_mod_bytes(false)).unwrap();
    fs::write(&eq_mod, multi_form_mod_bytes(false)).unwrap();

    let lines = vec![
        format!(
            "open \"active= Mod.esp\" {} {} {}",
            q(&base),
            q(&plain_mod),
            q(&space_mod)
        ),
        "replace 1:0 \" Mod.esp:000801\" 0 1".into(),
        "replace 1:1 \" Mod.esp:000801\" 1 2".into(),
        "changes \"ns= MOD.ESP\" limit=1".into(),
        "expect_err changes-next ns=Mod.esp".into(),
        "changes-next \"ns= mod.esp\" limit=10".into(),
        "changes ns=Mod.esp".into(),
        format!("open discard active=A=B.esp {} {}", q(&base), q(&eq_mod)),
        "replace 2:0 A=B.esp:000801 0 1".into(),
        "changes ns=A=B.esp".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "namespaces.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=CursorFilterMismatch"));
    assert!(stdout.contains("active_plugin= mod.esp changed_forms=1 changed_slots=2"));
    assert!(stdout.contains("source= mod.esp:000801"));
    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=2 dirty=true active_plugin= mod.esp changed_forms=1 changed_slots=2 start=2 next=2 returned=0 cumulative_returned=0 has_more=false"
    ));
    assert!(stdout.contains("active_plugin=a=b.esp changed_forms=1 changed_slots=1"));
    assert!(stdout.contains("source=a=b.esp:000801"));
}

#[test]
fn cli_e2e_pending_changes_preview_matches_saved_byte_offsets_and_reopen() {
    let dir = ScratchDir::new("save-reopen");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    let original_bytes = multi_form_mod_bytes(false);
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&child, &original_bytes).unwrap();

    let lines = vec![
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "replace 1:0 mod.esp:000802 1 0".into(),
        "replace 1:1 mod.esp:000801 0 1".into(),
        "replace 1:2 mod.esp:000801 0 2".into(),
        "replace 1:3 mod.esp:000801 1 2".into(),
        "replace 1:4 mod.esp:000801 1 1".into(),
        "replace 1:5 mod.esp:000801 2 0".into(),
        "changes 1:6".into(),
        format!("save_as 1:6 {} saved-copy", q(dir.path())),
        format!("save_as_reopen 1:6 {} saved-reopen", q(dir.path())),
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
    assert_eq!(preview_rows.len(), 3);

    assert_eq!(fs::read(&child).unwrap(), original_bytes);
    let saved_copy = fs::read(dir.path().join("saved-copy").join("Mod.esp")).unwrap();
    let saved_reopen = fs::read(dir.path().join("saved-reopen").join("Mod.esp")).unwrap();
    assert_eq!(saved_copy, saved_reopen);
    assert_eq!(saved_copy.len(), original_bytes.len());

    let mut expected = original_bytes.clone();
    for &(offset, before_raw, after_raw) in &preview_rows {
        assert_ne!(before_raw, after_raw);
        assert_eq!(&expected[offset..offset + 4], &before_raw.to_le_bytes());
        assert_eq!(&saved_copy[offset..offset + 4], &after_raw.to_le_bytes());
        expected[offset..offset + 4].copy_from_slice(&after_raw.to_le_bytes());
    }
    assert_eq!(expected, saved_copy);

    assert!(stdout.contains(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=2 edit_sequence=0 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 start=0 next=0 returned=0 cumulative_returned=0 has_more=false"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000801 count=3 raw=[00000802,00000810,00000801]")
    );
    assert!(stdout.contains("cmd=slots form=mod.esp:000802 count=2 raw=[00000820,00000820]"));
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_pending_changes_builtin_and_physical_targets() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let builtin_esp = [
        tes4(0, 1, &[b"Fallout4.esm\0"]),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x01000801,
                0,
                &[
                    sub(b"LNAM", &0x00000310u32.to_le_bytes()),
                    sub(b"LNAM", &0x000002D5u32.to_le_bytes()),
                ]
                .concat(),
            )],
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
                PluginInput::from_memory("BuiltinEdit.esp", builtin_esp, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst = doc.find_form("builtinedit.esp", 0x00000801).unwrap();
    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(DocCommand::ReplaceListSlot {
            revision: opened.revision,
            form: flst,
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
            form: flst,
            index: 1,
            original_value_from: 0,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };

    let page = doc
        .pending_changes(&rev2, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(
        page.coverage,
        PendingChangesCoverage::PartialActiveOwnFlstLnam
    );
    assert!(page.is_dirty);
    assert_eq!(page.total_changed_forms, 1);
    assert_eq!(page.total_changed_slots, 2);
    assert_eq!(page.changes.len(), 2);

    let c0 = &page.changes[0];
    assert_eq!(c0.slot_index, 0);
    assert_eq!(c0.before.raw, 0x00000310);
    assert_eq!(c0.before.origin, SlotTargetOrigin::Builtin);
    assert!(c0.before.handle.is_none());
    assert!(c0.before.scope.is_none());
    assert!(c0.before.usage.is_none());
    assert_eq!(c0.before.namespace, "fallout4.esm");
    assert_eq!(c0.before.local_id, 0x00000310);
    assert_eq!(c0.before.record_type, FourCc(*b"AVIF"));
    assert!(matches!(
        c0.before.editor_id,
        ProvenEditorIdStatus::BuiltinProfile(_)
    ));
    assert_eq!(c0.after.raw, 0x000002D5);
    assert_eq!(c0.after.origin, SlotTargetOrigin::Physical);
    assert!(c0.after.handle.is_some());
    assert_eq!(
        c0.after.scope,
        Some(Scope::NativeOnly {
            kind: FourCc(*b"AVIF"),
            version: 131
        })
    );
    assert_eq!(c0.after.usage, Some(UsageEvidenceStatus::NotSupplied));

    let c1 = &page.changes[1];
    assert_eq!(c1.slot_index, 1);
    assert_eq!(c1.before.origin, SlotTargetOrigin::Physical);
    assert_eq!(c1.after.origin, SlotTargetOrigin::Builtin);
    assert_eq!(c1.after.raw, 0x00000310);
    assert!(c1.after.scope.is_none());
    assert!(c1.after.usage.is_none());
}
