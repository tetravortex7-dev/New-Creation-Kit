use ck_document::{
    CancelControl, Command, CommandOutput, Document, DocumentConfig, Error, OpenRequest,
    PluginInput,
};
use ck_session::Phase;
use ck_validate::Scope;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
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
            .join(format!("e2e-{label}-{}-{seq}", std::process::id()));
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

fn base_esm_bytes() -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        3u32.to_le_bytes(),
        0x804u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr));
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let master_flst = record(
        b"FLST",
        0x00000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4,
        group(b"KYWD", &[k1, k2]),
        group(b"FLST", &[master_flst]),
    ]
    .concat()
}

fn mod_esp_bytes(slots: &[u32], include_edid_list: bool, tes4_flags: u32) -> Vec<u8> {
    let mut records = Vec::new();
    let body: Vec<u8> = slots
        .iter()
        .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .collect();
    records.push(record(b"FLST", 0x01000801, 0, &body));
    if include_edid_list {
        let with_edid = [
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat();
        records.push(record(b"FLST", 0x01000802, 0, &with_edid));
    }
    let hedr = [
        0.95f32.to_le_bytes(),
        (records.len() as u32).to_le_bytes(),
        0x805u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(
        b"TES4",
        0,
        tes4_flags,
        &[
            sub(b"HEDR", &hedr),
            sub(b"MAST", b"Base.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    [tes4, group(b"FLST", &records)].concat()
}

fn run_cli_script(dir: &Path, name: &str, lines: &[String]) -> (bool, String, String) {
    let script = dir.join(name);
    fs::write(&script, lines.join("\n")).unwrap();
    let out = ProcessCommand::new(env!("CARGO_BIN_EXE_ck-cli"))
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

fn q(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

#[test]
fn cli_e2e_open_selection_stale_revisions_dirty_and_refusals() {
    let dir = ScratchDir::new("selection-revisions");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    let blocked = dir.path().join("Blocked.esp");
    let corrupt = dir.path().join("Corrupt.esp");
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, mod_esp_bytes(&[0x801, 0x802], true, 0)).unwrap();
    fs::write(&blocked, mod_esp_bytes(&[0x999, 0x802], false, 0)).unwrap();
    fs::write(&corrupt, b"NOT_A_PLUGIN").unwrap();

    let lines = vec![
        "status".into(),
        format!(
            "expect_err open active=Missing.esp {} {}",
            q(&base),
            q(&child)
        ),
        format!(
            "expect_err open active=Base.esm active=Mod.esp {} {}",
            q(&base),
            q(&child)
        ),
        format!("open active=Mod.esp {} {}", q(&child), q(&base)),
        "forms".into(),
        "slots mod.esp:000801".into(),
        "expect_err replace 1:0 base.esm:000801 0 0".into(),
        "expect_err replace 1:0 base.esm:000803 0 1".into(),
        "expect_err replace 1:0 mod.esp:000802 0 1".into(),
        "expect_err create_form 1:0".into(),
        "expect_err duplicate_form 1:0 mod.esp:000801".into(),
        "expect_err delete_form 1:0 mod.esp:000801".into(),
        "expect_err remove_override 1:0 mod.esp:000801".into(),
        "expect_err unsupported save_in_place".into(),
        "expect_err unsupported version_control".into(),
        "expect_err unsupported compact_form_ids".into(),
        "expect_err unsupported convert_light_master".into(),
        "expect_err unsupported native_preferences".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "slots mod.esp:000801".into(),
        "replace 1:1 mod.esp:000801 0 1".into(),
        "expect_err replace 1:0 mod.esp:000801 1 0".into(),
        "expect_err undo 1:0".into(),
        "expect_err undo 1:99".into(),
        "expect_err close".into(),
        format!("expect_err open active=Mod.esp {} {}", q(&base), q(&child)),
        "replace 1:1 mod.esp:000801 0 0".into(),
        "status".into(),
        "undo 1:2".into(),
        "status".into(),
        "expect_err undo 1:2".into(),
        "undo 1:3".into(),
        "expect_err undo 1:4".into(),
        "status".into(),
        format!("open {} {}", q(&base), q(&child)),
        "expect_err replace 2:0 mod.esp:000801 0 1".into(),
        "expect_err replace 1:4 mod.esp:000801 0 1".into(),
        "expect_err save_as 2:0 . out-no-active".into(),
        format!("expect_err open {}", q(&child)),
        format!("expect_err open {}", q(&corrupt)),
        format!("expect_err open {} {}", q(&base), q(&blocked)),
        "status".into(),
        "close".into(),
        "status".into(),
    ];

    let (ok, stdout, stderr) = run_cli_script(dir.path(), "script.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("cmd=open status=ok generation=1 edit_sequence=0 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=5 partial_flst=3 native_only=2 inactive=0 blocked=0 diagnostics=0"));
    assert!(stdout.contains("form=base.esm:000801 scope=NativeOnly(KYWD:v131)"));
    assert!(stdout.contains("cmd=slots form=mod.esp:000801 count=2 raw=[00000801,00000802]"));
    assert!(stdout.contains("cmd=slots form=mod.esp:000801 count=2 raw=[00000802,00000802]"));
    assert!(stdout.contains("error=Edit reason=NotActiveOwnDefinition"));
    assert!(stdout.contains("error=Edit reason=IncompleteSchema"));
    assert!(stdout.contains("error=Edit reason=UnsupportedRemap"));
    assert!(stdout.contains("error=Edit reason=IncompleteDependencies"));
    assert!(stdout.contains("error=Unsupported feature=VersionControl"));
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains("error=UnsavedChanges"));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=2 dirty=false changes=0 undo_depth=2"
    ));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=3 dirty=true changes=1 undo_depth=1"
    ));
    assert!(stdout.contains("error=Edit reason=NoActiveFile"));
    assert!(stdout.contains("error=OpenFailed phase=Masters"));
    assert!(stdout.contains("error=OpenFailed phase=Sources"));
    assert!(stdout.contains("error=OpenFailed phase=Validate"));
    assert!(stdout.contains("blocked=1 diagnostics=1 samples=1"));
    assert!(stdout.contains("cmd=status open=true generation=2 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=None"));
    assert!(stdout.contains("cmd=status open=false generation=0 edit_sequence=1"));
}

#[test]
fn cli_e2e_failed_and_cancelled_opens_retain_valid_dirty_session() {
    let dir = ScratchDir::new("cancel-fail-retain");
    let base = dir.path().join("Base.esm");
    let mod_a = dir.path().join("ModA.esp");
    let mod_b = dir.path().join("ModB.esp");
    let bad = dir.path().join("Bad.esp");
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&mod_a, mod_esp_bytes(&[0x801, 0x802], false, 0)).unwrap();
    fs::write(&mod_b, mod_esp_bytes(&[0x802, 0x801], false, 0)).unwrap();
    fs::write(&bad, mod_esp_bytes(&[0xAAA, 0x802], false, 0)).unwrap();

    let lines = vec![
        format!("open active=ModA.esp {} {}", q(&base), q(&mod_a)),
        "replace 1:0 moda.esp:000801 0 1".into(),
        "slots moda.esp:000801".into(),
        format!(
            "expect_err open discard cancel=Sources active=ModB.esp {} {}",
            q(&base),
            q(&mod_b)
        ),
        format!(
            "expect_err open discard cancel=Masters active=ModB.esp {} {}",
            q(&base),
            q(&mod_b)
        ),
        format!(
            "expect_err open discard cancel=PrepareStore active=ModB.esp {} {}",
            q(&base),
            q(&mod_b)
        ),
        format!(
            "expect_err open discard cancel=Validate active=ModB.esp {} {}",
            q(&base),
            q(&mod_b)
        ),
        format!(
            "expect_err open discard cancel=Publish active=ModB.esp {} {}",
            q(&base),
            q(&mod_b)
        ),
        format!(
            "expect_err open discard active=Bad.esp {} {}",
            q(&base),
            q(&bad)
        ),
        format!("expect_err open discard {}", q(&mod_b)),
        "status".into(),
        "slots moda.esp:000801".into(),
        "replace 1:1 moda.esp:000801 1 0".into(),
        "slots moda.esp:000801".into(),
        format!("open discard active=ModB.esp {} {}", q(&base), q(&mod_b)),
        "status".into(),
        "expect_err replace 1:2 moda.esp:000801 0 1".into(),
        "slots modb.esp:000801".into(),
    ];

    let (ok, stdout, stderr) = run_cli_script(dir.path(), "cancel.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=Cancelled phase=Sources"));
    assert!(stdout.contains("error=Cancelled phase=Masters"));
    assert!(stdout.contains("error=Cancelled phase=PrepareStore"));
    assert!(stdout.contains("error=Cancelled phase=Validate"));
    assert!(stdout.contains("error=Cancelled phase=Publish"));
    assert!(stdout.contains("retained_open=true retained_generation=1 retained_edit_sequence=1 retained_dirty=true retained_changes=1 retained_active=Some(\"ModA.esp\")"));
    assert!(stdout.contains("cmd=slots form=moda.esp:000801 count=2 raw=[00000802,00000801]"));
    assert!(stdout
        .contains("cmd=open status=ok generation=2 edit_sequence=0 active=Some(\"ModB.esp\")"));
    assert!(stdout.contains("cmd=slots form=modb.esp:000801 count=2 raw=[00000802,00000801]"));
}

