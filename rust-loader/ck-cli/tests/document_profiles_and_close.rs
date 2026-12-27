use ck_document::{
    CancelControl, Command, CommandOutput, Document, DocumentConfig, Error, LoadProfile,
    OpenRequest, PluginInput, FULL_SINGLE_GEN_SESSION_BUDGET, FULL_TWO_GEN_SESSION_BUDGET,
};
use ck_session::Phase;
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
            .join(format!("prof-{label}-{}-{seq}", std::process::id()));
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
        2u32.to_le_bytes(),
        0x803u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr));
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    [tes4, group(b"KYWD", &[k1, k2])].concat()
}

fn mod_esp_bytes(slots: &[u32]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        1u32.to_le_bytes(),
        0x802u32.to_le_bytes(),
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
    let body: Vec<u8> = slots
        .iter()
        .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .collect();
    let flst = record(b"FLST", 0x01000801, 0, &body);
    [tes4, group(b"FLST", &[flst])].concat()
}

fn run_cli(extra_args: &[&str], script_path: &Path) -> (bool, String, String) {
    let out = ProcessCommand::new(env!("CARGO_BIN_EXE_ck-cli"))
        .args(extra_args)
        .arg("--document-script")
        .arg(script_path)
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
fn document_api_close_unpublishes_reader_retains_held_view_and_advances_generation() {
    let cfg = DocumentConfig::default().with_max_generations(1).unwrap();
    let mut doc = Document::new(cfg);
    let reader = doc.reader();
    assert!(reader.current().is_none());

    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
        PluginInput::from_memory("Mod.esp", mod_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    assert_eq!(open1.generation, 1);
    let held_v1 = reader.current().unwrap();
    assert_eq!(held_v1.generation(), 1);

    let flst1 = doc.find_form("mod.esp", 0x801).unwrap();
    let CommandOutput::Edited {
        revision: dirty_rev,
        ..
    } = doc
        .execute(Command::ReplaceListSlot {
            revision: open1.revision,
            form: flst1,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };

    assert!(matches!(doc.close(false), Err(Error::UnsavedChanges)));
    assert_eq!(reader.current().unwrap().generation(), 1);

    let closed_rev = doc.close(true).unwrap();
    assert!(reader.current().is_none());
    assert_eq!(held_v1.generation(), 1);
    assert_eq!(held_v1.forms().len(), 3);

    let blocked_while_held = doc.open(req.clone(), CancelControl::none()).unwrap_err();
    assert!(matches!(
        blocked_while_held,
        Error::OpenFailed {
            phase: Phase::Admission,
            ..
        }
    ));
    assert!(reader.current().is_none());

    drop(held_v1);
    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(reader.current().unwrap().generation(), 2);

    let flst2 = doc.find_form("mod.esp", 0x801).unwrap();
    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: dirty_rev,
            form: flst2,
            index: 0,
            original_value_from: 1,
        }),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.execute(Command::Undo {
            revision: closed_rev,
        }),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: open2.revision,
            form: flst1,
            index: 0,
            original_value_from: 1,
        }),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
}

#[test]
fn cli_e2e_close_unpublishes_reader_rejects_stale_tokens_and_advances_generation() {
    let dir = ScratchDir::new("close-reader");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, mod_esp_bytes(&[0x801, 0x802])).unwrap();

    let script = dir.path().join("close.txt");
    let lines = vec![
        "reader_status".into(),
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "reader_status".into(),
        "replace 1:0 mod.esp:000801 0 1".into(),
        "expect_err close".into(),
        "reader_status".into(),
        "close discard".into(),
        "reader_status".into(),
        "expect_err replace 1:1 mod.esp:000801 0 1".into(),
        "expect_err undo 0:1".into(),
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "reader_status".into(),
        "expect_err replace 1:1 mod.esp:000801 0 1".into(),
        "expect_err replace 0:1 mod.esp:000801 0 1".into(),
        "replace 2:0 mod.esp:000801 0 1".into(),
    ];
    fs::write(&script, lines.join("\n")).unwrap();

    let (ok, stdout, stderr) = run_cli(&[], &script);
    assert!(ok, "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("line=1 cmd=reader_status has_view=false generation=0"));
    assert!(stdout.contains("line=3 cmd=reader_status has_view=true generation=1"));
    assert!(stdout.contains("line=5 expect_err=ok error=UnsavedChanges"));
    assert!(stdout.contains("line=6 cmd=reader_status has_view=true generation=1"));
    assert!(stdout.contains("line=7 cmd=close status=ok generation=0 edit_sequence=1"));
    assert!(stdout.contains("line=8 cmd=reader_status has_view=false generation=0"));
    assert!(stdout.contains("line=9 expect_err=ok error=NoDocument"));
    assert!(stdout.contains("line=10 expect_err=ok error=NoDocument"));
    assert!(stdout.contains("line=11 cmd=open status=ok generation=2 edit_sequence=0"));
    assert!(stdout.contains("line=12 cmd=reader_status has_view=true generation=2"));
    assert!(stdout.contains("line=13 expect_err=ok error=StaleRevision"));
    assert!(stdout.contains("line=14 expect_err=ok error=StaleRevision"));
    assert!(stdout.contains("line=15 cmd=replace status=ok generation=2 edit_sequence=1"));
}

