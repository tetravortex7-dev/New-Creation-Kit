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
            .join(format!("catalog-e2e-{label}-{}-{seq}", std::process::id()));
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
    let k3 = record(b"KYWD", 0x00000803, 0, &sub(b"EDID", b"Gamma\0"));
    let g1 = record(b"GLOB", 0x00000810, 0, &sub(b"EDID", b"GlobOne\0"));
    [
        tes4(0x1, 4, &[]),
        group(b"KYWD", &[k1, k2, k3]),
        group(b"GLOB", &[g1]),
    ]
    .concat()
}

fn light_bytes() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"LightAlpha\0"));
    [tes4(0x201, 1, &[]), group(b"KYWD", &[k1])].concat()
}

fn mod_bytes() -> Vec<u8> {
    let override_k1 = record(b"KYWD", 0x00000801, 0, &[]);
    let deleted_k2 = record(b"KYWD", 0x00000802, 0x20, &[]);
    let conflict_k3 = record(b"GLOB", 0x00000803, 0, &[]);
    let mut flst_body = Vec::new();
    for i in 0..5 {
        let id = if i % 2 == 0 {
            0x00000801u32
        } else {
            0x00000810u32
        };
        flst_body.extend(sub(b"LNAM", &id.to_le_bytes()));
    }
    let flst = record(b"FLST", 0x01000801, 0, &flst_body);
    let empty_flst = record(b"FLST", 0x01000802, 0, &[]);
    [
        tes4(0, 5, &[b"Base.esm\0"]),
        group(b"KYWD", &[override_k1, deleted_k2]),
        group(b"GLOB", &[conflict_k3]),
        group(b"FLST", &[flst, empty_flst]),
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

#[test]
fn cli_catalog_next_select_inspect_lifecycle_and_refusals() {
    let dir = ScratchDir::new("lifecycle");
    let base = dir.path().join("Base.esm");
    let light = dir.path().join("Light.esl");
    let child = dir.path().join("Mod.esp");
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&light, light_bytes()).unwrap();
    fs::write(&child, mod_bytes()).unwrap();

    let lines = vec![
        "expect_err catalog".into(),
        "expect_err select base.esm:000801".into(),
        "expect_err inspect".into(),
        format!(
            "open active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "expect_err inspect".into(),
        "expect_err catalog limit=0".into(),
        "expect_err catalog limit=257".into(),
        "expect_err catalog candidates=0".into(),
        "expect_err catalog candidates=8193".into(),
        "expect_err catalog local=0".into(),
        "catalog limit=2".into(),
        "next limit=2".into(),
        "expect_err next type=FLST".into(),
        "next limit=10".into(),
        "expect_err next".into(),
        "catalog type=FLST candidates=2".into(),
        "next".into(),
        "next".into(),
        "next".into(),
        "catalog local=801".into(),
        "catalog edid=Alpha".into(),
        "select light.esl:000801".into(),
        "inspect".into(),
        "expect_err select light.esl:001000".into(),
        "select base.esm:000802".into(),
        "inspect".into(),
        "select base.esm:000803".into(),
        "inspect".into(),
        "select mod.esp:000802".into(),
        "inspect".into(),
        "select mod.esp:000801".into(),
        "inspect offset=0 limit=2".into(),
        "inspect offset=2 limit=10".into(),
        "expect_err inspect offset=0 limit=0".into(),
        "expect_err inspect offset=0 limit=257".into(),
        "expect_err inspect offset=99 limit=10".into(),
        "status".into(),
        format!(
            "expect_err open discard cancel=Publish active=Mod.esp {} {}",
            q(&base),
            q(&child)
        ),
        "inspect offset=0 limit=2".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "expect_err inspect".into(),
        "expect_err catalog 1:0".into(),
        "select 1:1 mod.esp:000801".into(),
        "inspect 1:1 offset=0 limit=3".into(),
        "undo 1:1".into(),
        "expect_err inspect".into(),
        "select 1:2 mod.esp:000801".into(),
        "inspect 1:2 offset=0 limit=2".into(),
        format!(
            "open discard active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "expect_err inspect".into(),
        "close".into(),
        "expect_err catalog".into(),
        "expect_err inspect".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "catalog.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=NoDocument"));
    assert!(stdout.contains("error=NoSelection"));
    assert!(stdout.contains("error=InvalidQuery"));
    assert!(stdout.contains("error=CursorFilterMismatch"));
    assert!(stdout.contains("error=FormNotFound"));
    assert!(stdout.contains("error=StaleHandle"));
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains("error=Cancelled phase=Publish"));
    assert!(stdout.contains("cmd=catalog status=ok generation=1 edit_sequence=0 total_forms=7 start=0 next=2 scanned=2 returned=2 cumulative=2 has_more=true edid_availability=unavailable_no_proven_edids"));
    assert!(stdout.contains("cmd=catalog status=ok generation=1 edit_sequence=0 total_forms=7 start=0 next=2 scanned=2 returned=0 cumulative=0 has_more=true"));
    assert!(stdout.contains("cmd=catalog_row row=4 form=light.esl:000801 class=light type=KYWD"));
    assert!(stdout.contains(
        "cmd=inspect_projection status=unsupported kind=native_only_opaque type=KYWD version=131"
    ));
    assert!(stdout.contains("winner=Deleted winner_plugin=mod.esp"));
    assert!(stdout.contains("winner=Ambiguous(ConflictingRecordTypes)"));
    assert!(
        stdout.contains("cmd=inspect_slots total=0 offset=0 returned=0 has_more=false modified=0")
    );
    assert!(
        stdout.contains("cmd=inspect_slots total=5 offset=0 returned=2 has_more=true modified=0")
    );
    assert!(
        stdout.contains("cmd=inspect_slots total=5 offset=2 returned=3 has_more=false modified=0")
    );
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0"
    ));
    assert!(stdout.contains("cmd=inspect_slot index=0 raw=00000810 original_raw=00000801 modified=true target=base.esm:000810 type=GLOB origin=physical"));
    assert!(stdout.contains("cmd=inspect_slot index=0 raw=00000801 original_raw=00000801 modified=false target=base.esm:000801 type=KYWD origin=physical"));
}