#[test]
fn cli_e2e_save_failures_retain_valid_session_without_partial_output() {
    let dir = ScratchDir::new("save-failures");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    let localized = dir.path().join("Loc.esp");
    let flagged = dir.path().join("Flagged.esp");
    let existing = dir.path().join("already-taken");
    let missing_ws = dir.path().join("missing-workspace");
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, mod_esp_bytes(&[0x801, 0x802], false, 0)).unwrap();
    fs::write(&localized, mod_esp_bytes(&[0x801, 0x802], false, 0x80)).unwrap();
    fs::write(&flagged, mod_esp_bytes(&[0x801, 0x802], false, 0x200)).unwrap();
    fs::create_dir(&existing).unwrap();

    let lines = vec![
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "replace 1:0 mod.esp:000801 0 1".into(),
        format!("expect_err save_as 1:0 {} out-stale", q(dir.path())),
        format!("expect_err save_as 1:1 {} already-taken", q(dir.path())),
        format!("expect_err save_as 1:1 {} CON", q(dir.path())),
        format!("expect_err save_as 1:1 {} ../escape", q(dir.path())),
        format!("expect_err save_as 1:1 {} out-missing-ws", q(&missing_ws)),
        format!("expect_err open discard active=Base.esm {}", q(&base)),
        "status".into(),
        "slots mod.esp:000801".into(),
        format!("open discard active=Loc.esp {} {}", q(&base), q(&localized)),
        format!("expect_err save_as 2:0 {} out-loc", q(dir.path())),
        format!(
            "open discard active=Flagged.esp {} {}",
            q(&base),
            q(&flagged)
        ),
        "replace 3:0 flagged.esp:000801 0 1".into(),
        format!("expect_err save_as 3:1 {} out-flagged", q(dir.path())),
    ];

    let (ok, stdout, stderr) = run_cli_script(dir.path(), "save-fail.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains("error=Save reason=Io("));
    assert!(stdout.contains("error=Save reason=Output"));
    assert!(stdout.contains("ActiveEsmDisallowed"));
    assert!(stdout.contains("error=Save reason=Unsupported"));
    assert!(stdout.contains("cmd=status open=true generation=1 edit_sequence=1 dirty=true changes=1 undo_depth=1 active=Some(\"Mod.esp\")"));
    assert!(!dir.path().join("out-stale").exists());
    assert!(!dir.path().join("out-loc").exists());
    assert!(!dir.path().join("out-flagged").exists());
    assert!(existing.is_dir());
    assert_eq!(fs::read_dir(&existing).unwrap().count(), 0);
}

#[test]
fn cli_e2e_supported_flst_save_as_and_reopen_round_trip() {
    let dir = ScratchDir::new("save-reopen");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    let original_bytes = mod_esp_bytes(&[0x801, 0x802], false, 0);
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, &original_bytes).unwrap();

    let lines = vec![
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "slots mod.esp:000801".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "replace 1:1 mod.esp:000801 1 0".into(),
        "slots mod.esp:000801".into(),
        format!("save_as 1:2 {} saved-copy", q(dir.path())),
        "status".into(),
        format!("save_as_reopen 1:2 {} saved-reopen", q(dir.path())),
        "status".into(),
        "slots mod.esp:000801".into(),
        "expect_err replace 1:2 mod.esp:000801 0 1".into(),
        "replace 2:0 mod.esp:000801 0 1".into(),
        "slots mod.esp:000801".into(),
    ];

    let (ok, stdout, stderr) = run_cli_script(dir.path(), "save-reopen.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("cmd=save_as status=ok"));
    assert!(stdout.contains("changed_slots=2 edit_sequence=2"));
    assert!(stdout.contains("cmd=save_as_reopen status=ok"));
    assert!(stdout.contains("generation=2 edit_sequence=0 dirty=false active=Some(\"Mod.esp\")"));
    assert!(stdout.contains("cmd=slots form=mod.esp:000801 count=2 raw=[00000802,00000801]"));
    assert!(stdout.contains("cmd=slots form=mod.esp:000801 count=2 raw=[00000801,00000801]"));
    assert!(stdout.contains("error=StaleRevision"));

    assert_eq!(fs::read(&child).unwrap(), original_bytes);
    let saved_copy = dir.path().join("saved-copy").join("Mod.esp");
    let saved_reopen = dir.path().join("saved-reopen").join("Mod.esp");
    let expected_swapped = mod_esp_bytes(&[0x802, 0x801], false, 0);
    assert_eq!(fs::read(&saved_copy).unwrap(), expected_swapped);
    assert_eq!(fs::read(&saved_reopen).unwrap(), expected_swapped);
}

#[test]
fn document_api_reader_atomic_swap_and_cross_generation_handle_rejection() {
    let mut doc = Document::new(DocumentConfig::default());
    let reader = doc.reader();
    assert!(reader.current().is_none());

    let req1 = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
        PluginInput::from_memory("Mod.esp", mod_esp_bytes(&[0x801, 0x802], false, 0), true),
    ]);
    let open1 = doc.open(req1, CancelControl::none()).unwrap();
    let pinned_gen1 = reader.current().unwrap();
    assert_eq!(pinned_gen1.generation(), 1);
    let gen1_flst = doc.find_form("mod.esp", 0x801).unwrap();
    let gen1_kywd = doc.find_form("base.esm", 0x801).unwrap();

    let incoming_before = doc.projected_incoming(gen1_kywd).unwrap();
    assert_eq!(incoming_before.len(), 2);

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: open1.revision.clone(),
            form: gen1_flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let incoming_after = doc.projected_incoming(gen1_kywd).unwrap();
    assert_eq!(incoming_after.len(), 1);

    let req2 = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
        PluginInput::from_memory("Mod.esp", mod_esp_bytes(&[0x802, 0x801], false, 0), true),
    ])
    .with_discard_unsaved(true);
    let open2 = doc.open(req2, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(pinned_gen1.generation(), 1);
    assert_eq!(reader.current().unwrap().generation(), 2);

    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: open2.revision.clone(),
            form: gen1_flst,
            index: 0,
            original_value_from: 1,
        }),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: rev1,
            form: doc.find_form("mod.esp", 0x801).unwrap(),
            index: 0,
            original_value_from: 1,
        }),
        Err(Error::StaleRevision)
    ));

    let other = Document::new(DocumentConfig::default());
    let foreign_rev = other.revision_for_coordinates(2, 0);
    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: foreign_rev,
            form: doc.find_form("mod.esp", 0x801).unwrap(),
            index: 0,
            original_value_from: 1,
        }),
        Err(Error::StaleRevision)
    ));

    let req3 = OpenRequest::new(vec![PluginInput::from_memory(
        "Base.esm",
        base_esm_bytes(),
        false,
    )]);
    let admission_err = doc.open(req3, CancelControl::none()).unwrap_err();
    assert!(matches!(
        admission_err,
        Error::OpenFailed {
            phase: Phase::Admission,
            ..
        }
    ));
    assert_eq!(doc.generation(), 2);

    drop(pinned_gen1);
    let req3_retry = OpenRequest::new(vec![PluginInput::from_memory(
        "Base.esm",
        base_esm_bytes(),
        false,
    )]);
    let open3 = doc.open(req3_retry, CancelControl::none()).unwrap();
    assert_eq!(open3.generation, 3);
    let native_count = doc
        .forms()
        .iter()
        .filter(|f| matches!(f.scope, Scope::NativeOnly { .. }))
        .count();
    assert_eq!(native_count, 2);
}

