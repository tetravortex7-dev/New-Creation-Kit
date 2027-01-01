use ck_document::{
    AvifField, CancelControl, Command, Document, DocumentRevision, DocumentStatus, Error,
    FormHandle, KywdField, OpenRequest, OutgoingCursor, OutgoingQuery, OutgoingSource, Phase,
    PluginInput, SaveAsRequest, ScalarEdit, ScalarField, ScalarTarget,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

const Z: &str = "Z26.esm";
const A: &str = "A26.esm";
const X: &str = "X26.esm";
const C: &str = "NckC26.esp";
const FIRST: [&str; 4] = [Z, X, A, C];
const SECOND: [&str; 4] = [X, Z, A, C];
const OWN: u32 = 0x02000800;
const ORIGINAL: u32 = 0x40800000;
const EDITED: u32 = 0x41480000;
const NEXT: u32 = 0x41800000;

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c26-{label}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}
fn record(tag: &[u8; 4], id: u32, body: Vec<u8>) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &[0; 4],
        &id.to_le_bytes(),
        &[0; 4],
        &[131, 0, 0, 0],
        &body,
    ]
    .concat()
}
fn group(tag: &[u8; 4], records: Vec<u8>) -> Vec<u8> {
    [
        b"GRUP".as_slice(),
        &((records.len() + 24) as u32).to_le_bytes(),
        tag,
        &[0; 12],
        &records,
    ]
    .concat()
}
fn scalar(tag: &[u8; 4], id: u32, name: &[u8], key: &[u8; 4], value: u32) -> Vec<u8> {
    record(
        tag,
        id,
        [field(b"EDID", name), field(key, &value.to_le_bytes())].concat(),
    )
}
fn image(name: &str, glob: u32) -> Vec<u8> {
    let active = name == C;
    let mut header = field(
        b"HEDR",
        if active {
            b"\0\0\x80\x3f\x0d\0\0\0\x07\x08\0\0"
        } else {
            b"\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0"
        },
    );
    if !active {
        let mut file = record(b"TES4", 0, header);
        file[8] = 1;
        let (edid, value) = match name {
            Z => (b"NckC26Z\0", 1f32),
            A => (b"NckC26A\0", 2.),
            X => (b"NckC26X\0", 3.),
            _ => panic!(),
        };
        file.extend(group(
            b"GLOB",
            scalar(b"GLOB", 0x800, edid, b"FLTV", value.to_bits()),
        ));
        return file;
    }
    for master in [b"Z26.esm\0", b"A26.esm\0"] {
        header.extend(field(b"MAST", master));
        header.extend(field(b"DATA", &[0; 8]));
    }
    let mut file = record(b"TES4", 0, header);
    let changed = glob != ORIGINAL;
    let mut keywords = scalar(
        b"KYWD",
        OWN + 2,
        b"NckC26Key\0",
        b"CNAM",
        if changed { 0x112233 } else { 0xffffff },
    );
    keywords.extend(record(
        b"KYWD",
        OWN + 6,
        [
            field(b"EDID", b"NckC26Keep\0"),
            field(b"ZZZZ", &[255, 0, 17, 128, 42]),
        ]
        .concat(),
    ));
    file.extend(group(b"KYWD", keywords));
    file.extend(group(
        b"GMST",
        scalar(
            b"GMST",
            OWN + 3,
            b"iNckC26Limit\0",
            b"DATA",
            if changed { 11 } else { 10 },
        ),
    ));
    file.extend(group(
        b"GLOB",
        scalar(b"GLOB", OWN, b"NckC26Value\0", b"FLTV", glob),
    ));
    file.extend(group(
        b"FACT",
        record(
            b"FACT",
            OWN + 5,
            [
                field(b"EDID", b"NckC26Faction\0"),
                field(b"DATA", &[if changed { 2 } else { 0 }, 0, 0, 0]),
                field(b"CRVA", &[0; 20]),
                field(b"VENV", &[0; 12]),
            ]
            .concat(),
        ),
    ));
    file.extend(group(
        b"AVIF",
        record(
            b"AVIF",
            OWN + 4,
            [
                field(b"EDID", b"NckC26Actor\0"),
                field(b"DESC", b"\0"),
                field(b"NAM0", &[0; 4]),
                field(b"AVFL", &[changed as u8, 0, 0, 0]),
            ]
            .concat(),
        ),
    ));
    let ids = [0x800u32, if changed { 0x01000800 } else { 0x800 }, OWN];
    file.extend(group(
        b"FLST",
        record(
            b"FLST",
            OWN + 1,
            ids.map(|id| field(b"LNAM", &id.to_le_bytes())).concat(),
        ),
    ));
    file
}
fn memory(order: [&str; 4], bytes: Vec<u8>) -> Vec<PluginInput> {
    let mut inputs = order[..3]
        .iter()
        .map(|&name| PluginInput::from_memory(name, image(name, ORIGINAL), false))
        .collect::<Vec<_>>();
    inputs.push(PluginInput::from_memory(C, bytes, true));
    inputs
}
fn open(inputs: Vec<PluginInput>) -> Document {
    let mut d = Document::new(Default::default());
    d.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    d
}
fn own(d: &Document, id: u32) -> FormHandle {
    d.find_form(C, id).unwrap()
}
fn set(d: &mut Document, bits: u32) {
    d.execute(Command::SetGlobFltv {
        revision: d.revision(),
        form: own(d, 0x800),
        bits,
    })
    .unwrap();
}
fn draft(d: &mut Document) {
    d.remap_list_slot(
        &d.revision(),
        own(d, 0x801),
        1,
        d.find_form(A, 0x800).unwrap(),
        CancelControl::none(),
    )
    .unwrap();
    let entries = [
        (0x800, ScalarField::GlobFltv, EDITED),
        (0x802, ScalarField::Kywd(KywdField::Cnam), 0x112233),
        (0x803, ScalarField::GmstData, 11),
        (0x804, ScalarField::Avif(AvifField::Avfl), 1),
        (0x805, ScalarField::FactData, 2),
    ]
    .map(|(local_id, field, bits)| ScalarEdit {
        target: ScalarTarget::Key {
            namespace: C.into(),
            local_id,
        },
        field,
        bits,
    })
    .into();
    d.execute(Command::BatchSetScalars {
        revision: d.revision(),
        entries,
    })
    .unwrap();
    set(d, NEXT);
    d.undo_steps(&d.revision(), 1).unwrap();
    d.select_handle(&d.revision(), own(d, 0x801)).unwrap();
}
fn verify(d: &mut Document, glob: u32) {
    let rev = d.revision();
    assert_eq!(d.projected_glob_fltv(&rev, own(d, 0x800)).unwrap(), glob);
    assert_eq!(
        d.projected_kywd_scalar(&rev, own(d, 0x802), KywdField::Cnam)
            .unwrap(),
        0x112233
    );
    assert_eq!(d.projected_gmst_data(&rev, own(d, 0x803)).unwrap(), 11);
    assert_eq!(
        d.projected_avif_scalar(&rev, own(d, 0x804), AvifField::Avfl)
            .unwrap(),
        1
    );
    assert_eq!(d.projected_fact_data(&rev, own(d, 0x805)).unwrap(), 2);
    let list = own(d, 0x801);
    let slots = d.projected_slots(list).unwrap();
    let page = d
        .outgoing_references(
            &rev,
            OutgoingSource::Handle(list),
            &Default::default(),
            None,
        )
        .unwrap();
    assert_eq!((slots.len(), page.references.len()), (3, 3));
    for (i, (name, raw)) in [(Z, 0x800), (A, 0x01000800), (C, OWN)]
        .into_iter()
        .enumerate()
    {
        let t = &page.references[i].target;
        assert_eq!((slots[i].raw, t.raw, t.local_id), (raw, raw, 0x800));
        assert_eq!(t.namespace.as_str(), name.to_ascii_lowercase());
        assert_eq!(t.handle, Some(d.find_form(name, 0x800).unwrap()));
        assert_eq!(t.version, slots[i].target.physical());
    }
}
struct Draft {
    status: DocumentStatus,
    rev: DocumentRevision,
    form: FormHandle,
    query: OutgoingQuery,
    cursor: OutgoingCursor,
}
impl Draft {
    fn capture(d: &mut Document) -> Self {
        let status = d.status();
        assert_eq!(
            (
                status.edit_sequence,
                status.change_count,
                status.undo_depth,
                status.redo_depth
            ),
            (4, 6, 2, 1)
        );
        assert!(status.is_dirty);
        let rev = d.revision();
        let form = own(d, 0x801);
        let query = OutgoingQuery {
            page_size: 1,
            ..Default::default()
        };
        let cursor = d
            .outgoing_references(&rev, OutgoingSource::Handle(form), &query, None)
            .unwrap()
            .next_cursor
            .unwrap();
        Self {
            status,
            rev,
            form,
            query,
            cursor,
        }
    }
    fn unchanged(&self, d: &mut Document) {
        assert_eq!(self.status, d.status());
        d.check_revision(&self.rev).unwrap();
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), self.form);
        let next = d
            .outgoing_references(
                &self.rev,
                OutgoingSource::Handle(self.form),
                &self.query,
                Some(&self.cursor),
            )
            .unwrap();
        assert_eq!(next.references[0].target.raw, 0x01000800);
        verify(d, EDITED);
    }
}

