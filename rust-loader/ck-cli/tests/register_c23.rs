use ck_document::{
    CancelControl, Document, DocumentConfig, Error, OpenRequest, Phase, PluginInput, SaveAsRequest,
};
use ck_edit::CreateGlobError;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const Z: &str = "Z23.esm";
const A: &str = "A23.esm";
const X: &str = "Other.esm";
const CHILD: &str = "NckC23.esp";
const EMPTY: &[u8; 42] =
    b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0";
const HEADER:&[u8;98]=b"TES4\x4a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0MAST\x08\0Z23.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x08\0A23.esm\0DATA\x08\0\0\0\0\0\0\0\0\0";
const GROUP: &[u8; 24] = b"GRUP\x48\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0";
struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c23-{label}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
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

fn parent(name: &str) -> Vec<u8> {
    let mut b = EMPTY.to_vec();
    b[34] = 2;
    b[38] = 1;
    b.extend(GROUP);
    b.extend(b"GLOB\x18\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x08\0");
    b.extend(match name {
        Z => b"NckC23Z\0FLTV\x04\0\0\x004A",
        A => b"NckC23A\0FLTV\x04\0\0\0\xb4A",
        _ => panic!(),
    });
    assert_eq!(b.len(), 114);
    b
}
fn save(root: &Scratch, d: &mut Document, leaf: &str) -> Vec<u8> {
    let r = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), leaf))
        .unwrap();
    fs::read(r.output).unwrap()
}
fn inputs(bytes: Vec<u8>) -> Vec<PluginInput> {
    vec![
        input(Z, parent(Z)),
        input(X, EMPTY.to_vec()),
        input(A, parent(A)),
        PluginInput::from_memory(CHILD, bytes, true),
    ]
}
fn open(plugins: Vec<PluginInput>) -> Document {
    let mut d = Document::new(Default::default());
    d.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    d
}

