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
const NEW: &str = "NckC17Empty.esp";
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

fn master(flags: u32, dependency: Option<&str>) -> Vec<u8> {
    let mut bytes = EMPTY.to_vec();
    bytes[8..12].copy_from_slice(&flags.to_le_bytes());
    if let Some(name) = dependency {
        bytes.extend(b"MAST");
        bytes.extend(((name.len() + 1) as u16).to_le_bytes());
        bytes.extend(name.as_bytes());
        bytes.extend(b"\0DATA\x08\0\0\0\0\0\0\0\0\0");
        let len = (bytes.len() - 24) as u32;
        bytes[4..8].copy_from_slice(&len.to_le_bytes());
    }
    bytes
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c17-{label}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn output(&self) -> SaveAsRequest {
        SaveAsRequest::new(self.0.clone(), "out")
    }
    fn empty(&self) {
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 0);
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
fn pool() -> Vec<PluginInput> {
    vec![
        input(Z, parent(Z)),
        input("Extra.esm", master(1, None)),
        input(A, parent(A)),
    ]
}
fn opened(inputs: Vec<PluginInput>) -> Document {
    let mut d = Document::new(DocumentConfig::default());
    d.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    d
}

#[test]
fn exact_isolated_output_fresh_reopen_and_distinct_plan_indices() {
    let root = Scratch::new("gold");
    let mut d = opened(pool());
    let r = d.revision();
    let old = d.reader().current().unwrap();
    let sel = d.select_form(&r, Z, 0x800).unwrap();
    let status = d.status();
    let output = root.output().with_byte_limit(118);
    let saved = d
        .initialize_esp(&r, NEW, &[Z, A], &output, CancelControl::none())
        .unwrap();
    assert_eq!(saved.bytes, 118);
    assert_eq!(
        saved.output,
        root.0.canonicalize().unwrap().join("out").join(NEW)
    );
    let bytes = fs::read(&saved.output).unwrap();
    assert_eq!(bytes, GOLD);
    assert_eq!(d.status(), status);
    d.check_revision(&r).unwrap();
    assert_eq!(
        old.registry().session_generation(),
        d.reader()
            .current()
            .unwrap()
            .registry()
            .session_generation()
    );
    assert_eq!(
        d.current_selection().unwrap().unwrap().handle(),
        sel.handle()
    );
    let mut inputs = pool();
    inputs.push(PluginInput::from_memory(NEW, bytes, true));
    let mut reopened = opened(inputs);
    let current = reopened.revision();
    let list = reopened.active_master_list(&current).unwrap();
    assert_eq!(list.declared_masters, [Z, A]);
    let active = list.active.unwrap();
    assert_eq!(active.raw_name, NEW);
    assert!(!active.is_effective_master && !active.is_localized);
    assert_eq!((active.version_count, active.group_count), (0, 0));
    assert_eq!(reopened.status().form_count, 2);
    let ticket = reopened.reserve_own_form(&current).unwrap();
    assert_eq!(ticket.plan().cursor, 0x800);
    assert_eq!(ticket.plan().raw_form_id, 0x02000800);
    assert_eq!(ticket.plan().published_form_id, 0x03000800);
    assert_eq!(ticket.plan().key.namespace().raw_name(), NEW);
    assert_eq!(fs::read(saved.output).unwrap(), GOLD);
}

#[test]
fn names_membership_order_and_budget_fail_before_output() {
    let root = Scratch::new("invalid");
    let d = opened(pool());
    let r = d.revision();
    let before = d.load_order().to_vec();
    for (dest, masters, reason) in [
        (NEW, vec![], "master count"),
        (NEW, vec![Z; 254], "master count"),
        (NEW, vec![A, Z], "master order"),
        (NEW, vec!["absent.esm"], "missing exact master"),
        (NEW, vec!["nckc15zparent.esm"], "missing exact master"),
        (NEW, vec![Z, Z], "DuplicateMaster"),
        (NEW, vec![Z, "nckc15zparent.esm"], "DuplicateMaster"),
        (NEW, vec!["nckc17empty.esp"], "SelfMaster"),
        ("Bad.esl", vec![Z], "UnsupportedExtension"),
        ("../Bad.esp", vec![Z], "InvalidName"),
    ] {
        let err = d
            .initialize_esp(&r, dest, &masters, &root.output(), CancelControl::none())
            .unwrap_err();
        assert!(
            matches!(err,Error::InvalidSelection(ref m) if m.contains(reason)),
            "{err:?}"
        );
        root.empty();
        assert_eq!(d.load_order(), before);
        d.check_revision(&r).unwrap();
    }
    assert!(
        matches!(d.initialize_esp(&r,NEW,&[Z,A],&root.output().with_byte_limit(117),CancelControl::none()),Err(Error::InvalidSelection(m)) if m.contains("OutputLimit"))
    );
    root.empty();
}

#[test]
fn dependencies_must_be_complete_and_acyclic_in_published_order() {
    let root = Scratch::new("graph");
    let mut d = opened(vec![input(A, master(1, Some(Z))), input(Z, parent(Z))]);
    let r = d.revision();
    assert_eq!(d.load_order()[0].raw_name, Z);
    let missing = d
        .initialize_esp(&r, NEW, &[A], &root.output(), CancelControl::none())
        .unwrap_err();
    assert!(
        matches!(missing,Error::OpenFailed{phase:Phase::Masters,ref detail,..} if detail.contains("MissingMaster")),
        "{missing:?}"
    );
    let cycle = OpenRequest::new(vec![
        input(Z, master(1, Some(A))),
        input(A, master(1, Some(Z))),
    ]);
    let err = d.reload(&r, cycle, CancelControl::none()).unwrap_err();
    assert!(
        matches!(err,Error::OpenFailed{phase:Phase::Masters,ref detail,..} if detail.contains("DependencyCycle")),
        "{err:?}"
    );
    d.check_revision(&r).unwrap();
    root.empty();
    let saved = d
        .initialize_esp(&r, NEW, &[Z, A], &root.output(), CancelControl::none())
        .unwrap();
    assert_eq!(fs::read(saved.output).unwrap(), GOLD);
}

#[test]
fn incompatible_masters_and_dirty_active_document_are_rejected() {
    let root = Scratch::new("roles");
    let mut wrong = master(1, None);
    wrong[30..34].copy_from_slice(&0.9f32.to_le_bytes());
    for (name, bytes) in [
        (Z, master(0, None)),
        (Z, master(0x81, None)),
        ("Light.esl", master(0x201, None)),
        ("Other.esp", master(0, None)),
        (Z, wrong),
    ] {
        let d = opened(vec![input(name, bytes)]);
        let err = d
            .initialize_esp(
                &d.revision(),
                NEW,
                &[name],
                &root.output(),
                CancelControl::none(),
            )
            .unwrap_err();
        assert!(
            matches!(err,Error::InvalidSelection(ref s) if s.contains("unsupported master")),
            "{err:?}"
        );
    }
    let mut d = opened(vec![
        input(Z, parent(Z)),
        PluginInput::from_memory("Old.esp", EMPTY.to_vec(), true),
    ]);
    let r = d.revision();
    assert!(matches!(
        d.initialize_esp(&r, NEW, &[Z], &root.output(), CancelControl::none()),
        Err(Error::InvalidSelection(_))
    ));
    d.close(false).unwrap();
    d.open(
        OpenRequest::new(vec![PluginInput::from_memory(
            "Old.esp",
            EMPTY.to_vec(),
            true,
        )]),
        CancelControl::none(),
    )
    .unwrap();
    d.create_glob(&d.revision(), "Existing", 2.0).unwrap();
    let before = d.status();
    let rev = d.revision();
    assert!(matches!(
        d.initialize_esp(&rev, NEW, &[Z], &root.output(), CancelControl::none()),
        Err(Error::UnsavedChanges)
    ));
    assert_eq!(d.status(), before);
    assert_eq!(d.undo_depth(), 1);
    d.check_revision(&rev).unwrap();
    root.empty();
}

#[test]
fn stale_cancel_and_occupied_destination_preserve_reader_and_bytes() {
    let root = Scratch::new("rollback");
    let mut d = opened(pool());
    let first = d.revision();
    let r = d
        .reload(&first, OpenRequest::new(pool()), CancelControl::none())
        .unwrap()
        .revision;
    let prior = d.reader().current().unwrap();
    let foreign = opened(pool());
    for stale in [first, foreign.revision_for_coordinates(r.generation(), 0)] {
        assert!(matches!(
            d.initialize_esp(&stale, NEW, &[Z, A], &root.output(), CancelControl::none()),
            Err(Error::StaleRevision)
        ));
    }
    for phase in [Phase::Admission, Phase::Publish] {
        assert!(
            matches!(d.initialize_esp(&r,NEW,&[Z,A],&root.output(),CancelControl::at_phase(phase)),Err(Error::Cancelled{phase:p,..}) if p==phase)
        );
        root.empty();
    }
    let dir = root.0.join("out");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(NEW), b"previous").unwrap();
    assert!(
        matches!(d.initialize_esp(&r,NEW,&[Z,A],&root.output(),CancelControl::none()),Err(Error::Save(ck_save::Error::Io(e))) if e.kind()==std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(dir.join(NEW)).unwrap(), b"previous");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    d.check_revision(&r).unwrap();
    assert_eq!(
        d.reader()
            .current()
            .unwrap()
            .registry()
            .session_generation(),
        prior.registry().session_generation()
    );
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

#[test]
fn cli_keeps_masterless_bytes_and_fails_closed() {
    let root = Scratch::new("cli");
    let out = run(
        &root.0,
        "expect_err init-esp 0:0 . bad No.esp Z.esm
new-esp Original.esp
expect_err init-esp 1:0 . bad New.esp Z.esm
expect_err init-esp 2:0 . bad New.esp Z.esm
expect_err init-esp
active-masters 1:0
save_as 1:0 . old",
        0,
    );
    for part in ["line=1 expect_err=ok error=NoDocument","line=3 expect_err=ok error=InvalidSelection detail=\"init-esp requires read-only selection\"","line=4 expect_err=ok error=StaleRevision","line=5 expect_err=ok error=InvalidSelection","active=Some(\"Original.esp\") masters=[]"]{
 assert!(out.contains(part),"{out}");
 }
    assert_eq!(fs::read(root.0.join("old/Original.esp")).unwrap(), EMPTY);
    let err = run(
        &root.0,
        "new-esp Initial.esp\ninit-esp 1:1 . bad New.esp Z.esm",
        1,
    );
    assert!(err.contains("phase=DocumentScript line=2 error=StaleRevision"));
    assert!(!root.0.join("bad").exists());
}

fn parents(dir: &Path) {
    for name in [Z, A] {
        fs::write(dir.join(name), parent(name)).unwrap();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_strict_file_refusal_prevents_initialization() {
    let root = Scratch::new("strict");
    parents(&root.0);
    let err = run(
        &root.0,
        &format!("open {Z} {A}\ninit-esp 1:0 . out {NEW} {Z} {A}"),
        1,
    );
    assert!(err.contains("line=1 error=SourceLoad") && err.contains("NonLocalOrUnknownStorage"));
    assert!(!root.0.join("out").exists());
    for name in [Z, A] {
        assert_eq!(fs::read(root.0.join(name)).unwrap(), parent(name));
    }
}

fn file_case(dir: &Path) {
    parents(dir);
    let out = run(
        dir,
        &format!(
            "open {Z} {A}
expect_err init-esp 1:0 . bad {NEW} {A} {Z}
expect_err init-esp 1:0 . bad {NEW} {Z} {Z}
expect_err init-esp 1:0 . bad {NEW} {Z} absent.esm
expect_err init-esp 1:0 . bad {NEW} cancel=Publish {Z} {A}
init-esp 1:0 . out {NEW} {Z} {A}
expect_err init-esp 1:0 . out {NEW} {Z} {A}
active-masters 1:0
reader_status"
        ),
        0,
    );
    for part in [
        "init-esp master order",
        "DuplicateMaster",
        "init-esp missing exact master",
        "line=5 expect_err=ok error=Cancelled phase=Publish",
        "line=6 cmd=init-esp status=ok generation=1 edit_sequence=0",
        "bytes=118",
        "line=7 expect_err=ok error=Save reason=Io",
        "active=None masters=[]",
        "has_view=true generation=1",
    ] {
        assert!(out.contains(part), "{out}");
    }
    assert!(!dir.join("bad").exists());
    let path = dir.join("out").join(NEW);
    assert_eq!(fs::read(&path).unwrap(), GOLD);
    let fresh = run(
        dir,
        &format!(
            "open active={NEW} {Z} {A} out/{NEW}
active-masters 1:0
plan-own-form 1:0
status"
        ),
        0,
    );
    assert!(fresh.contains(&format!("active=Some({NEW:?}) masters=[{Z:?}, {A:?}]")));
    assert!(fresh.contains("cursor=000800 local=000800 raw=02000800 published=02000800"));
    assert!(fresh.contains("dirty=false changes=0 undo_depth=0"));
    assert_eq!(fs::read(path).unwrap(), GOLD);
    for name in [Z, A] {
        assert_eq!(fs::read(dir.join(name)).unwrap(), parent(name));
    }
}

#[test]
#[cfg_attr(not(windows), ignore = "requires strict Windows file inputs")]
fn windows_real_cli_and_fresh_reopen() {
    file_case(&Scratch::new("files").0);
}

#[test]
#[cfg_attr(not(windows), ignore = "requires strict Windows file inputs")]
fn windows_identical_master_replacement_is_stale() {
    let root = Scratch::new("stale");
    parents(&root.0);
    let request =
        OpenRequest::from_paths(vec![root.0.join(Z), root.0.join(A)], None, false).unwrap();
    let d = opened(request.plugins);
    let before = d.status();
    let r = d.revision();
    fs::rename(root.0.join(Z), root.0.join("held.esm")).unwrap();
    fs::write(root.0.join(Z), parent(Z)).unwrap();
    assert!(matches!(
        d.initialize_esp(&r, NEW, &[Z, A], &root.output(), CancelControl::none()),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert_eq!(d.status(), before);
    d.check_revision(&r).unwrap();
    assert!(!root.0.join("out").exists());
    assert_eq!(fs::read(root.0.join("held.esm")).unwrap(), parent(Z));
    for name in [Z, A] {
        assert_eq!(fs::read(root.0.join(name)).unwrap(), parent(name));
    }
}

#[test]
#[ignore = "Windows only, explicit fresh absolute NCK_C17_NATIVE_DIR for disposable native observation"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let root = PathBuf::from(
        std::env::var_os("NCK_C17_NATIVE_DIR").expect("new disposable directory required"),
    );
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    file_case(&root);
    fs::remove_file(root.join("commands.txt")).unwrap();
}