fn saved(r: &ck_document::SaveAsReport, root: &Path, leaf: &str) {
    assert_eq!(r.output, root.canonicalize().unwrap().join(leaf).join(C));
    assert_eq!(
        (
            r.changed_slots,
            r.changed_globs,
            r.changed_kywds,
            r.changed_gmsts,
            r.changed_avifs,
            r.changed_facts
        ),
        (1, 1, 1, 1, 1, 1)
    );
    assert_eq!(r.edit_sequence, 4);
    let expected = image(C, EDITED);
    assert_eq!(r.bytes, expected.len());
    assert_eq!(fs::read(&r.output).unwrap(), expected);
}
fn clean(d: &mut Document, generation: u64, root: &Path) {
    let status = d.status();
    assert_eq!(
        (
            status.generation,
            status.edit_sequence,
            status.is_dirty,
            status.undo_depth,
            status.redo_depth,
            status.change_count
        ),
        (generation, 0, false, 0, 0, 0)
    );
    assert!(d.current_selection().unwrap().is_none());
    verify(d, EDITED);
    set(d, NEXT);
    let r = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.into(), "next"))
        .unwrap();
    assert_eq!(
        (
            r.changed_slots,
            r.changed_globs,
            r.changed_kywds,
            r.changed_gmsts,
            r.changed_avifs,
            r.changed_facts
        ),
        (0, 1, 0, 0, 0, 0)
    );
    assert_eq!(fs::read(r.output).unwrap(), image(C, NEXT));
    verify(d, NEXT);
}
#[test]
fn memory_full_file_reordered_reopen_and_history() {
    let root = Scratch::new("memory");
    let mut d = open(memory(FIRST, image(C, ORIGINAL)));
    draft(&mut d);
    let before = Draft::capture(&mut d);
    let req = SaveAsRequest::new(root.0.clone(), "prior").with_byte_limit(image(C, EDITED).len());
    let r = d.save_as(&before.rev, &req).unwrap();
    saved(&r, &root.0, "prior");
    before.unchanged(&mut d);
    let mut fresh = open(memory(SECOND, fs::read(&r.output).unwrap()));
    clean(&mut fresh, 1, &root.0);
    before.unchanged(&mut d);
    d.redo_steps(&before.rev, 1).unwrap();
    verify(&mut d, NEXT);
    d.undo_steps(&d.revision(), 1).unwrap();
    verify(&mut d, EDITED);
    saved(&r, &root.0, "prior");
}
#[test]
fn prepublication_refusals_and_postpublication_cancel() {
    let root = Scratch::new("reject");
    let mut d = open(memory(FIRST, image(C, ORIGINAL)));
    let stale = d.revision();
    draft(&mut d);
    let before = Draft::capture(&mut d);
    let req = |leaf: &str| SaveAsRequest::new(root.0.clone(), leaf);
    let prior = d.save_as(&before.rev, &req("prior")).unwrap();
    let dir = root.0.join("occupied");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(".ck-save-part"), b"foreign").unwrap();
    fs::write(dir.join(C), b"existing").unwrap();
    let check = |d: &mut Document| {
        before.unchanged(d);
        saved(&prior, &root.0, "prior");
        assert_eq!(fs::read(dir.join(".ck-save-part")).unwrap(), b"foreign");
        assert_eq!(fs::read(dir.join(C)).unwrap(), b"existing");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 2);
    };
    let flag = CancelControl::none();
    flag.cancel();
    for cancel in [flag, CancelControl::at_phase(Phase::Publish)] {
        assert!(matches!(
            d.save_as_cancellable(&before.rev, &req("cancel"), cancel),
            Err(Error::Save(ck_save::Error::Cancelled))
        ));
        check(&mut d);
    }
    assert!(matches!(
        d.save_as(&stale, &req("stale")),
        Err(Error::StaleRevision)
    ));
    check(&mut d);
    assert!(matches!(
        d.save_as(&before.rev, &req("bad/path")),
        Err(Error::Save(ck_save::Error::Output))
    ));
    check(&mut d);
    for leaf in ["occupied", "prior"] {
        assert!(
            matches!(d.save_as(&before.rev,&req(leaf)),Err(Error::Save(ck_save::Error::Io(e))) if e.kind()==std::io::ErrorKind::AlreadyExists)
        );
        check(&mut d);
    }
    assert!(matches!(
        d.save_as(&before.rev, &req("small").with_byte_limit(prior.bytes - 1)),
        Err(Error::Save(ck_save::Error::Budget))
    ));
    check(&mut d);
    let err = d
        .save_as_and_reopen(
            &before.rev,
            &req("published"),
            CancelControl::at_phase(Phase::Publish),
        )
        .unwrap_err();
    let Error::ReopenFailedAfterSave {
        saved: report,
        source,
    } = err
    else {
        panic!("{err:?}")
    };
    #[cfg(windows)]
    assert!(matches!(
        *source,
        Error::Cancelled {
            phase: Phase::Publish,
            ..
        }
    ));
    #[cfg(not(windows))]
    assert!(
        matches!(*source,Error::SourceLoad{plugin,detail} if plugin==C && detail.contains("NonLocalOrUnknownStorage"))
    );
    saved(&report, &root.0, "published");
    saved(&prior, &root.0, "prior");
    before.unchanged(&mut d);
}
#[test]
fn unsupported_list_cannot_enter_draft() {
    let mut bytes = image(C, ORIGINAL);
    let version = bytes.len() - 34;
    assert_eq!(bytes[version], 131);
    bytes[version] = 130;
    let mut d = open(memory(FIRST, bytes));
    let before = d.status();
    assert!(matches!(
        d.remap_list_slot(
            &d.revision(),
            own(&d, 0x801),
            1,
            d.find_form(A, 0x800).unwrap(),
            CancelControl::none()
        ),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert_eq!(before, d.status());
}
fn run(root: &Path, script: &str, code: i32) -> String {
    fs::write(root.join("commands.txt"), script).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(root)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap()
    );
    println!("{text}");
    assert_eq!(out.status.code(), Some(code), "{text}");
    assert_eq!(text.contains("status=complete coverage=partial"), code == 0);
    text
}
#[test]
fn cli_cancel_arity_and_retry() {
    let root = Scratch::new("args");
    let text = run(
        &root.0,
        "new-esp Probe.esp Probe 40800000
set-glob-fltv 1:0 Probe.esp:800 41480000
expect_err save_as 1:1 . rejected cancel=Admission
expect_err save_as 1:1 . rejected cancel=publish
expect_err save_as 1:1 . rejected cancel=
expect_err save_as 1:1 . rejected Publish
expect_err save_as 1:1 . rejected cancel=Publish extra
expect_err save_as 1:1 .
expect_err save_as 1:0 . stale cancel=Publish
expect_err save_as 1:1 . cancelled cancel=Publish
status
save_as 1:1 . retry
expect_err save_as_reopen 1:1 . published cancel=Publish
status",
        0,
    );
    assert_eq!(text.matches("error=InvalidSelection").count(), 6);
    for token in [
        "error=StaleRevision",
        "error=Save reason=Cancelled",
        "cmd=save_as status=ok",
        "error=ReopenFailedAfterSave",
        if cfg!(windows) {
            "error=Cancelled phase=Publish"
        } else {
            "NonLocalOrUnknownStorage"
        },
    ] {
        assert!(text.contains(token), "{text}");
    }
    assert_eq!(
        text.matches(
            "cmd=status open=true generation=1 edit_sequence=1 dirty=true changes=1 undo_depth=1"
        )
        .count(),
        2
    );
    for leaf in ["rejected", "stale", "cancelled"] {
        assert!(!root.0.join(leaf).exists());
    }
    assert_eq!(
        fs::read(root.0.join("retry/Probe.esp")).unwrap(),
        fs::read(root.0.join("published/Probe.esp")).unwrap()
    );
}

#[test]
fn verifier_reload_budget_refuses_before_publication() {
    use ck_io::{MemorySource, SourceGeneration};
    let root = Scratch::new("reload");
    let sources =
        FIRST.map(|n| MemorySource::from_vec(image(n, ORIGINAL), SourceGeneration::new(1)));
    let inputs: Vec<_> = FIRST
        .iter()
        .zip(&sources)
        .map(|(&name, source)| ck_save::Input {
            name: name.as_bytes(),
            revision: ck_masters::SourceRevision(1),
            source,
            active: name == C,
        })
        .collect();
    let mut session = ck_session::Session::new(1, 32 << 20);
    let view = session
        .load(
            &inputs
                .iter()
                .map(ck_save::Input::plugin)
                .collect::<Vec<_>>(),
        )
        .unwrap();
    let list = view
        .forms()
        .iter()
        .find(|row| {
            row.winner
                .active_version()
                .and_then(|v| view.registry().version(v).ok())
                .is_some_and(|v| v.raw_form_id() == OWN + 1)
        })
        .unwrap()
        .handle;
    let mut editor = ck_edit::Editor::new(&mut session, 8).unwrap();
    let rev = editor
        .apply(
            &editor.revision(),
            ck_edit::Operation::ReplaceListSlot {
                form: list,
                index: 1,
                original_value_from: 2,
            },
        )
        .unwrap();
    assert!(matches!(
        ck_save::save_copy(&editor, &inputs, &root.0, "low", 8192, 1),
        Err(ck_save::Error::Reload(_))
    ));
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    assert_eq!(editor.projected_slot(list, 1).unwrap().raw, OWN);
    editor.undo(&rev).unwrap();
    for (n, src) in FIRST.iter().zip(&sources) {
        assert_eq!(src.as_slice(), image(n, ORIGINAL));
    }
}

#[path = "register_c26/file.rs"]
mod file;

#[test]
fn flagged_active_modified_copy_is_refused() {
    let root = Scratch::new("flags");
    let mut bytes = image(C, ORIGINAL);
    bytes[8] = 0x80;
    let mut d = open(memory(FIRST, bytes));
    let list = own(&d, 0x801);
    d.copy_current_list_slot(&d.revision(), list, 2, 1).unwrap();
    d.select_handle(&d.revision(), list).unwrap();
    let before = d.status();
    let req = SaveAsRequest::new(root.0.clone(), "unsupported");
    assert!(matches!(
        d.save_as(&d.revision(), &req),
        Err(Error::Save(ck_save::Error::Unsupported))
    ));
    assert_eq!(d.status(), before);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), list);
    assert_eq!(d.projected_slots(list).unwrap()[1].raw, OWN);
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
}