const OLD: &str = "Clone23";
fn record(raw: u32, name: &str, bits: u32) -> Vec<u8> {
    let mut b = b"GLOB".to_vec();
    b.extend((17 + name.len() as u32).to_le_bytes());
    b.extend([0; 4]);
    b.extend(raw.to_le_bytes());
    b.extend([0, 0, 0, 0, 131, 0, 0, 0]);
    b.extend(b"EDID");
    b.extend((1 + name.len() as u16).to_le_bytes());
    b.extend(name.as_bytes());
    b.extend(b"\0FLTV\x04\0");
    b.extend(bits.to_le_bytes());
    b
}
fn image(name: &str) -> Vec<u8> {
    let mut b = HEADER.to_vec();
    b[22..24].copy_from_slice(&[0x96, 0x5a]);
    b[34] = 4;
    b[38] = 2;
    b.extend(GROUP);
    b.extend(record(0x02000800, name, 0x80000000));
    b.extend(record(0x01000800, "NckC23A", 0x41b40000));
    b.extend(record(0x02000801, "Again23", 0x41340000));
    let size = (b.len() - 98) as u32;
    b[102..106].copy_from_slice(&size.to_le_bytes());
    b
}
fn assert_name(d: &Document, name: &str) {
    let form = d.find_form(CHILD, 0x800).unwrap();
    let info = d.inspect_typed_form(&d.revision(), form).unwrap();
    assert_eq!(info.winner_raw_form_id, Some(0x02000800));
    let ck_document::TypedInspectionPayload::GlobV131 { fields, .. } = info.payload else {
        panic!()
    };
    assert_eq!(
        fields.edid.unwrap().raw_bytes(),
        format!("{name}\0").as_bytes()
    );
    assert_eq!(fields.fltv.unwrap().raw_bits(), 0x80000000);
    let reg = d.view().unwrap().registry();
    let active = reg.plugin(reg.active_plugin_idx().unwrap()).unwrap();
    assert_eq!(
        (active.hedr.num_records, active.hedr.next_form_id),
        (4, 0x802)
    );
    assert_eq!(active.versions.len(), 3);
}
#[test]
fn complete_images_and_history() {
    let root = Scratch::new("oracle");
    for (i, name) in ["A", "cLONE23", "Updated", "A_longer_name", &"Z".repeat(255)]
        .into_iter()
        .enumerate()
    {
        let mut d = open(inputs(image(OLD)));
        let r = d.revision();
        let h = d.select_form(&r, CHILD, 0x800).unwrap().handle();
        let result = d.set_glob_edid(&r, h, name, CancelControl::none()).unwrap();
        assert_eq!(
            (result.raw_form_id, result.published_form_id, result.bits),
            (0x02000800, 0x03000800, 0x80000000)
        );
        assert_eq!(
            (
                d.revision().generation(),
                d.revision().edit_sequence(),
                d.undo_depth(),
                d.redo_depth()
            ),
            (2, 1, 1, 0)
        );
        assert!(d.current_selection().unwrap().is_none());
        assert!(matches!(
            d.set_glob_edid(&r, h, OLD, CancelControl::none()),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            d.set_glob_edid(&d.revision(), result.form, OLD, CancelControl::none()),
            Err(Error::GlobEdid(CreateGlobError::DraftNotClean))
        ));
        let page = d
            .all_pending_changes(&d.revision(), &Default::default(), None)
            .unwrap();
        assert!(
            matches!(&page.changes[..],[ck_document::PendingChange::GlobEdid{source}] if source.handle()==result.form)
        );
        assert_name(&d, name);
        let expected = image(name);
        assert_eq!(save(&root, &mut d, &format!("edit{i}")), expected);
        d.undo_steps(&d.revision(), 1).unwrap();
        assert_name(&d, OLD);
        assert_eq!(save(&root, &mut d, &format!("undo{i}")), image(OLD));
        assert!(matches!(
            d.set_glob_edid(&d.revision(), h, "Stale", CancelControl::none()),
            Err(Error::StaleHandle)
        ));
        d.redo_steps(&d.revision(), 1).unwrap();
        let bytes = save(&root, &mut d, &format!("redo{i}"));
        assert_eq!(bytes, expected);
        assert_name(&open(inputs(bytes)), name);
    }
}
#[test]
fn noop_refusals_and_existing_destination() {
    let root = Scratch::new("refuse");
    let mut d = open(inputs(image(OLD)));
    let r = d.revision();
    let h = d.select_form(&r, CHILD, 0x800).unwrap().handle();
    let before = d.status();
    assert_eq!(
        d.set_glob_edid(&r, h, OLD, CancelControl::none())
            .unwrap()
            .form,
        h
    );
    for name in ["", "Bad-Name", "a b", "A\0B", "Ä", &"a".repeat(256)] {
        assert!(matches!(
            d.set_glob_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(CreateGlobError::Edid(
                ck_fields::GlobEdidError::InvalidReplacement
            )))
        ));
    }
    for name in ["again23", "Again23", "nCKc23a", "NckC23Z"] {
        assert!(matches!(
            d.set_glob_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(CreateGlobError::EditorIdCollision))
        ));
    }
    for ns in [Z, A] {
        assert!(matches!(
            d.set_glob_edid(
                &r,
                d.find_form(ns, 0x800).unwrap(),
                "Bad",
                CancelControl::none()
            ),
            Err(Error::GlobEdid(CreateGlobError::Binding))
        ));
    }
    let lease = d.reserve_own_form(&r).unwrap();
    assert!(matches!(
        d.set_glob_edid(&r, h, "Later", CancelControl::none()),
        Err(Error::GlobEdid(CreateGlobError::Reserved))
    ));
    d.cancel_own_form(lease).unwrap();
    for name in [OLD, "Changed"] {
        assert!(matches!(
            d.set_glob_edid(&r, h, name, CancelControl::at_phase(Phase::Publish)),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
    }
    assert_eq!(d.status(), before);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), h);
    assert_eq!(save(&root, &mut d, "prior"), image(OLD));
    d.set_glob_edid(&r, h, "Changed", CancelControl::none())
        .unwrap();
    let status = d.status();
    assert!(d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "prior"))
        .is_err());
    assert_eq!(
        fs::read(root.0.join("prior").join(CHILD)).unwrap(),
        image(OLD)
    );
    assert_eq!(d.status(), status);
    assert_eq!(save(&root, &mut d, "retry"), image("Changed"));
}
#[test]
fn exact_combined_budget() {
    let total = (270 + image(OLD).len() + image("Larger23").len()) as u64;
    for budget in [total - 1, total] {
        let mut d = Document::new(DocumentConfig {
            source_budget: budget,
            ..Default::default()
        });
        d.open(OpenRequest::new(inputs(image(OLD))), CancelControl::none())
            .unwrap();
        let status = d.status();
        let result = d.set_glob_edid(
            &d.revision(),
            d.find_form(CHILD, 0x800).unwrap(),
            "Larger23",
            CancelControl::none(),
        );
        if budget == total {
            result.unwrap();
        } else {
            assert!(matches!(
                result,
                Err(Error::GlobEdid(CreateGlobError::Limit))
            ));
            assert_eq!(d.status(), status);
            assert_name(&d, OLD);
        }
    }
}
fn refuse(b: Vec<u8>) {
    let mut d = Document::new(Default::default());
    if d.open(OpenRequest::new(inputs(b)), CancelControl::none())
        .is_err()
    {
        return;
    }
    let before = d.status();
    if let Some(h) = d.find_form(CHILD, 0x800) {
        assert!(matches!(
            d.set_glob_edid(&d.revision(), h, "X", CancelControl::none()),
            Err(Error::GlobEdid(_))
        ));
    }
    assert_eq!(d.status(), before);
}
#[test]
fn malformed_or_unsupported_sources() {
    for (offset, value) in [
        (8, 1),
        (9, 2),
        (34, 3),
        (38, 4),
        (102, 23),
        (110, 1),
        (126, 25),
        (130, 1),
        (132, 4),
        (142, 130),
        (146, b'X'),
        (150, 9),
        (152, 255),
        (154, 0),
        (159, 1),
        (160, b'Q'),
        (164, 3),
        (200, b'Q'),
    ] {
        let mut b = image(OLD);
        b[offset] = value;
        refuse(b)
    }
    let mut b = image(OLD);
    b[248..255].copy_from_slice(b"clONE23");
    refuse(b);
    for (offset, extra) in [
        (146, &b"XXXX\x04\0\x08\0\0\0"[..]),
        (170, &b"ZZZZ\x01\0!"[..]),
    ] {
        let mut b = image(OLD);
        b[102] += extra.len() as u8;
        b[126] += extra.len() as u8;
        b.splice(offset..offset, extra.iter().copied());
        refuse(b)
    }
    let mut nested = image(OLD);
    nested[102] += 24;
    let mut group = *GROUP;
    group[12] = 1;
    nested.splice(122..122, group);
    refuse(nested);
    let mut b = image(OLD);
    b.pop();
    refuse(b)
}
#[test]
fn memory_cli_actual_entry() {
    let root = Scratch::new("memory");
    let out=run(&root.0,"new-esp Probe.esp Old 80000000\nset-glob-edid 1:0 Probe.esp:800 Old\nexpect_err set-glob-edid 1:0 Probe.esp:800 Bad-Name\nexpect_err set-glob-edid 1:0 Probe.esp:800 Longer cancel=Publish\nset-glob-edid 1:0 Probe.esp:800 Longer\nexpect_err set-glob-edid 1:0 Probe.esp:800 Failed\nundo 2:1\nredo 3:2\nchanges-all 4:3 scope=glob\nvalidate-glob 4:3 Probe.esp:800 Longer 80000000\nsave_as 4:3 . copy",0);
    for s in [
        "kind=GLOB.EDID",
        "changed=false",
        "InvalidReplacement",
        "Cancelled phase=Publish",
        "changed=true",
        "StaleRevision",
        "effective_bits=80000000",
    ] {
        assert!(out.contains(s), "{out}")
    }
    let mut expected = EMPTY.to_vec();
    expected[8] = 0;
    expected[34] = 2;
    expected[38] = 1;
    expected.extend(GROUP);
    expected[46] = 71;
    expected.extend(record(0x800, "Longer", 0x80000000));
    assert_eq!(fs::read(root.0.join("copy/Probe.esp")).unwrap(), expected);
}
fn files(dir: &Path) {
    for (n, b) in [
        (Z, parent(Z)),
        (A, parent(A)),
        (X, EMPTY.to_vec()),
        (CHILD, image(OLD)),
    ] {
        fs::write(dir.join(n), b).unwrap()
    }
}
fn original(dir: &Path) {
    for (n, b) in [
        (Z, parent(Z)),
        (A, parent(A)),
        (X, EMPTY.to_vec()),
        (CHILD, image(OLD)),
    ] {
        assert_eq!(fs::read(dir.join(n)).unwrap(), b)
    }
}
const START: &str = "open active=NckC23.esp Z23.esm Other.esm A23.esm NckC23.esp";
#[cfg(target_os = "linux")]
#[test]
fn linux_strict_source_refusal() {
    let root = Scratch::new("linux");
    files(&root.0);
    let out = run(
        &root.0,
        &format!("{START}\nset-glob-edid 1:0 {CHILD}:800 Longer23\nsave_as 2:1 . out"),
        1,
    );
    assert!(out.contains("line=1 error=SourceLoad") && out.contains("NonLocalOrUnknownStorage"));
    original(&root.0);
    assert!(!root.0.join("out").exists());
}
fn sequence(dir: &Path) {
    files(dir);
    let out=run(dir,&format!("{START}\nexpect_err set-glob-edid 1:0 {CHILD}:800 again23\nexpect_err set-glob-edid 1:0 {CHILD}:800 Longer23 cancel=Publish\nset-glob-edid 1:0 {CHILD}:800 Longer23\nundo 2:1\nredo 3:2\nsave_as 4:3 . out"),0);
    for s in [
        "EditorIdCollision",
        "Cancelled phase=Publish",
        "raw=02000800 published=03000800 effective_bits=80000000",
    ] {
        assert!(out.contains(s))
    }
    let fresh=run(dir,&format!("open active={CHILD} {Z} {X} {A} out/{CHILD}\ninspect-typed {CHILD}:800\ninspect-typed {A}:800\ninspect-typed {CHILD}:801\nplan-own-form 1:0"),0);
    for s in [
        "Longer23",
        "NckC23A",
        "Again23",
        "raw_bits=80000000",
        "raw=02000802 published=03000802",
    ] {
        assert!(fresh.contains(s), "{fresh}")
    }
    original(dir);
    assert_eq!(
        fs::read(dir.join("out").join(CHILD)).unwrap(),
        image("Longer23")
    );
    fs::remove_file(dir.join("commands.txt")).unwrap();
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows file-backed CLI")]
fn windows_fresh_process() {
    let root = Scratch::new("windows");
    sequence(&root.0)
}
#[test]
#[ignore = "requires a new absolute Windows NCK_C23_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C23_NATIVE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    sequence(&path)
}