#[test]
fn cli_leading_space_equals_injected_and_empty_flst_regressions() {
    let dir = ScratchDir::new("regressions");
    let base = dir.path().join("Base.esm");
    let injector = dir.path().join("Injector.esm");
    let ovr = dir.path().join("Override.esp");
    let plain_mod = dir.path().join("Mod.esp");
    let space_mod = dir.path().join(" Mod.esp");
    let eq_mod = dir.path().join("A=B.esp");

    fs::write(&base, base_bytes()).unwrap();
    let inj_only = record(b"KYWD", 0x00000900, 0, &[]);
    let inj_ovr = record(b"KYWD", 0x00000901, 0, &[]);
    fs::write(
        &injector,
        [
            tes4(0x1, 2, &[b"Base.esm\0"]),
            group(b"KYWD", &[inj_only, inj_ovr]),
        ]
        .concat(),
    )
    .unwrap();
    let ovr_rec = record(b"KYWD", 0x00000901, 0, &[]);
    fs::write(
        &ovr,
        [
            tes4(0, 1, &[b"Base.esm\0", b"Injector.esm\0"]),
            group(b"KYWD", &[ovr_rec]),
        ]
        .concat(),
    )
    .unwrap();

    let flst_ab = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_ba = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_empty = record(b"FLST", 0x01000802, 0, &[]);
    fs::write(
        &plain_mod,
        [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst_ab])].concat(),
    )
    .unwrap();
    fs::write(
        &space_mod,
        [
            tes4(0, 2, &[b"Base.esm\0"]),
            group(b"FLST", &[flst_ba, flst_empty]),
        ]
        .concat(),
    )
    .unwrap();
    let eq_rec = record(b"KYWD", 0x01000801, 0, &[]);
    fs::write(
        &eq_mod,
        [tes4(0, 1, &[b"Base.esm\0"]), group(b"KYWD", &[eq_rec])].concat(),
    )
    .unwrap();

    let lines = vec![
        format!(
            "open active=\" Mod.esp\" {} {} {} {} {} {}",
            q(&base),
            q(&injector),
            q(&ovr),
            q(&plain_mod),
            q(&space_mod),
            q(&eq_mod)
        ),
        "catalog ns=base.esm".into(),
        "catalog ns=Mod.esp".into(),
        "catalog ns=\" Mod.esp\"".into(),
        "select A=B.esp:000801".into(),
        "inspect A=B.esp:000801".into(),
        "inspect 1:0 A=B.esp:000801 offset=0 limit=10".into(),
        "inspect \" Mod.esp:000802\"".into(),
        "expect_err replace 1:0 \" Mod.esp:000802\" 0 0".into(),
        "status".into(),
        "replace 1:0 \" Mod.esp:000801\" 0 1".into(),
        "slots \" Mod.esp:000801\"".into(),
        "slots mod.esp:000801".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "regressions.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("form=base.esm:000900 class=regular type=KYWD version=131 flags=00000000 scope=NativeOnly(KYWD:v131) winner=ActiveInjected winner_plugin=injector.esm"));
    assert!(stdout.contains("form=base.esm:000901 class=regular type=KYWD version=131 flags=00000000 scope=NativeOnly(KYWD:v131) winner=ActiveOverrideOfInjected winner_plugin=override.esp"));
    assert!(stdout.contains("form=a=b.esp:000801 class=regular"));
    assert!(stdout.contains("form= mod.esp:000802"));
    assert!(stdout.contains("replace_list_slot=unsupported(no_slots_to_replace)"));
    assert!(stdout.contains("error=Edit reason=NoSlot"));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0"
    ));
    assert!(stdout.contains("cmd=slots form= Mod.esp:000801 count=2 raw=[00000801,00000801]"));
    assert!(stdout.contains("cmd=slots form=mod.esp:000801 count=2 raw=[00000801,00000810]"));
}