#[test]
fn c27_dirty_close_and_reload_preserve_failed_save_draft_until_explicit_discard() {
    let root = Scratch::new("c27-close");
    let mut d = open(memory(FIRST, image(C, ORIGINAL)));
    let original = d.revision();
    let req = |leaf: &str| SaveAsRequest::new(root.0.clone(), leaf);
    let committed = d.save_as(&original, &req("prior")).unwrap();
    let prior = image(C, ORIGINAL);
    assert_eq!(fs::read(&committed.output).unwrap(), prior);
    draft(&mut d);
    let state = Draft::capture(&mut d);
    assert!(
        matches!(d.save_as(&state.rev, &req("prior")), Err(Error::Save(ck_save::Error::Io(e))) if e.kind() == std::io::ErrorKind::AlreadyExists)
    );
    state.unchanged(&mut d);
    assert!(matches!(d.close(false), Err(Error::UnsavedChanges)));
    state.unchanged(&mut d);
    let input = || OpenRequest::new(memory(FIRST, image(C, ORIGINAL))).with_discard_unsaved(false);
    assert!(matches!(
        d.reload(&state.rev, input(), CancelControl::none()),
        Err(Error::UnsavedChanges)
    ));
    state.unchanged(&mut d);
    let saved_copy = d.save_as(&state.rev, &req("fresh")).unwrap();
    saved(&saved_copy, &root.0, "fresh");
    state.unchanged(&mut d);
    d.redo_steps(&state.rev, 1).unwrap();
    verify(&mut d, NEXT);
    d.undo_steps(&d.revision(), 1).unwrap();
    verify(&mut d, EDITED);
    let discarded = d
        .reload(
            &d.revision(),
            input().with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap();
    assert!(matches!(
        d.check_revision(&state.rev),
        Err(Error::StaleRevision)
    ));
    assert_eq!(
        (d.undo_depth(), d.redo_depth(), d.is_dirty()),
        (0, 0, false)
    );
    assert!(d.current_selection().unwrap().is_none());
    let h = own(&d, 0x801);
    assert!(matches!(
        d.outgoing_references(
            &discarded.revision,
            OutgoingSource::Handle(h),
            &state.query,
            Some(&state.cursor)
        ),
        Err(Error::StaleCursor)
    ));
    d.close(false).unwrap();
    d.open(input(), CancelControl::none()).unwrap();
    draft(&mut d);
    d.close(true).unwrap();
    assert!(d.reader().current().is_none());
    assert_eq!(fs::read(&committed.output).unwrap(), prior);
    assert_eq!(fs::read(saved_copy.output).unwrap(), image(C, EDITED));
}
