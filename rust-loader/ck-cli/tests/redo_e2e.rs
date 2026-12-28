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
            .join(format!("redo-e2e-{label}-{}-{seq}", std::process::id()));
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
        4u32.to_le_bytes(),
        0x821u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr));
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
        tes4,
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

fn mod_esp_bytes(slots: &[u32], include_named_list: bool) -> Vec<u8> {
    let mut records = Vec::new();
    let body: Vec<u8> = slots
        .iter()
        .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .collect();
    records.push(record(b"FLST", 0x01000801, 0, &body));
    if include_named_list {
        let named = [
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat();
        records.push(record(b"FLST", 0x01000802, 0, &named));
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
        0,
        &[
            sub(b"HEDR", &hedr),
            sub(b"MAST", b"Base.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    [tes4, group(b"FLST", &records)].concat()
}

fn q(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn run_cli_script(dir: &Path, name: &str, lines: &[String]) -> (bool, String, String) {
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

#[test]
fn cli_e2e_redo_lifo_dirty_toggles_inspector_incoming_and_refusals() {
    let dir = ScratchDir::new("lifo-views");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, mod_esp_bytes(&[0x801, 0x802, 0x810], true)).unwrap();

    let lines = vec![
        "status".into(),
        "expect_err redo 0:0".into(),
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "status".into(),
        "expect_err redo 1:0".into(),
        "expect_err redo".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "replace 1:1 mod.esp:000801 0 0".into(),
        "status".into(),
        "undo 1:2".into(),
        "status".into(),
        "undo 1:3".into(),
        "status".into(),
        "select 1:4 mod.esp:000801".into(),
        "catalog 1:4 limit=2".into(),
        "incoming 1:4 base.esm:000801 limit=1".into(),
        "replace 1:4 mod.esp:000801 0 0".into(),
        "expect_err replace 1:4 mod.esp:000801 99 0".into(),
        "expect_err replace 1:4 base.esm:000801 0 0".into(),
        "expect_err replace 1:4 mod.esp:000802 0 1".into(),
        "expect_err create_form 1:4".into(),
        "expect_err unsupported version_control".into(),
        "expect_err redo 1:3".into(),
        "status".into(),
        "inspect 1:4".into(),
        "redo 1:4".into(),
        "status".into(),
        "slots mod.esp:000801".into(),
        "expect_err inspect".into(),
        "expect_err next".into(),
        "expect_err incoming-next".into(),
        "expect_err redo 1:4".into(),
        "select 1:5 mod.esp:000801".into(),
        "inspect 1:5".into(),
        "incoming 1:5 base.esm:000802".into(),
        "redo 1:5".into(),
        "status".into(),
        "slots mod.esp:000801".into(),
        "expect_err redo 1:6".into(),
        "undo 1:6".into(),
        "replace 1:7 mod.esp:000801 1 2".into(),
        "status".into(),
        "expect_err redo 1:8".into(),
        "slots mod.esp:000801".into(),
        format!("open discard {} {}", q(&base), q(&child)),
        "expect_err redo 2:0".into(),
        "close".into(),
        "status".into(),
        "expect_err redo 0:1".into(),
    ];

    let (ok, stdout, stderr) = run_cli_script(dir.path(), "redo-lifo.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=NoDocument"));
    assert!(stdout.contains("error=Edit reason=NoHistory"));
    assert!(stdout.contains("error=Edit reason=NoActiveFile"));
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains("error=StaleCursor"));
    assert!(stdout.contains("error=StaleHandle"));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=2 dirty=false changes=0 undo_depth=2 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=6 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=3 dirty=true changes=1 undo_depth=1 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=6 redo_depth=1"
    ));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=4 dirty=false changes=0 undo_depth=0 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=6 redo_depth=2"
    ));
    assert!(stdout.contains(
        "cmd=redo status=ok generation=1 edit_sequence=5 dirty=true changes=1 undo_depth=1 redo_depth=1"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000801 count=3 raw=[00000802,00000802,00000810]")
    );
    assert!(stdout.contains(
        "cmd=inspect_slot index=0 raw=00000802 original_raw=00000801 modified=true target=base.esm:000802 type=KYWD origin=physical"
    ));
    assert!(stdout.contains(
        "cmd=incoming_ref source_row=4 source=mod.esp:000801 source_class=regular source_scope=PartialFormList source_winner_plugin=mod.esp source_edid=unavailable(not_in_schema) slot=0 raw=00000802 original_raw=00000801 modified=true"
    ));
    assert!(stdout.contains(
        "cmd=redo status=ok generation=1 edit_sequence=6 dirty=false changes=0 undo_depth=2 redo_depth=0"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000801 count=3 raw=[00000801,00000802,00000810]")
    );
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=8 dirty=true changes=2 undo_depth=2 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=6 redo_depth=0"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000801 count=3 raw=[00000802,00000810,00000810]")
    );
    assert!(stdout.contains(
        "cmd=status open=false generation=0 edit_sequence=1 dirty=false changes=0 undo_depth=0 active=None plugins=[] forms=0 redo_depth=0"
    ));
}

