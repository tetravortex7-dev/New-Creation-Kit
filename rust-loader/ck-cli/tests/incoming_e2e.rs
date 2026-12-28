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
            .join(format!("incoming-e2e-{label}-{}-{seq}", std::process::id()));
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
fn cli_incoming_pagination_bounds_edit_undo_cancel_and_refusals() {
    let dir = ScratchDir::new("lifecycle");
    let base = dir.path().join("Base.esm");
    let light = dir.path().join("Light.esl");
    let child = dir.path().join("Mod.esp");
    fs::write(&base, base_bytes()).unwrap();
    fs::write(&light, light_bytes()).unwrap();
    fs::write(&child, mod_bytes()).unwrap();

    let lines = vec![
        "expect_err incoming".into(),
        "expect_err incoming base.esm:000801".into(),
        "expect_err incoming-next".into(),
        format!(
            "open active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "expect_err incoming".into(),
        "expect_err incoming base.esm:000801 limit=0".into(),
        "expect_err incoming base.esm:000801 limit=257".into(),
        "expect_err incoming base.esm:000801 forms=0".into(),
        "expect_err incoming base.esm:000801 forms=8193".into(),
        "expect_err incoming base.esm:000801 slots=0".into(),
        "expect_err incoming base.esm:000801 slots=8193".into(),
        "expect_err incoming base.esm:000801 unknown=1".into(),
        "expect_err incoming missing.esp:000801".into(),
        "expect_err incoming light.esl:001000".into(),
        "select base.esm:000801".into(),
        "incoming limit=2".into(),
        "expect_err incoming-next base.esm:000810".into(),
        "expect_err incoming-next ns=base.esm".into(),
        "incoming-next limit=10".into(),
        "expect_err incoming-next".into(),
        "incoming base.esm:000801 forms=2".into(),
        "incoming-next forms=8192 slots=2".into(),
        format!(
            "expect_err open discard cancel=Publish active=Mod.esp {} {}",
            q(&base),
            q(&child)
        ),
        "incoming-next forms=8192 slots=8192".into(),
        "status".into(),
        "incoming base.esm:000802".into(),
        "incoming base.esm:000803".into(),
        "incoming mod.esp:000802".into(),
        "incoming base.esm:000801 limit=1".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "expect_err incoming-next".into(),
        "expect_err incoming".into(),
        "expect_err incoming 1:0 base.esm:000801".into(),
        "incoming 1:1 base.esm:000801".into(),
        "incoming 1:1 base.esm:000810".into(),
        "incoming 1:1 base.esm:000810 limit=1".into(),
        "undo 1:1".into(),
        "expect_err incoming-next".into(),
        "incoming 1:2 base.esm:000810".into(),
        "incoming 1:2 base.esm:000801 limit=1".into(),
        format!(
            "open discard active=Mod.esp {} {} {}",
            q(&base),
            q(&light),
            q(&child)
        ),
        "expect_err incoming-next".into(),
        "expect_err incoming".into(),
        "select 2:0 base.esm:000801".into(),
        "incoming".into(),
        "close".into(),
        "expect_err incoming".into(),
        "expect_err incoming base.esm:000801".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "incoming.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("error=NoDocument"));
    assert!(stdout.contains("error=NoSelection"));
    assert!(stdout.contains("error=InvalidQuery"));
    assert!(stdout.contains("error=FormNotFound"));
    assert!(stdout.contains("error=CursorFilterMismatch"));
    assert!(stdout.contains("error=StaleCursor"));
    assert!(stdout.contains("error=StaleHandle"));
    assert!(stdout.contains("error=StaleRevision"));
    assert!(stdout.contains("error=Cancelled phase=Publish"));
    assert!(stdout.contains(
        "cmd=incoming status=ok coverage=partial_physical_flst scan_status=incomplete generation=1 edit_sequence=0 target=base.esm:000801 target_row=0 target_class=regular target_type=KYWD target_scope=NativeOnly(KYWD:v131) target_winner=ActiveWinner target_usage=not_supplied"
    ));
    assert!(stdout.contains(
        "cmd=incoming status=ok coverage=partial_physical_flst scan_status=incomplete generation=1 edit_sequence=0 target=base.esm:000801 target_row=0 target_class=regular target_type=KYWD target_scope=NativeOnly(KYWD:v131) target_winner=ActiveWinner target_usage=not_supplied target_edid=unavailable(opaque_record) total_forms=7 start=0:0 next=2:0 forms_scanned=2 slots_scanned=0 returned=0 cumulative_returned=0 cumulative_forms_scanned=2 cumulative_slots_scanned=0 has_more=true"
    ));
    assert!(stdout.contains(
        "cmd=incoming-next status=ok coverage=partial_physical_flst scan_status=incomplete generation=1 edit_sequence=0 target=base.esm:000801 target_row=0 target_class=regular target_type=KYWD target_scope=NativeOnly(KYWD:v131) target_winner=ActiveWinner target_usage=not_supplied target_edid=unavailable(opaque_record) total_forms=7 start=2:0 next=5:2 forms_scanned=4 slots_scanned=2 returned=1 cumulative_returned=1 cumulative_forms_scanned=6 cumulative_slots_scanned=2 has_more=true"
    ));
    assert!(stdout.contains(
        "cmd=incoming-next status=ok coverage=partial_physical_flst scan_status=complete generation=1 edit_sequence=0 target=base.esm:000801 target_row=0 target_class=regular target_type=KYWD target_scope=NativeOnly(KYWD:v131) target_winner=ActiveWinner target_usage=not_supplied target_edid=unavailable(opaque_record) total_forms=7 start=5:2 next=7:0 forms_scanned=2 slots_scanned=3 returned=2 cumulative_returned=3 cumulative_forms_scanned=8 cumulative_slots_scanned=5 has_more=false"
    ));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0"
    ));
    assert!(stdout.contains(
        "target=base.esm:000802 target_row=1 target_class=regular target_type=KYWD target_scope=Inactive target_winner=Deleted target_usage=not_supplied"
    ));
    assert!(stdout.contains(
        "target=base.esm:000803 target_row=2 target_class=regular target_type=Conflicting(KYWD;KYWD,GLOB) target_scope=Inactive target_winner=Ambiguous(ConflictingRecordTypes) target_usage=not_supplied"
    ));
    assert!(stdout.contains(
        "cmd=incoming_ref source_row=5 source=mod.esp:000801 source_class=regular source_scope=PartialFormList source_winner_plugin=mod.esp source_edid=unavailable(not_in_schema) slot=0 raw=00000810 original_raw=00000801 modified=true"
    ));
    assert!(stdout.contains(
        "cmd=incoming status=ok coverage=partial_physical_flst scan_status=complete generation=2 edit_sequence=0 target=base.esm:000801"
    ));
}