#[test]
fn cli_e2e_profile_selection_preserves_strict_default_and_enforces_bounds() {
    let dir = ScratchDir::new("profiles");
    let base = dir.path().join("Base.esm");
    let child = dir.path().join("Mod.esp");
    fs::write(&base, base_esm_bytes()).unwrap();
    fs::write(&child, mod_esp_bytes(&[0x801, 0x802])).unwrap();

    let synth_script = dir.path().join("synth.txt");
    let synth_lines = vec![
        format!("open active=Mod.esp {} {}", q(&base), q(&child)),
        "replace 1:0 mod.esp:000801 0 1".into(),
        format!("open discard active=Mod.esp {} {}", q(&base), q(&child)),
        "close".into(),
        "reader_status".into(),
    ];
    fs::write(&synth_script, synth_lines.join("\n")).unwrap();

    let (ok_strict, out_strict, err_strict) = run_cli(&[], &synth_script);
    assert!(ok_strict, "stdout:\n{out_strict}\nstderr:\n{err_strict}");
    assert!(out_strict.contains(
        "cmd=config profile=strict session_budget=536870912 max_generations=2 registry_bytes=268435456 structural_bytes=16777216 forms=2000000 compact_opaque=false ck_1_11_246=false workers=1 batch=1"
    ));

    let (ok_full, out_full, err_full) = run_cli(
        &[
            "--profile",
            "full",
            "--workers",
            "4",
            "--batch",
            "128",
            "--session-budget-mib",
            "3584",
        ],
        &synth_script,
    );
    assert!(ok_full, "stdout:\n{out_full}\nstderr:\n{err_full}");
    assert!(out_full.contains(
        "cmd=config profile=full session_budget=3758096384 max_generations=2 registry_bytes=3221225472 structural_bytes=67108864 forms=2200000 compact_opaque=true ck_1_11_246=false workers=4 batch=128"
    ));
    assert!(out_full.contains("cmd=open status=ok generation=2 edit_sequence=0"));
    assert!(out_full.contains("cmd=reader_status has_view=false generation=0"));

    let compat_script = dir.path().join("compat.txt");
    let compat_lines = vec![
        "status".into(),
        format!("expect_err open active=Mod.esp {} {}", q(&base), q(&child)),
        "reader_status".into(),
    ];
    fs::write(&compat_script, compat_lines.join("\n")).unwrap();

    let (ok_compat, out_compat, err_compat) =
        run_cli(&["--profile", "full-ck-1.11.246"], &compat_script);
    assert!(ok_compat, "stdout:\n{out_compat}\nstderr:\n{err_compat}");
    assert!(out_compat.contains(&format!(
        "cmd=config profile=full-ck-1.11.246 session_budget={FULL_TWO_GEN_SESSION_BUDGET} max_generations=2 registry_bytes=3221225472 structural_bytes=67108864 forms=2200000 compact_opaque=true ck_1_11_246=true workers=4 batch=128"
    )));
    assert!(out_compat.contains("error=OpenFailed phase=Links detail=\"missing base\""));
    assert!(out_compat.contains("cmd=reader_status has_view=false generation=0"));

    let compat_cfg = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246);
    assert_eq!(compat_cfg.session_budget, FULL_TWO_GEN_SESSION_BUDGET);
    assert_eq!(
        compat_cfg.save_verifier_session_budget(),
        FULL_SINGLE_GEN_SESSION_BUDGET
    );

    for bad_args in [
        &["--profile", "unknown"][..],
        &["--profile", "full", "--full"][..],
        &["--session-budget-mib", "0"][..],
        &["--session-budget-mib", "8000"][..],
        &["--max-generations", "0"][..],
        &["--max-generations", "5"][..],
    ] {
        let (ok_bad, _, err_bad) = run_cli(bad_args, &compat_script);
        assert!(!ok_bad, "expected failure for {bad_args:?}");
        assert!(err_bad.contains("phase=Arguments"), "{err_bad}");
    }

    let doc_opt_only = ProcessCommand::new(env!("CARGO_BIN_EXE_ck-cli"))
        .args(["--session-budget-mib", "3584"])
        .arg(&base)
        .output()
        .unwrap();
    assert!(!doc_opt_only.status.success());
    assert!(String::from_utf8(doc_opt_only.stderr)
        .unwrap()
        .contains("DocumentOption_without_DocumentScript"));
}

#[test]
fn document_api_budget_refusal_retains_prior_valid_dirty_generation_until_close() {
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
        PluginInput::from_memory("Mod.esp", mod_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let mut probe = Document::new(DocumentConfig::default());
    let sample = probe.open(req.clone(), CancelControl::none()).unwrap();

    let mut cfg = DocumentConfig::default();
    cfg.session_budget = sample.retained_bytes + 4096;
    cfg.max_generations = 2;
    let mut doc = Document::new(cfg);
    let reader = doc.reader();
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    let flst1 = doc.find_form("mod.esp", 0x801).unwrap();
    let CommandOutput::Edited { .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: open1.revision,
            form: flst1,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };

    let err = doc
        .open(
            req.clone().with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::OpenFailed { .. }));
    assert_eq!(doc.generation(), 1);
    assert!(doc.is_dirty());
    assert_eq!(reader.current().unwrap().generation(), 1);
    assert_eq!(doc.projected_slots(flst1).unwrap()[0].raw, 0x802);

    doc.close(true).unwrap();
    assert!(reader.current().is_none());

    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert!(!doc.is_dirty());
    assert_eq!(reader.current().unwrap().generation(), 2);
}