#[test]
fn cli_e2e_redo_save_as_reopen_round_trip_and_cancel_fail_preservation() {
    let dir = ScratchDir::new("save-reopen");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    let bad = dir.path().join("Bad.esp");
    let original_bytes = mod_esp_bytes(&[0x801, 0x802, 0x810], false);
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, &original_bytes).unwrap();
    fs::write(&bad, mod_esp_bytes(&[0x999, 0x802, 0x810], false)).unwrap();

    let lines = vec![
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "replace 1:1 mod.esp:000801 1 2".into(),
        "undo 1:2".into(),
        "expect_err close".into(),
        format!(
            "expect_err open discard cancel=Publish active=Mod.esp {} {}",
            q(&base),
            q(&child)
        ),
        format!(
            "expect_err open discard active=Bad.esp {} {}",
            q(&base),
            q(&bad)
        ),
        "status".into(),
        format!("save_as 1:3 {} copy-before-redo", q(dir.path())),
        "status".into(),
        "redo 1:3".into(),
        "status".into(),
        "slots mod.esp:000801".into(),
        format!(
            "expect_err save_as_reopen 1:4 {} reopen-cancelled cancel=Publish",
            q(dir.path())
        ),
        "status".into(),
        format!("save_as_reopen 1:4 {} reopen-after-redo", q(dir.path())),
        "status".into(),
        "slots mod.esp:000801".into(),
        "expect_err redo 2:0".into(),
    ];

    let (ok, stdout, stderr) = run_cli_script(dir.path(), "redo-save.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=UnsavedChanges"));
    assert!(stdout.contains("error=Cancelled phase=Publish"));
    assert!(stdout.contains("error=OpenFailed phase=Validate"));
    assert!(stdout.contains("retained_undo_depth=1 retained_redo_depth=1"));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=3 dirty=true changes=1 undo_depth=1 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=5 redo_depth=1"
    ));
    assert!(stdout.contains("cmd=save_as status=ok"));
    assert!(stdout.contains("changed_slots=1 edit_sequence=3"));
    assert!(stdout.contains(
        "cmd=redo status=ok generation=1 edit_sequence=4 dirty=true changes=2 undo_depth=2 redo_depth=0"
    ));
    assert!(stdout.contains("error=ReopenFailedAfterSave"));
    assert!(stdout.contains("retained_undo_depth=2 retained_redo_depth=0"));
    assert!(stdout.contains("cmd=save_as_reopen status=ok"));
    assert!(stdout.contains(
        "cmd=status open=true generation=2 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=Some(\"Mod.esp\") plugins=[\"base.esm\", \"mod.esp\"] forms=5 redo_depth=0"
    ));
    assert!(
        stdout.contains("cmd=slots form=mod.esp:000801 count=3 raw=[00000802,00000810,00000810]")
    );
    assert!(stdout.contains("error=Edit reason=NoHistory"));

    assert_eq!(fs::read(&child).unwrap(), original_bytes);
    assert_eq!(
        fs::read(dir.path().join("copy-before-redo").join("Mod.esp")).unwrap(),
        mod_esp_bytes(&[0x802, 0x802, 0x810], false)
    );
    assert_eq!(
        fs::read(dir.path().join("reopen-after-redo").join("Mod.esp")).unwrap(),
        mod_esp_bytes(&[0x802, 0x810, 0x810], false)
    );
}