#[test]
fn cli_incoming_exact_namespaces_leading_space_and_equals() {
    let dir = ScratchDir::new("namespaces");
    let base = dir.path().join("Base.esm");
    let plain_mod = dir.path().join("Mod.esp");
    let space_mod = dir.path().join(" Mod.esp");
    let eq_mod = dir.path().join("A=B.esp");

    fs::write(&base, base_bytes()).unwrap();
    let flst_plain = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_space = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_eq = record(
        b"FLST",
        0x01000801,
        0,
        &sub(b"LNAM", &0x00000801u32.to_le_bytes()),
    );
    fs::write(
        &plain_mod,
        [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst_plain])].concat(),
    )
    .unwrap();
    fs::write(
        &space_mod,
        [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst_space])].concat(),
    )
    .unwrap();
    fs::write(
        &eq_mod,
        [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst_eq])].concat(),
    )
    .unwrap();

    let lines = vec![
        format!(
            "open {} {} {} {}",
            q(&base),
            q(&plain_mod),
            q(&space_mod),
            q(&eq_mod)
        ),
        "incoming base.esm:000801".into(),
        "incoming base.esm:000801 \"ns= Mod.esp\"".into(),
        "incoming base.esm:000801 ns=A=B.esp".into(),
        "incoming base.esm:000801 ns=Mod.esp".into(),
        "incoming \" Mod.esp:000801\"".into(),
        "incoming A=B.esp:000801".into(),
    ];

    let (ok, stdout, stderr) = run_script(dir.path(), "ns.txt", &lines);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("source= mod.esp:000801"));
    assert!(stdout.contains("source=a=b.esp:000801"));
    assert!(stdout.contains("source=mod.esp:000801"));
    assert!(stdout.contains("target= mod.esp:000801"));
    assert!(stdout.contains("target=a=b.esp:000801"));
    assert!(stdout.contains("returned=4 cumulative_returned=4"));
    assert!(stdout.contains("returned=2 cumulative_returned=2"));
}

