use ck_document::{
    CancelControl, Document, DocumentConfig, Error, OpenRequest, Phase, PluginInput, SaveAsRequest,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const Z: &str = "NckC15ZParent.esm";
const A: &str = "NckC15AParent.esm";
const NEW: &str = "NckC18Child.esp";
const EMPTY: &[u8; 42] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0";
const GOLD: &[u8; 118] = b"TES4\x5e\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0\
MAST\x12\0NckC15ZParent.esm\0DATA\x08\0\0\0\0\0\0\0\0\0\
MAST\x12\0NckC15AParent.esm\0DATA\x08\0\0\0\0\0\0\0\0\0";
fn parent(name: &str) -> Vec<u8> {
    let mut bytes = b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
HEDR\x0c\x0033s?\x01\0\0\0\x01\x08\0\0GRUPN\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0\
GLOB\x1e\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x0e\0"
        .to_vec();
    bytes.extend(match name {
        Z => b"NckC15ZGlobal\0FLTV\x04\0\0\x004A",
        A => b"NckC15AGlobal\0FLTV\x04\0\0\0\xb4A",
        _ => panic!(),
    });
    assert_eq!(bytes.len(), 120);
    bytes
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c18-{label}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn output(&self) -> SaveAsRequest {
        SaveAsRequest::new(self.0.clone(), "out")
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn input(name: &str, bytes: Vec<u8>) -> PluginInput {
    PluginInput::from_memory(name, bytes, false)
}
fn run(dir: &Path, script: &str, code: i32) -> String {
    fs::write(dir.join("commands.txt"), script).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let out = String::from_utf8(result.stdout).unwrap();
    let err = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(code), "{out}\n{err}");
    assert_eq!(out.contains("status=complete coverage=partial"), code == 0);
    assert_eq!(err.is_empty(), code == 0);
    println!("{out}{err}");
    format!("{out}{err}")
}

#[path = "../../ck-document/src/test_sha256.rs"]
mod hash;
use ck_document::{AllPendingChangesQuery, OwnFormError, PendingChange};
use ck_edit::CreateGlobError;

const X: &str = "Other.esm";
fn extra() -> Vec<u8> {
    let mut bytes = EMPTY.to_vec();
    bytes[8] = 1;
    bytes
}
fn initial() -> Vec<u8> {
    let mut bytes = GOLD.to_vec();
    bytes[22..24].copy_from_slice(&[0x96, 0x5a]);
    bytes
}
fn expected(duplicate: bool) -> Vec<u8> {
    let mut bytes = initial();
    bytes[34] = 2;
    if duplicate {
        bytes[38] = 1;
        bytes.extend(b"GRUPL\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x1c\0\0\0\0\0\0\0\0\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x0c\0NckC18Clone\0FLTV\x04\0\0\0\xb4A");
        assert_eq!(bytes.len(), 194);
    } else {
        bytes.extend(b"GRUPN\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x1e\0\0\0\0\0\0\0\0\x08\0\x01\0\0\0\0\x83\0\0\0EDID\x0e\0NckC15AGlobal\0FLTV\x04\0\0\0\xb4A");
        assert_eq!(bytes.len(), 196);
    }
    bytes
}
fn inputs(active: Vec<u8>) -> Vec<PluginInput> {
    vec![
        input(Z, parent(Z)),
        input(X, extra()),
        input(A, parent(A)),
        PluginInput::from_memory(NEW, active, true),
    ]
}
fn open(plugins: Vec<PluginInput>) -> Document {
    let mut d = Document::new(DocumentConfig::default());
    d.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    d
}
fn check(d: &Document, duplicate: bool) {
    let reg = d.view().unwrap().registry();
    let active = reg.plugin(reg.active_plugin_idx().unwrap()).unwrap();
    assert_eq!(
        active.hedr.next_form_id,
        if duplicate { 0x801 } else { 0x800 }
    );
    assert_eq!(active.hedr.num_records, 2);
    assert_eq!(active.versions.len(), 1);
    let v = reg.version(active.versions[0]).unwrap();
    assert_eq!(
        v.raw_form_id(),
        if duplicate { 0x02000800 } else { 0x01000800 }
    );
    let info = d.inspect_typed_form(&d.revision(), v.form_handle).unwrap();
    let ck_document::TypedInspectionPayload::GlobV131 { fields, .. } = info.payload else {
        panic!()
    };
    assert_eq!(fields.fltv.unwrap().raw_bits(), 0x41b40000);
    assert_eq!(
        fields.edid.unwrap().raw_bytes().strip_suffix(&[0]).unwrap(),
        if duplicate {
            "NckC18Clone"
        } else {
            "NckC15AGlobal"
        }
        .as_bytes()
    );
    assert_eq!(
        v.form_handle,
        d.find_form(if duplicate { NEW } else { A }, 0x800).unwrap()
    );
    assert_eq!(
        v.namespace_idx,
        reg.plugins()[if duplicate { 3 } else { 2 }].idx
    );
    assert_eq!(
        reg.form(v.form_handle).unwrap().versions.len(),
        if duplicate { 1 } else { 2 }
    );
    assert_eq!(
        d.active_master_list(&d.revision())
            .unwrap()
            .declared_masters,
        [Z, A]
    );
    assert_ne!(v.form_handle, d.find_form(Z, 0x800).unwrap());
}
fn roundtrip(duplicate: bool) {
    let root = Scratch::new(if duplicate { "dup" } else { "override" });
    let mut d = open(inputs(initial()));
    let r = d.revision();
    let old = d.select_form(&r, A, 0x800).unwrap();
    let c = if duplicate {
        d.duplicate_glob(&r, old.handle(), "NckC18Clone", CancelControl::none())
    } else {
        d.override_glob(&r, old.handle(), CancelControl::none())
    }
    .unwrap();
    assert_eq!(
        (c.raw_form_id, c.published_form_id),
        if duplicate {
            (0x02000800, 0x03000800)
        } else {
            (0x01000800, 0x02000800)
        }
    );
    assert_eq!(c.bits, 0x41b40000);
    assert_eq!(d.generation(), 2);
    assert!(d.current_selection().unwrap().is_none());
    assert_eq!(d.undo_depth(), 1);
    check(&d, duplicate);
    let r2 = d.revision();
    let before = d.status();
    assert!(matches!(
        d.override_glob(&r, old.handle(), CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.override_glob(&r2, c.form, CancelControl::none()),
        Err(Error::Creation(CreateGlobError::DraftNotClean))
    ));
    assert_eq!(d.status(), before);
    let owner = if duplicate { NEW } else { A };
    for ns in [owner, Z] {
        let page = d
            .all_pending_changes(
                &r2,
                &AllPendingChangesQuery {
                    namespace: Some(ns.into()),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        if ns == owner {
            assert!(
                matches!(page.changes.as_slice(),[PendingChange::CreatedGlob{source,bits:0x41b40000}] if source.handle()==c.form)
            );
        } else {
            assert!(page.changes.is_empty())
        }
    }
    d.undo_steps(&r2, 1).unwrap();
    assert!(!d.is_dirty());
    assert_eq!(d.redo_depth(), 1);
    assert_eq!(d.status().form_count, 2);
    assert!(d.find_form(NEW, 0x800).is_none());
    let undo = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "undo"))
        .unwrap();
    assert_eq!(fs::read(undo.output).unwrap(), initial());
    d.redo_steps(&d.revision(), 1).unwrap();
    check(&d, duplicate);
    assert_eq!((d.generation(), d.revision().edit_sequence()), (4, 3));
    let status = d.status();
    let rev = d.revision();
    assert!(matches!(
        d.save_as_cancellable(
            &rev,
            &root.output(),
            CancelControl::at_phase(Phase::Publish)
        ),
        Err(Error::Save(ck_save::Error::Cancelled))
    ));
    assert!(!root.0.join("out").exists());
    let saved = d.save_as(&rev, &root.output()).unwrap();
    assert_eq!(saved.changed_globs, 1);
    let bytes = fs::read(&saved.output).unwrap();
    assert_eq!(bytes, expected(duplicate));
    println!(
        "duplicate={duplicate} bytes={} sha256={}",
        bytes.len(),
        hash::sha256_hex(&bytes)
    );
    assert!(matches!(
        d.save_as(&rev, &root.output()),
        Err(Error::Save(ck_save::Error::Io(_)))
    ));
    assert_eq!(fs::read(saved.output).unwrap(), bytes);
    assert_eq!(d.status(), status);
    let mut fresh = open(inputs(bytes));
    check(&fresh, duplicate);
    let prior = fresh.status();
    let from = fresh.find_form(A, 0x800).unwrap();
    assert!(fresh
        .override_glob(&fresh.revision(), from, CancelControl::none())
        .is_err());
    assert_eq!(fresh.status(), prior);
}
#[test]
fn duplicate_own_bytes_history_and_reopen() {
    roundtrip(true)
}
#[test]
fn override_inherited_bytes_history_and_reopen() {
    roundtrip(false)
}
#[test]
fn revision_reservation_collision_and_cancel_are_atomic() {
    let mut d = open(inputs(initial()));
    let r = d.revision();
    let from = d.select_form(&r, A, 0x800).unwrap().handle();
    let prior = d.status();
    let ticket = d.reserve_own_form(&r).unwrap();
    assert!(matches!(
        d.duplicate_glob(&r, from, "New", CancelControl::none()),
        Err(Error::OwnForm(OwnFormError::Reserved))
    ));
    d.cancel_own_form(ticket).unwrap();
    for id in ["nckC15zGLOBAL", "NckC15AGlobal"] {
        assert!(matches!(
            d.duplicate_glob(&r, from, id, CancelControl::none()),
            Err(Error::Creation(CreateGlobError::EditorIdCollision))
        ));
    }
    for id in ["", "bad id", &"X".repeat(256)] {
        assert!(matches!(
            d.duplicate_glob(&r, from, id, CancelControl::none()),
            Err(Error::Creation(CreateGlobError::Candidate(
                ck_fields::GlobCandidateError::InvalidEdid
            )))
        ));
    }
    let other = open(inputs(initial()));
    assert!(matches!(
        d.override_glob(&other.revision(), from, CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    for dup in [true, false] {
        let cancel = CancelControl::at_phase(Phase::Publish);
        let result = if dup {
            d.duplicate_glob(&r, from, "New", cancel)
        } else {
            d.override_glob(&r, from, cancel)
        };
        assert!(
            matches!(
                result,
                Err(Error::Cancelled {
                    phase: Phase::Publish,
                    ..
                })
            ),
            "{result:?}"
        );
        assert_eq!(d.status(), prior);
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), from);
        d.check_revision(&r).unwrap();
        assert_eq!(
            d.reader()
                .current()
                .unwrap()
                .registry()
                .plugins()
                .last()
                .unwrap()
                .versions
                .len(),
            0
        );
    }
    let z = d.find_form(Z, 0x800).unwrap();
    let result = d.override_glob(&r, z, CancelControl::none()).unwrap();
    assert_eq!(
        (result.raw_form_id, result.published_form_id, result.bits),
        (0x800, 0x800, 0x41340000)
    );
}
#[test]
fn undeclared_unresolved_unsupported_and_unproven() {
    let mut plugins = inputs(initial());
    plugins.remove(2);
    let mut d = Document::new(Default::default());
    assert!(d
        .open(OpenRequest::new(plugins), CancelControl::none())
        .is_err());
    assert!(!d.is_open());
    let mut plugins = inputs(initial());
    let mut x = parent(A);
    x[96] = b'X';
    plugins[1] = input(X, x);
    let mut d = open(plugins);
    let from = d.find_form(X, 0x800).unwrap();
    assert!(matches!(
        d.override_glob(&d.revision(), from, CancelControl::none()),
        Err(Error::Creation(CreateGlobError::Binding))
    ));
    for offset in [74, 86, 119] {
        let mut plugins = inputs(initial());
        let mut a = parent(A);
        a[offset] = if offset == 119 { 0x7f } else { 1 };
        if offset == 119 {
            a[118] = 0xc0
        }
        plugins[2] = input(A, a);
        let mut d = open(plugins);
        let before = d.status();
        let from = d.find_form(A, 0x800).unwrap();
        assert!(d
            .override_glob(&d.revision(), from, CancelControl::none())
            .is_err());
        assert_eq!(d.status(), before);
    }
    let mut plugins = inputs(initial());
    plugins[1] = input("Other.esp", EMPTY.to_vec());
    let mut d = open(plugins);
    let from = d.find_form(A, 0x800).unwrap();
    assert!(matches!(
        d.override_glob(&d.revision(), from, CancelControl::none()),
        Err(Error::Creation(CreateGlobError::UnsupportedPlugin))
    ));
}

fn write_inputs(dir: &Path) {
    for (name, bytes) in [
        (Z, parent(Z)),
        (X, extra()),
        (A, parent(A)),
        (NEW, initial()),
    ] {
        fs::write(dir.join(name), bytes).unwrap();
    }
}
fn verify_bytes(path: &Path, expected: &[u8]) {
    let actual = fs::read(path).unwrap();
    let digest = hash::sha256_hex(&actual);
    assert_eq!(actual.len(), expected.len());
    assert_eq!(digest, hash::sha256_hex(expected));
    assert_eq!(actual, expected);
    println!(
        "{:?} bytes={} sha256={digest}",
        path.file_name().unwrap(),
        actual.len()
    );
}
fn originals(dir: &Path) {
    for (name, bytes) in [
        (Z, parent(Z)),
        (X, extra()),
        (A, parent(A)),
        (NEW, initial()),
    ] {
        verify_bytes(&dir.join(name), &bytes);
    }
}
fn start() -> String {
    format!("open active={NEW} {Z} {X} {A} {NEW}")
}
#[test]
fn real_cli_stale_and_masterless_rejections() {
    let root = Scratch::new("controls");
    for cmd in [
        "duplicate-glob 1:0 Seed.esp:800 Clone",
        "override-glob 1:0 Seed.esp:800",
    ] {
        let text = run(
            &root.0,
            &format!("new-esp Seed.esp\ncreate-glob 1:0 Seed 41B40000\n{cmd}\nsave_as 2:1 . out"),
            1,
        );
        assert!(text.contains("line=3 error=StaleRevision"));
        let text = run(
            &root.0,
            &format!("new-esp Seed.esp Seed 41B40000\n{cmd}\nsave_as 1:0 . out"),
            1,
        );
        assert!(text.contains("line=2 error=Creation"));
        assert!(!root.0.join("out").exists());
    }
}
#[cfg(target_os = "linux")]
#[test]
fn linux_strict_locality_refuses_before_mutation() {
    let root = Scratch::new("linux");
    write_inputs(&root.0);
    originals(&root.0);
    let text = run(
        &root.0,
        &format!("{}\noverride-glob 1:0 {A}:800\nsave_as 2:1 . out", start()),
        1,
    );
    assert!(text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage"));
    originals(&root.0);
    assert!(!root.0.join("out").exists());
}
fn file_case(dir: &Path) {
    write_inputs(dir);
    originals(dir);
    for (dup, cmd, out, owner, ids) in [
        (
            true,
            format!("duplicate-glob 1:0 {A}:800 NckC18Clone"),
            "duplicate",
            NEW,
            "raw=02000800 published=03000800",
        ),
        (
            false,
            format!("override-glob 1:0 {A}:800"),
            "override",
            A,
            "raw=01000800 published=02000800",
        ),
    ] {
        let err = run(
            dir,
            &format!("{}\n{cmd} cancel=Publish\nsave_as 2:1 . {out}", start()),
            1,
        );
        assert!(err.contains("line=2 error=Cancelled phase=Publish"));
        assert!(!dir.join(out).exists());
        let text = run(
            dir,
            &format!(
                "{}
expect_err duplicate-glob 1:0 {A}:800 nckc15zglobal
{cmd}
expect_err {cmd}
expect_err override-glob 2:1 {A}:800
undo 2:1
redo 3:2
save_as 4:3 . {out}
expect_err save_as 4:3 . {out}
status",
                start()
            ),
            0,
        );
        for fragment in [
            "EditorIdCollision",
            &format!(
                "form={}:000800 {ids} effective_bits=41B40000",
                owner.to_ascii_lowercase()
            ),
            "line=4 expect_err=ok error=StaleRevision",
            "DraftNotClean",
            "line=9 expect_err=ok error=Save reason=Io",
            "generation=4 edit_sequence=3 dirty=true",
        ] {
            assert!(text.contains(fragment), "{text}");
        }
        let path = dir.join(out).join(NEW);
        verify_bytes(&path, &expected(dup));
        let fresh=run(dir,&format!("open active={NEW} {Z} {X} {A} {out}/{NEW}\nactive-masters 1:0\ninspect-typed {owner}:800\nplan-own-form 1:0\nstatus"),0);
        assert!(fresh.contains(&format!("masters=[{Z:?}, {A:?}]")));
        assert!(fresh.contains("raw_bits=41B40000 "));
        assert!(fresh.contains(if dup {
            "raw=02000801 published=03000801"
        } else {
            "raw=02000800 published=03000800"
        }));
        verify_bytes(&path, &expected(dup));
        originals(dir);
    }
    fs::remove_file(dir.join("commands.txt")).unwrap();
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows file inputs")]
fn windows_cli_history_fresh_reopen() {
    file_case(&Scratch::new("files").0)
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows file inputs")]
fn windows_stale_master() {
    let root = Scratch::new("replacement");
    write_inputs(&root.0);
    let request = OpenRequest::from_paths(
        [Z, X, A, NEW].map(|n| root.0.join(n)).to_vec(),
        Some(NEW),
        false,
    )
    .unwrap();
    let mut renamed = request.plugins.clone();
    renamed[1].name = "Alias.esm".to_string();
    let mut alias = open(renamed);
    assert!(matches!(
        alias.override_glob(
            &alias.revision(),
            alias.find_form(A, 0x800).unwrap(),
            CancelControl::none()
        ),
        Err(Error::Creation(CreateGlobError::SourceMismatch))
    ));
    let mut d = open(request.plugins);
    let from = d.find_form(A, 0x800).unwrap();
    let before = d.status();
    fs::rename(root.0.join(A), root.0.join("held.esm")).unwrap();
    fs::write(root.0.join(A), parent(A)).unwrap();
    assert!(matches!(
        d.override_glob(&d.revision(), from, CancelControl::none()),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert_eq!(d.status(), before);
    originals(&root.0);
    verify_bytes(&root.0.join("held.esm"), &parent(A));
}
#[test]
#[ignore = "Windows only, fresh absolute NCK_C18_NATIVE_DIR required"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let dir = PathBuf::from(std::env::var_os("NCK_C18_NATIVE_DIR").unwrap());
    assert!(dir.is_absolute());
    fs::create_dir(&dir).unwrap();
    file_case(&dir);
}

#[test]
fn source_limit_exact_boundary_and_stale_handle() {
    for budget in [593, 594] {
        let mut d = Document::new(DocumentConfig {
            source_budget: budget,
            ..Default::default()
        });
        d.open(OpenRequest::new(inputs(initial())), CancelControl::none())
            .unwrap();
        let r = d.revision();
        let from = d.find_form(A, 0x800).unwrap();
        let status = d.status();
        let result = d.duplicate_glob(&r, from, "NckC18Clone", CancelControl::none());
        if budget == 593 {
            assert!(matches!(
                result,
                Err(Error::SourceBudgetExceeded {
                    size: 194,
                    remaining: 193,
                    ..
                })
            ));
            assert_eq!(d.status(), status);
            d.check_revision(&r).unwrap();
        } else {
            result.unwrap();
            d.undo_steps(&d.revision(), 1).unwrap();
            let before = d.status();
            assert!(matches!(
                d.duplicate_glob(&d.revision(), from, "NckC18Clone", CancelControl::none()),
                Err(Error::StaleHandle)
            ));
            assert_eq!(d.status(), before);
            assert_eq!(d.redo_depth(), 1);
        }
    }
}

#[test]
fn light_active_and_missing_active_refused() {
    for (flag, active) in [(0, false), (0x200u32, true)] {
        let mut bytes = initial();
        bytes[8..12].copy_from_slice(&flag.to_le_bytes());
        let mut plugins = inputs(initial());
        plugins[3] = PluginInput::from_memory(NEW, bytes, active);
        let mut d = open(plugins);
        let status = d.status();
        let from = d.find_form(A, 0x800).unwrap();
        assert!(matches!(
            d.override_glob(&d.revision(), from, CancelControl::none()),
            Err(Error::OwnForm(OwnFormError::UnsupportedPlugin))
        ));
        assert_eq!(d.status(), status);
    }
}

#[test]
fn one_master_canonical_header_preserves_bits_and_cursor() {
    let mut active = GOLD[..80].to_vec();
    active[4] = 56;
    let mut source = parent(Z);
    source[116..].copy_from_slice(&0x80000000u32.to_le_bytes());
    let mut d = open(vec![
        input(Z, source),
        PluginInput::from_memory(NEW, active, true),
    ]);
    let from = d.find_form(Z, 0x800).unwrap();
    let result = d
        .override_glob(&d.revision(), from, CancelControl::none())
        .unwrap();
    assert_eq!(
        (result.bits, result.raw_form_id, result.published_form_id),
        (0x80000000, 0x800, 0x800)
    );
    let plan = d.reserve_own_form(&d.revision()).unwrap();
    assert_eq!(plan.plan().raw_form_id, 0x01000800);
}