#[test]
fn full_image_ceiling() {
    let build = |len| {
        let mut b = image(&"Q".repeat(len));
        b[34] = 6;
        b[38] = 4;
        b.extend(record(0x02000802, &"B".repeat(214), 1f32.to_bits()));
        b.extend(record(0x02000803, &"C".repeat(214), 2f32.to_bits()));
        let size = (b.len() - 98) as u32;
        b[102..106].copy_from_slice(&size.to_le_bytes());
        b
    };
    let mut d = open(inputs(build(1)));
    let r = d.revision();
    let h = d.find_form(CHILD, 0x800).unwrap();
    let status = d.status();
    assert!(
        !d.set_glob_edid(&r, h, "Q", CancelControl::none())
            .unwrap()
            .changed
    );
    assert_eq!(build(255).len(), 1024);
    let mut oversized = build(255);
    oversized.push(0);
    refuse(oversized);
    d.set_glob_edid(&r, h, &"Q".repeat(255), CancelControl::none())
        .unwrap();
    assert_eq!(save(&Scratch::new("cap"), &mut d, "exact"), build(255));
    let mut d = open(inputs(build(255)));
    let h = d.find_form(CHILD, 0x801).unwrap();
    let before = d.status();
    assert!(matches!(
        d.set_glob_edid(&d.revision(), h, "Again234", CancelControl::none()),
        Err(Error::GlobEdid(CreateGlobError::Limit))
    ));
    assert_eq!(d.status(), before);
    assert_eq!(status.form_count, before.form_count);
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows source identity")]
fn changed_file_refuses_edit_and_save() {
    for staged in [false, true] {
        let scratch = Scratch::new("identity");
        let root = &scratch.0;
        files(root);
        let mut d = open(
            [Z, X, A, CHILD]
                .iter()
                .map(|&name| PluginInput::from_file(root.join(name), name == CHILD).unwrap())
                .collect(),
        );
        let h = d.find_form(CHILD, 0x800).unwrap();
        if staged {
            d.set_glob_edid(&d.revision(), h, "Longer23", CancelControl::none())
                .unwrap();
        }
        let prior = d.status();
        fs::write(root.join(CHILD), image("Other23")).unwrap();
        if staged {
            assert!(matches!(
                d.save_as(&d.revision(), &SaveAsRequest::new(root.clone(), "out")),
                Err(Error::Save(ck_save::Error::Binding))
            ));
        } else {
            assert!(matches!(
                d.set_glob_edid(&d.revision(), h, "Longer23", CancelControl::none()),
                Err(Error::Save(ck_save::Error::Binding))
            ));
        }
        assert_eq!(d.status(), prior);
        assert_eq!(fs::read(root.join(CHILD)).unwrap(), image("Other23"));
        assert!(!root.join("out").exists());
    }
}

#[test]
fn edit_last_own_after_reopen_and_preserve_redo_on_noop() {
    let root = Scratch::new("last");
    let mut d = open(inputs(image(OLD)));
    let h = d.find_form(CHILD, 0x800).unwrap();
    d.set_glob_edid(&d.revision(), h, "Previous23", CancelControl::none())
        .unwrap();
    let bytes = save(&root, &mut d, "first");
    assert_eq!(bytes, image("Previous23"));
    let mut d = open(inputs(bytes));
    let other = open(inputs(image(OLD)));
    let h = d.find_form(CHILD, 0x801).unwrap();
    assert!(matches!(
        d.set_glob_edid(&other.revision(), h, "Foreign", CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    let edit = d
        .set_glob_edid(&d.revision(), h, "B", CancelControl::none())
        .unwrap();
    assert!(edit.changed);
    assert_eq!(
        (edit.raw_form_id, edit.published_form_id, edit.bits),
        (0x02000801, 0x03000801, 0x41340000)
    );
    let mut expected = image("Previous23");
    expected.truncate(expected.len() - 48);
    expected.extend(record(0x02000801, "B", 0x41340000));
    let group_size = (expected.len() - 98) as u32;
    expected[102..106].copy_from_slice(&group_size.to_le_bytes());
    assert_eq!(save(&root, &mut d, "second"), expected);
    d.undo_steps(&d.revision(), 1).unwrap();
    let prior = d.status();
    let current = d.find_form(CHILD, 0x801).unwrap();
    assert!(
        !d.set_glob_edid(&d.revision(), current, "Again23", CancelControl::none())
            .unwrap()
            .changed
    );
    assert_eq!(prior, d.status());
    d.redo_steps(&d.revision(), 1).unwrap();
    assert_eq!(save(&root, &mut d, "again"), expected);
}