#[test]
fn outgoing_script_edits_and_empty_filtered_continuations() {
    let dir = ScratchDir::new("outgoing");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    fs::write(&base, base_bytes()).unwrap();
    let original = mod_bytes();
    fs::write(&child, &original).unwrap();
    let lines = vec![
        "expect_err outgoing".into(),
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "expect_err outgoing".into(),
        "select mod.esp:801".into(),
        "outgoing ns=BASE.ESM origin=physical type=GLOB fields=1".into(),
        "expect_err outgoing-next type=KYWD".into(),
        "outgoing-next limit=1".into(),
        "expect_err outgoing-next base.esm:801".into(),
        "outgoing-next fields=8".into(),
        "outgoing mod.esp:801 limit=1".into(),
        "replace 1:0 mod.esp:801 0 1".into(),
        "expect_err outgoing-next".into(),
        "outgoing 1:1 mod.esp:801 limit=1".into(),
        "outgoing base.esm:801".into(),
        "outgoing mod.esp:802".into(),
        "expect_err outgoing-next".into(),
        "expect_err outgoing mod.esp:801 origin=guessed".into(),
    ];
    let (ok, out, err) = run_script(dir.path(), "outgoing.txt", &lines);
    assert!(ok, "{out}\n{err}");
    let at = |n: usize| {
        out.lines()
            .filter(|s| s.starts_with(&format!("line={n} ")))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(at(1).contains("error=NoDocument"));
    assert!(at(3).contains("error=NoSelection"));
    assert!(at(5).contains("scan_status=incomplete"));
    assert!(at(5).contains("fields=0:1 slots=0:1 returned=0 cumulative_returned=0 has_more=true"));
    assert!(at(6).contains("error=CursorFilterMismatch"));
    assert!(at(7).contains("origin=physical target=base.esm:000810"));
    assert!(at(8).contains("error=CursorFilterMismatch"));
    assert!(at(9).contains("slot=3 space=file"));
    assert!(at(12).contains("error=StaleCursor"));
    assert!(at(13).contains("original_raw=00000801 raw=00000810 modified=true"));
    assert!(at(14).contains("scan_status=unavailable"));
    assert!(at(14).contains("projected_slots=unknown"));
    assert!(at(15).contains("scan_status=complete_projected_lnam"));
    assert!(at(15).contains("projected_slots=0"));
    assert!(at(16).contains("error=InvalidSelection"));
    assert!(at(17).contains("error=InvalidQuery"));
    assert_eq!(fs::read(child).unwrap(), original);
}

#[test]
fn cli_compare_versions_tracks_real_overrides_and_does_not_change_the_document() {
    let dir = ScratchDir::new("compare-versions");
    let base = dir.path().join("Base.esm");
    let patch = dir.path().join("Mod.esp");
    let list = |id, ids: &[u32]| {
        record(
            b"FLST",
            id,
            0,
            &ids.iter()
                .flat_map(|v| sub(b"LNAM", &v.to_le_bytes()))
                .collect::<Vec<_>>(),
        )
    };
    let original = [
        tes4(1, 3, &[]),
        group(
            b"KYWD",
            &[
                record(b"KYWD", 0x801, 0, &[]),
                record(b"KYWD", 0x802, 0, &[]),
            ],
        ),
        group(b"FLST", &[list(0x820, &[0x801, 0x802])]),
    ]
    .concat();
    let modified = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(
            b"FLST",
            &[
                list(0x820, &[0x802, 0x802]),
                list(0x01000840, &[0x801, 0x802]),
            ],
        ),
    ]
    .concat();
    fs::write(&base, &original).unwrap();
    fs::write(&patch, &modified).unwrap();
    let (ok, out, err) = run_script(
        dir.path(),
        "compare.txt",
        &[
            "expect_err compare-versions base.esm:820 0 1".into(),
            format!("open active=Mod.esp {} {}", q(&base), q(&patch)),
            "compare-versions 1:0 base.esm:820 0 1 limit=1".into(),
            "expect_err compare-versions base.esm:820 0 2".into(),
            "expect_err compare-versions-next fields=0".into(),
            "compare-versions-next".into(),
            "expect_err compare-versions-next".into(),
            "compare-versions base.esm:820 0 1 limit=1".into(),
            "replace 1:0 mod.esp:840 0 1".into(),
            "expect_err compare-versions-next".into(),
            "expect_err compare-versions 1:0 mod.esp:840 0 0".into(),
            "compare-versions 1:1 mod.esp:840 0 0".into(),
            "status".into(),
        ],
    );
    assert!(ok, "{out}\n{err}");
    assert!(out.contains("source=base.esm:000820 generation=1 edit_sequence=0 versions=2 draft=excluded body_equality=unknown fields=0:0..1:1 rows=1 has_more=true"));
    assert!(out.contains("side=left plugin=base.esm"));
    assert!(out.contains("side=right plugin=mod.esp"));
    let line = |n: usize| {
        out.lines()
            .find(|s| s.starts_with(&format!("line={n} cmd=version_lnam ")))
            .unwrap()
    };
    assert!(line(3).contains("occurrence=0 left=field:0,raw:00000801,key:base.esm:000801,binding:unknown right=field:0,raw:00000802,key:base.esm:000802,binding:physical_version:"));
    assert!(line(3).ends_with("raw=Different mapped_key=Different"));
    assert!(line(6).ends_with("raw=Same mapped_key=Same"));
    assert!(line(12).contains("occurrence=0 left=field:0,raw:00000801"));
    assert!(out.contains("cmd=status open=true generation=1 edit_sequence=1 dirty=true changes=1"));
    for tag in [
        "NoDocument",
        "InvalidSelection",
        "InvalidQuery",
        "StaleCursor",
        "StaleRevision",
    ] {
        assert!(out.contains(&format!("error={tag}")), "{out}");
    }
    assert_eq!(fs::read(&base).unwrap(), original);
    assert_eq!(fs::read(&patch).unwrap(), modified);
}
