use ck_document::{
    CancelControl, CommandOutput, Document, DocumentConfig, Error, FormHandle,
    IncomingReferenceCoverage, OpenRequest, OutgoingQuery, OutgoingSource, Phase, PluginInput,
    SaveAsRequest,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const Z: &str = "Z25.esm";
const A: &str = "A25.esm";
const X: &str = "X25.esm";
const C: &str = "NckC25.esp";
const FIRST: [&str; 4] = [Z, X, A, C];
const SECOND: [&str; 4] = [X, Z, A, C];
const ZID: u32 = 0x800;
const AID: u32 = 0x01000800;
const OWN: u32 = 0x02000800;
const ORIGINAL: [u32; 3] = [ZID; 3];
const ONE: [u32; 3] = [ZID, AID, ZID];
const BOTH: [u32; 3] = [ZID, AID, OWN];
const LIST: &str = "NckC25.esp:801";

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c25-{label}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}

fn image(name: &str, slots: [u32; 3]) -> Vec<u8> {
    let mut file=b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0".to_vec();
    if name == C {
        file[4] = 74;
        file[8] = 0;
        file[34] = 4;
        file[38] = 2;
        file.extend(b"MAST\x08\0Z25.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x08\0A25.esm\0DATA\x08\0\0\0\0\0\0\0\0\0");
    }
    file.extend(b"GRUP\x48\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x18\0\0\0\0\0\0\0");
    file.extend(if name == C { OWN } else { ZID }.to_le_bytes());
    file.extend(b"\0\0\0\0\x83\0\0\0EDID\x08\0");
    file.extend(match name {
        Z => b"NckC25Z\0FLTV\x04\0\0\0\x80\x3f",
        A => b"NckC25A\0FLTV\x04\0\0\0\0\x40",
        X => b"NckC25X\0FLTV\x04\0\0\0\x40\x40",
        C => b"NckC25C\0FLTV\x04\0\0\0\x80\x40",
        _ => panic!(),
    });
    if name == C {
        file.extend(b"GRUP\x4e\0\0\0FLST\0\0\0\0\0\0\0\0\0\0\0\0FLST\x1e\0\0\0\0\0\0\0\x01\x08\0\x02\0\0\0\0\x83\0\0\0");
        for raw in slots {
            file.extend(b"LNAM\x04\0");
            file.extend(raw.to_le_bytes())
        }
        assert_eq!(file.len(), 248);
    } else {
        assert_eq!(file.len(), 114)
    }
    file
}
fn inputs(order: [&str; 4], slots: [u32; 3]) -> Vec<PluginInput> {
    order
        .map(|name| PluginInput::from_memory(name, image(name, slots), name == C))
        .into()
}
fn open(plugins: Vec<PluginInput>) -> Document {
    let mut d = Document::new(Default::default());
    d.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    d
}
fn list(d: &Document) -> FormHandle {
    d.find_form(C, 0x801).unwrap()
}
fn member(d: &Document, name: &str) -> FormHandle {
    d.resolve_selection_by_key(&d.revision(), name, 0x800)
        .unwrap()
        .handle()
}
fn edit(d: &mut Document, index: usize, name: &str) -> Result<CommandOutput, Error> {
    d.remap_list_slot(
        &d.revision(),
        list(d),
        index,
        member(d, name),
        CancelControl::none(),
    )
}
fn check(d: &mut Document, raw: [u32; 3]) {
    let form = list(d);
    let slots = d.projected_slots(form).unwrap();
    assert_eq!(slots.iter().map(|s| s.raw).collect::<Vec<_>>(), raw);
    let p = d
        .outgoing_references(
            &d.revision(),
            OutgoingSource::Handle(form),
            &Default::default(),
            None,
        )
        .unwrap();
    assert_eq!(p.references.len(), 3);
    assert_eq!(p.total_projected_slots, Some(3));
    for (name, id) in [(Z, ZID), (A, AID), (C, OWN)] {
        let target = member(d, name);
        let incoming = d
            .incoming_references(&d.revision(), target, &Default::default(), None)
            .unwrap();
        assert_eq!(
            incoming.coverage,
            IncomingReferenceCoverage::PartialPhysicalFlst
        );
        assert!(incoming.exhausted);
        let indices = raw
            .iter()
            .enumerate()
            .filter_map(|(i, &x)| (x == id).then_some(i))
            .collect::<Vec<_>>();
        assert_eq!(
            incoming
                .references
                .iter()
                .map(|r| r.slot_index)
                .collect::<Vec<_>>(),
            indices
        );
        for r in incoming.references {
            let i = r.slot_index;
            assert_eq!(r.source_handle, form);
            assert_eq!(r.effective_raw, id);
            assert_eq!(Some(r.target_version), slots[i].target.physical());
            let t = &p.references[i].target;
            assert_eq!(
                (t.handle, t.version, t.raw, t.local_id),
                (Some(target), Some(r.target_version), id, 0x800)
            );
            assert_eq!(t.namespace.as_str(), name.to_ascii_lowercase());
        }
    }
}
fn save(d: &mut Document, root: &Path, leaf: &str, raw: [u32; 3]) {
    let r = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.to_owned(), leaf))
        .unwrap();
    assert_eq!(r.changed_slots, d.changes().len());
    assert_eq!(fs::read(r.output).unwrap(), image(C, raw));
}
#[test]
fn physical_ordinals_full_bytes_reorder_and_history() {
    let root = Scratch::new("bytes");
    for (n, order) in [FIRST, SECOND].into_iter().enumerate() {
        let mut d = open(inputs(order, ORIGINAL));
        let rev = d.revision();
        let src = OutgoingSource::Handle(list(&d));
        let q = OutgoingQuery {
            page_size: 1,
            ..Default::default()
        };
        let cursor = d
            .outgoing_references(&rev, src, &q, None)
            .unwrap()
            .next_cursor
            .unwrap();
        check(&mut d, ORIGINAL);
        edit(&mut d, 1, A).unwrap();
        assert_eq!(d.changes()[0].file_offset, 234);
        assert_eq!((d.status().edit_sequence, d.status().undo_depth), (1, 1));
        assert!(matches!(
            d.outgoing_references(&d.revision(), src, &q, Some(&cursor)),
            Err(Error::StaleCursor)
        ));
        check(&mut d, ONE);
        save(&mut d, &root.0, &format!("one{n}"), ONE);
        d.undo_steps(&d.revision(), 1).unwrap();
        check(&mut d, ORIGINAL);
        let prior = d.status();
        let cursor = d
            .outgoing_references(&d.revision(), src, &q, None)
            .unwrap()
            .next_cursor
            .unwrap();
        assert!(matches!(
            edit(&mut d, 1, Z),
            Ok(CommandOutput::Edited {
                is_dirty: false,
                change_count: 0,
                ..
            })
        ));
        assert!(matches!(
            edit(&mut d, 3, A),
            Err(Error::Edit(ck_edit::Error::NoSlot))
        ));
        assert!(matches!(
            edit(&mut d, 1, X),
            Err(Error::Edit(ck_edit::Error::UnsupportedRemap))
        ));
        assert!(matches!(
            d.remap_list_slot(&rev, list(&d), 1, member(&d, A), CancelControl::none()),
            Err(Error::StaleRevision)
        ));
        let other = open(inputs(order, ORIGINAL));
        assert!(matches!(
            d.remap_list_slot(
                &d.revision(),
                list(&d),
                1,
                member(&other, A),
                CancelControl::none()
            ),
            Err(Error::StaleHandle)
        ));
        assert!(matches!(
            d.remap_list_slot(
                &other.revision(),
                list(&d),
                1,
                member(&d, A),
                CancelControl::none()
            ),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            d.remap_list_slot(
                &d.revision(),
                list(&d),
                1,
                member(&d, A),
                CancelControl::at_phase(Phase::Publish)
            ),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
        assert_eq!(d.status(), prior);
        d.outgoing_references(&d.revision(), src, &q, Some(&cursor))
            .unwrap();
        d.redo_steps(&d.revision(), 1).unwrap();
        check(&mut d, ONE);
        edit(&mut d, 2, C).unwrap();
        check(&mut d, BOTH);
        save(&mut d, &root.0, &format!("both{n}"), BOTH);
        let prior = d.status();
        edit(&mut d, 2, C).unwrap();
        assert!(matches!(d
            .save_as(
                &d.revision(),
                &SaveAsRequest::new(root.0.clone(), format!("both{n}"))
            )
            ,Err(Error::Save(ck_save::Error::Io(e))) if e.kind()==std::io::ErrorKind::AlreadyExists));
        assert_eq!(d.status(), prior);
        let bytes = fs::read(root.0.join(format!("both{n}")).join(C)).unwrap();
        assert_eq!(bytes, image(C, BOTH));
        let mut reload = inputs(if n == 0 { SECOND } else { FIRST }, ORIGINAL);
        reload[3] = PluginInput::from_memory(C, bytes, true);
        let mut reopened = open(reload);
        check(&mut reopened, BOTH);
        edit(&mut reopened, 1, Z).unwrap();
        check(&mut reopened, [ZID, ZID, OWN]);
        save(
            &mut reopened,
            &root.0,
            &format!("duplicate{n}"),
            [ZID, ZID, OWN],
        );
    }
}

#[test]
fn history_and_save_budgets() {
    let root = Scratch::new("budget");
    let mut d = Document::new(DocumentConfig {
        history_limit: 1,
        ..Default::default()
    });
    d.open(
        OpenRequest::new(inputs(FIRST, ORIGINAL)),
        CancelControl::none(),
    )
    .unwrap();
    edit(&mut d, 1, A).unwrap();
    let prior = d.status();
    edit(&mut d, 1, A).unwrap();
    assert!(matches!(
        edit(&mut d, 2, C),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    assert!(matches!(
        d.save_as(
            &d.revision(),
            &SaveAsRequest::new(root.0.clone(), "limited").with_byte_limit(247)
        ),
        Err(Error::Save(ck_save::Error::Budget))
    ));
    assert!(!root.0.join("limited").exists());
    assert_eq!(d.status(), prior);
    check(&mut d, ONE);
}
#[test]
fn rejected_sources() {
    for (at, value) in [
        (20, 130),
        (214, 130),
        (202, 1),
        (218, b'X'),
        (178, b'X'),
        (8, 0x80),
    ] {
        let mut plugins = inputs(FIRST, ORIGINAL);
        let mut bytes = image(C, ORIGINAL);
        bytes[at] = value;
        plugins[3] = PluginInput::from_memory(C, bytes, true);
        let mut d = open(plugins);
        let before = d.status();
        let result = edit(&mut d, 1, A);
        let reason = if at == 20 || at == 8 {
            ck_edit::Error::UnsupportedRemap
        } else {
            ck_edit::Error::IncompleteSchema
        };
        assert!(
            matches!(&result, Err(Error::Edit(e)) if e==&reason),
            "{at} {result:?}"
        );
        assert_eq!(d.status(), before);
    }
}
#[test]
fn deleted_ambiguous_and_unresolved() {
    for ambiguity in [false, true] {
        let mut plugins = inputs(FIRST, ORIGINAL);
        let mut bytes = image(A, ORIGINAL);
        if ambiguity {
            bytes[34] = 4;
            bytes.extend(b"GRUP\x30\0\0\0KYWD\0\0\0\0\0\0\0\0\0\0\0\0KYWD\0\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0");
        } else {
            bytes[74] = 0x20
        }
        plugins[2] = PluginInput::from_memory(A, bytes, false);
        let mut d = open(plugins);
        let before = d.status();
        let h = member(&d, A);
        let v = d.view().unwrap();
        let w = v.forms().iter().find(|f| f.handle == h).unwrap().winner;
        if ambiguity {
            assert!(matches!(w, ck_document::WinnerOutcome::Ambiguous { .. }))
        } else {
            assert!(matches!(w, ck_document::WinnerOutcome::Deleted { .. }))
        }
        assert!(matches!(
            edit(&mut d, 1, A),
            Err(Error::Edit(ck_edit::Error::UnsupportedRemap))
        ));
        assert_eq!(d.status(), before);
    }
    let mut d = open(inputs(FIRST, ORIGINAL));
    assert!(matches!(
        d.resolve_selection_by_key(&d.revision(), A, 0x801),
        Err(Error::FormNotFound)
    ));
    let before = d.status();
    for bad in [0x01000809, 0x03000800] {
        let err = d
            .reload(
                &d.revision(),
                OpenRequest::new(inputs(FIRST, [ZID, bad, ZID])),
                CancelControl::none(),
            )
            .unwrap_err();
        assert!(
            matches!(
                err,
                Error::OpenFailed {
                    phase: Phase::Validate,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(d.status(), before);
        check(&mut d, ORIGINAL);
    }
}

fn files(root: &Path) {
    for name in FIRST {
        fs::write(root.join(name), image(name, ORIGINAL)).unwrap()
    }
}
fn originals(root: &Path) {
    for name in FIRST {
        assert_eq!(fs::read(root.join(name)).unwrap(), image(name, ORIGINAL))
    }
}
fn run(root: &Path, script: &str, code: i32) -> String {
    fs::write(root.join("commands.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(root)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    );
    println!("{text}");
    assert_eq!(output.status.code(), Some(code), "{text}");
    assert_eq!(text.contains("status=complete coverage=partial"), code == 0);
    text
}
const START: &str = "open active=NckC25.esp Z25.esm X25.esm A25.esm NckC25.esp";
#[test]
fn cli_refuses_raw_missing_stale_and_wrong_type() {
    let root = Scratch::new("cli");
    let text=run(&root.0,"new-esp Probe.esp Old 80000000\nexpect_err remap 1:0 Probe.esp:800 0 01000800\nexpect_err remap 1:0 Probe.esp:800 0 Probe.esp:801\nexpect_err remap 1:1 Probe.esp:800 0 Probe.esp:800\nexpect_err remap 1:0 Probe.esp:800 0 Probe.esp:800\nstatus",0);
    for token in [
        "error=InvalidSelection",
        "error=FormNotFound",
        "error=StaleRevision",
        "error=Edit reason=IncompleteSchema",
        "dirty=false changes=0 undo_depth=0",
    ] {
        assert!(text.contains(token), "{text}")
    }
}
#[test]
#[cfg(not(windows))]
fn linux_strict_source_refusal() {
    let root = Scratch::new("strict");
    files(&root.0);
    let text = run(
        &root.0,
        &format!("{START}\nremap 1:0 {LIST} 1 {A}:800\nsave_as 1:1 . out"),
        1,
    );
    assert!(text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage"));
    originals(&root.0);
    assert!(!root.0.join("out").exists());
}
fn sequence(root: &Path) {
    files(root);
    let text=run(root,&format!("{START}\nexpect_err remap 1:0 {LIST} 1 {X}:800\nremap 1:0 {LIST} 1 {A}:800\noutgoing {LIST}\nincoming {A}:800\nundo 1:1\nremap 1:2 {LIST} 1 {Z}:800\nredo 1:2\nremap 1:3 {LIST} 2 {C}:800\nslots {LIST}\nsave_as 1:4 . out\nexpect_err save_as 1:4 . out"),0);
    for token in [
        "UnsupportedRemap",
        "cmd=remap status=ok generation=1 edit_sequence=1",
        "raw=01000800 modified=true",
        "target=a25.esm:000800",
        "slot=1 raw=01000800 original_raw=00000800 modified=true",
        "raw=[00000800,01000800,02000800]",
    ] {
        assert!(text.contains(token), "{text}")
    }
    assert_eq!(fs::read(root.join("out").join(C)).unwrap(), image(C, BOTH));
    let fresh = run(
        root,
        &format!(
            "open active={C} {X} {Z} {A} out/{C}\nslots {LIST}\noutgoing {LIST}\nincoming {C}:800"
        ),
        0,
    );
    for token in [
        "raw=[00000800,01000800,02000800]",
        "target=z25.esm:000800",
        "target=a25.esm:000800",
        "target=nckc25.esp:000800",
        "slot=2 raw=02000800 original_raw=02000800 modified=false",
    ] {
        assert!(fresh.contains(token), "{fresh}")
    }
    originals(root);
    fs::remove_file(root.join("commands.txt")).unwrap();
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows CLI")]
fn windows_fresh_process() {
    sequence(&Scratch::new("windows").0)
}
#[test]
#[ignore = "new absolute Windows NCK_C25_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C25_NATIVE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    sequence(&path);
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows identity")]
fn same_bytes_replaced_source() {
    for name in [A, C] {
        let root = Scratch::new("identity");
        files(&root.0);
        let mut d = open(
            FIRST
                .map(|n| PluginInput::from_file(root.0.join(n), n == C).unwrap())
                .into(),
        );
        edit(&mut d, 1, A).unwrap();
        let before = d.status();
        let path = root.0.join(name);
        let stamp = fs::metadata(&path).unwrap().modified().unwrap();
        fs::rename(&path, root.0.join("prior")).unwrap();
        fs::write(&path, image(name, ORIGINAL)).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
        assert!(matches!(
            edit(&mut d, 2, C),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert!(matches!(
            d.save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "out")),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert_eq!(d.status(), before);
        originals(&root.0);
        assert!(!root.0.join("out").exists());
    }
}

#[test]
fn light_owner_and_stale_generation_are_atomic() {
    let mut d = open(inputs(FIRST, ORIGINAL));
    let old = member(&d, A);
    let mut plugins = inputs(SECOND, ORIGINAL);
    let mut bytes = image(A, ORIGINAL);
    bytes[9] = 2;
    plugins[2] = PluginInput::from_memory(A, bytes, false);
    d.reload(
        &d.revision(),
        OpenRequest::new(plugins),
        CancelControl::none(),
    )
    .unwrap();
    let prior = d.status();
    assert!(matches!(
        d.remap_list_slot(&d.revision(), list(&d), 1, old, CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        edit(&mut d, 1, A),
        Err(Error::Edit(ck_edit::Error::UnsupportedRemap))
    ));
    assert_eq!(prior, d.status());
    check(&mut d, ORIGINAL);
}

#[test]
fn copied_projection_replays_and_coalesces() {
    let root = Scratch::new("copy");
    let mut d = open(inputs(SECOND, ORIGINAL));
    edit(&mut d, 1, A).unwrap();
    d.copy_current_list_slot(&d.revision(), list(&d), 1, 2)
        .unwrap();
    edit(&mut d, 1, Z).unwrap();
    check(&mut d, [ZID, ZID, AID]);
    assert_eq!(d.status().change_count, 1);
    save(&mut d, &root.0, "copy", [ZID, ZID, AID]);
    d.undo_steps(&d.revision(), 2).unwrap();
    check(&mut d, ONE);
    assert_eq!(d.status().redo_depth, 2);
    edit(&mut d, 1, C).unwrap();
    assert_eq!(d.status().redo_depth, 0);
    check(&mut d, [ZID, OWN, ZID]);
    d.undo_steps(&d.revision(), 1).unwrap();
    check(&mut d, ONE);
}

#[test]
fn different_local_number_and_undeclared_peer() {
    let root = Scratch::new("local");
    let mut plugins = inputs(FIRST, ORIGINAL);
    for (index, name) in [(1, X), (2, A)] {
        let mut bytes = image(name, ORIGINAL);
        bytes[38..42].copy_from_slice(&0x012346u32.to_le_bytes());
        bytes[78..82].copy_from_slice(&0x012345u32.to_le_bytes());
        plugins[index] = PluginInput::from_memory(name, bytes, false);
    }
    let mut d = open(plugins);
    let other = d.find_form(X, 0x012345).unwrap();
    let declared = d.find_form(A, 0x012345).unwrap();
    let form = list(&d);
    let rev = d.revision();
    let prior = d.status();
    assert!(matches!(
        d.remap_list_slot(&rev, form, 0, other, CancelControl::none()),
        Err(Error::Edit(ck_edit::Error::UnsupportedRemap))
    ));
    assert_eq!(d.status(), prior);
    d.remap_list_slot(&rev, form, 0, declared, CancelControl::none())
        .unwrap();
    let page = d
        .outgoing_references(
            &d.revision(),
            OutgoingSource::Handle(form),
            &Default::default(),
            None,
        )
        .unwrap();
    let target = &page.references[0].target;
    assert_eq!(
        (target.handle, target.local_id, target.raw),
        (Some(declared), 0x012345, 0x01012345)
    );
    save(&mut d, &root.0, "different", [0x01012345, ZID, ZID]);
}