#[test]
fn document_api_delta_patch_reopen_and_budget_save_refusal() {
    let dir = ScratchDir::new("delta-reopen");
    let original = mod_esp_bytes(&[0x801, 0x802], false, 0);
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
                PluginInput::from_memory("Mod.esp", original.clone(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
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
        .execute(Command::ReplaceListSlot {
            revision: rev1,
            form: flst,
            index: 1,
            original_value_from: 0,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let budget_err = doc
        .save_as(
            &rev2,
            &ck_document::SaveAsRequest::new(dir.path().to_path_buf(), "too-small")
                .with_byte_limit(10),
        )
        .unwrap_err();
    assert!(matches!(budget_err, Error::Save(ck_save::Error::Budget)));
    assert!(doc.is_dirty());
    assert_eq!(doc.changes().len(), 2);

    let mut patched = original.clone();
    for change in doc.changes() {
        let off = usize::try_from(change.file_offset).unwrap();
        assert_eq!(&patched[off..off + 4], &change.before.raw.to_le_bytes());
        patched[off..off + 4].copy_from_slice(&change.after.raw.to_le_bytes());
    }
    assert_eq!(patched, mod_esp_bytes(&[0x802, 0x801], false, 0));

    let reopened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
                PluginInput::from_memory("Mod.esp", patched, true),
            ])
            .with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopened.generation, 2);
    assert!(!doc.is_dirty());
    let flst2 = doc.find_form("mod.esp", 0x801).unwrap();
    let slots = doc.projected_slots(flst2).unwrap();
    assert_eq!(
        slots.iter().map(|s| s.raw).collect::<Vec<_>>(),
        vec![0x802, 0x801]
    );
}
