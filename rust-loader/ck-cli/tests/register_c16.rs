use ck_document::{
    CancelControl, Command, Document, DocumentConfig, Error, LoadProfile, OpenRequest,
    OwnFormError, PluginInput, PluginSource,
};
use std::{fs, path::PathBuf, process::Command as Process};

fn sub(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(bytes.len() as u16).to_le_bytes(), bytes].concat()
}
fn rec(tag: &[u8; 4], flags: u32, id: u32, bytes: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(bytes.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        bytes,
    ]
    .concat()
}
fn fixture(flags: u32, cursor: u32, masters: &[&str], locals: &[(u32, bool)]) -> Vec<u8> {
    let mut header = sub(
        b"HEDR",
        &[
            1f32.to_le_bytes(),
            (locals.len() as u32 + u32::from(!locals.is_empty())).to_le_bytes(),
            cursor.to_le_bytes(),
        ]
        .concat(),
    );
    for m in masters {
        header.extend(sub(b"MAST", &[m.as_bytes(), &[0]].concat()));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let mut out = rec(b"TES4", flags, 0, &header);
    if !locals.is_empty() {
        let mut group = Vec::new();
        for &(local, deleted) in locals {
            let body = if deleted {
                vec![]
            } else {
                [
                    sub(b"EDID", format!("Global{local:X}\0").as_bytes()),
                    sub(b"FLTV", &1f32.to_le_bytes()),
                ]
                .concat()
            };
            group.extend(rec(
                b"GLOB",
                if deleted { 0x20 } else { 0 },
                ((masters.len() as u32) << 24) | local,
                &body,
            ));
        }
        out.extend(
            [
                b"GRUP".as_slice(),
                &(24 + group.len() as u32).to_le_bytes(),
                b"GLOB",
                &[0; 12],
                &group,
            ]
            .concat(),
        );
    }
    out
}
fn inputs() -> Vec<PluginInput> {
    let mut v = vec![];
    for n in ["Z.esm", "Extra.esm", "A.esm"] {
        v.push(PluginInput::from_memory(
            n,
            fixture(1, 0x800, &[], &[(0x800, false), (0x802, false)]),
            false,
        ));
    }
    v.push(PluginInput::from_memory(
        "Draft.esp",
        fixture(
            0,
            0x800,
            &["A.esm", "Z.esm"],
            &[(0x800, false), (0x801, true)],
        ),
        true,
    ));
    v
}
fn open(inputs: Vec<PluginInput>) -> Document {
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    doc
}
#[test]
fn declared_masters_owner_raw_global_and_lease() {
    let mut d = open(inputs());
    let r = d.revision();
    let before = d.status();
    let t = d.reserve_own_form(&r).unwrap();
    assert_eq!(t.plan().key.namespace().raw_name(), "Draft.esp");
    assert_eq!(t.plan().key.local().raw(), 0x802);
    assert_eq!(t.plan().cursor, 0x800);
    assert_eq!(t.plan().raw_form_id, 0x02000802);
    assert_eq!(t.plan().published_form_id, 0x03000802);
    assert!(matches!(
        d.reserve_own_form(&r),
        Err(Error::OwnForm(OwnFormError::Reserved))
    ));
    assert_eq!(d.status(), before);
    let other = open(inputs());
    assert!(matches!(
        other.validate_own_form(&t),
        Err(Error::StaleRevision)
    ));
    let (err, t) = other.cancel_own_form(t).unwrap_err();
    assert!(matches!(err, Error::StaleRevision));
    assert!(matches!(
        d.reserve_own_form(&r),
        Err(Error::OwnForm(OwnFormError::Reserved))
    ));
    assert!(d.validate_own_form(&t).is_ok());
    d.cancel_own_form(t).unwrap();
    let t = d.reserve_own_form(&r).unwrap();
    drop(t);
    assert_eq!(
        d.reserve_own_form(&r).unwrap().plan().key.local().raw(),
        0x802
    );
    assert_eq!(d.status(), before);
}
#[test]
fn revision_history_and_retry() {
    let mut d = open(inputs());
    let r = d.revision();
    let t = d.reserve_own_form(&r).unwrap();
    let form = d.find_form("Draft.esp", 0x800).unwrap();
    d.execute(Command::SetGlobFltv {
        revision: r.clone(),
        form,
        bits: 2f32.to_bits(),
    })
    .unwrap();
    assert!(matches!(d.validate_own_form(&t), Err(Error::StaleRevision)));
    let t2 = d.reserve_own_form(&d.revision()).unwrap();
    assert_eq!(t2.plan().key.local().raw(), 0x802);
    drop(t);
    assert!(d.validate_own_form(&t2).is_ok());
    d.undo_steps(&d.revision(), 1).unwrap();
    let (err, stale) = d.cancel_own_form(t2).unwrap_err();
    assert!(matches!(err, Error::StaleRevision));
    assert!(matches!(
        d.validate_own_form(&stale),
        Err(Error::StaleRevision)
    ));
    drop(stale);
    let before = d.status();
    let t = d.reserve_own_form(&d.revision()).unwrap();
    drop(t);
    assert_eq!(d.status(), before);
    d.redo_steps(&d.revision(), 1).unwrap();
    let t = d.reserve_own_form(&d.revision()).unwrap();
    d.reload(
        &d.revision(),
        OpenRequest::new(inputs()).with_discard_unsaved(true),
        CancelControl::none(),
    )
    .unwrap();
    assert!(matches!(d.validate_own_form(&t), Err(Error::StaleRevision)));
}
#[test]
fn cursor_boundaries_and_unavailable_roles() {
    for cursor in [0, 0x1000000] {
        let mut d = open(vec![PluginInput::from_memory(
            "X.esp",
            fixture(0, cursor, &[], &[]),
            true,
        )]);
        assert!(matches!(
            d.reserve_own_form(&d.revision()),
            Err(Error::OwnForm(OwnFormError::Proposal(_)))
        ));
    }
    let mut d = open(vec![PluginInput::from_memory(
        "X.esp",
        fixture(0, 0xffffff, &[], &[]),
        true,
    )]);
    assert_eq!(
        d.reserve_own_form(&d.revision())
            .unwrap()
            .plan()
            .key
            .local()
            .raw(),
        0xffffff
    );
    let mut d = open(vec![PluginInput::from_memory(
        "X.esp",
        fixture(0, 0xffffff, &[], &[(0xffffff, true)]),
        true,
    )]);
    assert!(matches!(
        d.reserve_own_form(&d.revision()),
        Err(Error::OwnForm(OwnFormError::Proposal(_)))
    ));
    for (flags, active) in [(0, false), (0x200, true)] {
        let mut d = open(vec![PluginInput::from_memory(
            "X.esp",
            fixture(flags, 0x800, &[], &[]),
            active,
        )]);
        assert!(matches!(
            d.reserve_own_form(&d.revision()),
            Err(Error::OwnForm(OwnFormError::UnsupportedPlugin))
        ));
    }
}
#[test]
fn c04_exact_cursor_collision_and_masterless_creation() {
    let mut d = open(vec![PluginInput::from_memory(
        "X.esp",
        fixture(0, 0x800, &[], &[(0x800, false)]),
        true,
    )]);
    let t = d.reserve_own_form(&d.revision()).unwrap();
    assert_eq!(t.plan().key.local().raw(), 0x801);
    assert!(matches!(
        d.create_glob(&d.revision(), "Next", 2.),
        Err(Error::Creation(ck_edit::CreateGlobError::Reserved))
    ));
    drop(t);
    assert!(matches!(
        d.create_glob(&d.revision(), "Next", 2.),
        Err(Error::Creation(ck_edit::CreateGlobError::FormIdCollision))
    ));
    let mut d = open(vec![PluginInput::from_memory(
        "X.esp",
        fixture(0, 0x800, &[], &[]),
        true,
    )]);
    let t = d.reserve_own_form(&d.revision()).unwrap();
    assert_eq!(t.plan().key.local().raw(), 0x800);
    drop(t);
    d.create_glob(&d.revision(), "Next", 2.).unwrap();
    assert!(d.is_dirty());
    assert_eq!(
        d.reserve_own_form(&d.revision())
            .unwrap()
            .plan()
            .key
            .local()
            .raw(),
        0x801
    );
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(
        d.reserve_own_form(&d.revision())
            .unwrap()
            .plan()
            .key
            .local()
            .raw(),
        0x800
    );
    d.redo_steps(&d.revision(), 1).unwrap();
    assert_eq!(
        d.reserve_own_form(&d.revision())
            .unwrap()
            .plan()
            .key
            .local()
            .raw(),
        0x801
    );
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn scratch(label: &str) -> Scratch {
    let d = std::env::temp_dir().join(format!("nck-c16-{label}-{}", std::process::id()));
    fs::create_dir(&d).unwrap();
    Scratch(d)
}
#[test]
#[cfg_attr(
    not(windows),
    ignore = "strict file-backed requires verified Windows storage"
)]
fn windows_cli_real_files_no_change() {
    let scratch = scratch("win");
    let files = inputs();
    for f in &files {
        let PluginSource::Memory(ref b) = f.source else {
            unreachable!()
        };
        fs::write(scratch.0.join(&f.name), b).unwrap();
    }
    let script="open Z.esm Extra.esm A.esm Draft.esp active=Draft.esp\nplan-own-form 1:0\nplan-own-form 1:0\nstatus\nexpect_err plan-own-form 2:0\nstatus";
    fs::write(scratch.0.join("steps.txt"), script).unwrap();
    let result = Process::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(&scratch.0)
        .args(["--profile", "strict", "--document-script", "steps.txt"])
        .output()
        .unwrap();
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(
        result.status.success(),
        "{out}\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        out.matches(
            "owner=\"Draft.esp\" cursor=000800 local=000802 raw=02000802 published=03000802"
        )
        .count(),
        2,
        "{out}"
    );
    assert_eq!(
        out.matches("cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0")
            .count(),
        2,
        "{out}"
    );
    assert!(out.contains("expect_err=ok error=StaleRevision"), "{out}");
    for f in files {
        let PluginSource::Memory(b) = f.source else {
            unreachable!()
        };
        let after = fs::read(scratch.0.join(&f.name)).unwrap();
        assert_eq!(after.len(), b.len());
        assert_eq!(ck_io::sha256(&after).unwrap(), ck_io::sha256(&b).unwrap());
        assert_eq!(after, b);
    }
}

#[test]
fn editor_source_and_owner_lease_are_exact() {
    use ck_edit::{Editor, OwnFormError};
    use ck_io::{MemorySource, SourceGeneration};
    use ck_masters::SourceRevision;
    use ck_session::{Plugin, Session};
    let bytes = fixture(0, 0x800, &[], &[]);
    let src = MemorySource::from_vec(bytes.clone(), SourceGeneration::new(1));
    let foreign = MemorySource::from_vec(bytes.clone(), SourceGeneration::new(1));
    let make = |source| Plugin {
        name: b"Draft.esp",
        revision: Some(SourceRevision(1)),
        active: true,
        source,
    };
    let mut session = Session::new(2, 1 << 26);
    session.load(&[make(&src)]).unwrap();
    let mut editor = Editor::new(&mut session, 64).unwrap();
    let rev = editor.revision();
    assert!(matches!(
        editor.reserve_own_form(&rev, &[make(&foreign)]),
        Err(OwnFormError::SourceMismatch)
    ));
    let t = editor.reserve_own_form(&rev, &[make(&src)]).unwrap();
    assert!(matches!(
        editor.reserve_glob(&rev, &src, SourceRevision(1), "X", 2.),
        Err(ck_edit::CreateGlobError::Reserved)
    ));
    assert_eq!(t.plan().raw_form_id, 0x800);
    editor.cancel_own_form(t).unwrap();
    let t = editor.reserve_own_form(&rev, &[make(&src)]).unwrap();
    drop(t);
    let t = editor
        .reserve_glob(&rev, &src, SourceRevision(1), "X", 2.)
        .unwrap();
    assert!(matches!(
        editor.reserve_own_form(&rev, &[make(&src)]),
        Err(OwnFormError::Reserved)
    ));
    drop(t);
    assert_eq!(src.as_slice(), bytes);
}

#[test]
fn incomplete_occupancy_zero_raw_is_refused() {
    let mut d = open(inputs());
    let rev = d.revision();
    let t = d.reserve_own_form(&rev).unwrap();
    let err = d
        .reload(
            &rev,
            OpenRequest::new(vec![PluginInput::from_memory(
                "X.esp",
                fixture(0, 0x800, &[], &[(0, false)]),
                true,
            )]),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(
        matches!(err, Error::OpenFailed{phase:ck_document::Phase::Links,ref detail,ref diagnostics} if detail.contains("partial registry cannot certify targets") && diagnostics.unkeyed_records==Some(1))
    );
    assert!(d.validate_own_form(&t).is_ok());
    assert!(d.check_revision(&rev).is_ok());
}

#[test]
fn actual_cli_memory_planning_does_not_consume() {
    let scratch = scratch("memory");
    fs::write(scratch.0.join("steps.txt"),"expect_err plan-own-form 0:0\nnew-esp Seed.esp\nplan-own-form 1:0\nplan-own-form 1:0\nexpect_err plan-own-form 2:0\nstatus").unwrap();
    let result = Process::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(&scratch.0)
        .args(["--document-script", "steps.txt"])
        .output()
        .unwrap();
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(
        result.status.success(),
        "{out}\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        out.matches(
            "owner=\"Seed.esp\" cursor=000800 local=000800 raw=00000800 published=00000800"
        )
        .count(),
        2,
        "{out}"
    );
    assert!(
        out.contains("error=NoDocument")
            && out.contains("error=StaleRevision")
            && out.contains("edit_sequence=0 dirty=false"),
        "{out}"
    );
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "strict file-backed requires verified Windows storage"
)]
fn windows_source_substitution_invalidates_ticket() {
    let scratch = scratch("replace");
    let path = scratch.0.join("Draft.esp");
    let data = fixture(0, 0x800, &[], &[]);
    fs::write(&path, &data).unwrap();
    let mut d = open(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let rev = d.revision();
    let t = d.reserve_own_form(&rev).unwrap();
    let prior = d.status();
    let backup = scratch.0.join("Original.esp");
    fs::rename(&path, &backup).unwrap();
    fs::write(&path, &data).unwrap();
    assert!(matches!(
        d.validate_own_form(&t),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    let (err, t) = d.cancel_own_form(t).unwrap_err();
    assert!(matches!(err, Error::Save(ck_save::Error::Binding)));
    assert!(matches!(
        d.reserve_own_form(&rev),
        Err(Error::OwnForm(OwnFormError::Reserved))
    ));
    assert!(matches!(
        d.validate_own_form(&t),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert_eq!(d.status(), prior);
    drop(t);
    assert!(matches!(
        d.reserve_own_form(&rev),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert_eq!(fs::read(&backup).unwrap(), data);
    assert_eq!(fs::read(&path).unwrap(), data);
}

#[cfg(target_os = "linux")]
#[test]
fn strict_file_refusal_preserves_memory_ticket() {
    let scratch = scratch("linux");
    let data = fixture(0, 0x800, &[], &[]);
    let path = scratch.0.join("Draft.esp");
    fs::write(&path, &data).unwrap();
    let mut d = open(inputs());
    let rev = d.revision();
    let t = d.reserve_own_form(&rev).unwrap();
    let err = d
        .reload(
            &rev,
            OpenRequest::new(vec![PluginInput::from_file(path.clone(), true).unwrap()]),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(
        matches!(err, Error::SourceLoad{ref detail,..} if detail.contains("ImmutabilityUnproven") && detail.contains("NonLocalOrUnknownStorage"))
    );
    assert!(d.validate_own_form(&t).is_ok());
    assert_eq!(fs::read(path).unwrap(), data);
}

#[test]
fn order_binding_light_slot_and_full_profile() {
    let mut doc = open(vec![
        PluginInput::from_memory(
            "Draft.esp",
            fixture(
                0,
                0x800,
                &["A.esm", "Z.esm"],
                &[(0x800, false), (0x801, true)],
            ),
            true,
        ),
        PluginInput::from_memory("A.esm", fixture(1, 0x800, &[], &[(0x800, false)]), false),
        PluginInput::from_memory("Z.esm", fixture(1, 0x800, &[], &[(0x800, false)]), false),
    ]);
    let ticket = doc.reserve_own_form(&doc.revision()).unwrap();
    assert_eq!(
        (
            ticket.plan().key.local().raw(),
            ticket.plan().raw_form_id,
            ticket.plan().published_form_id
        ),
        (0x802, 0x02000802, 0x02000802)
    );
    doc.cancel_own_form(ticket).unwrap();

    let mut full_doc = Document::new(DocumentConfig::from_profile(LoadProfile::FullStandalone));
    full_doc
        .open(OpenRequest::new(inputs()), CancelControl::none())
        .unwrap();
    let full_ticket = full_doc.reserve_own_form(&full_doc.revision()).unwrap();
    assert_eq!(
        (
            full_ticket.plan().raw_form_id,
            full_ticket.plan().published_form_id
        ),
        (0x02000802, 0x03000802)
    );
    full_doc.cancel_own_form(full_ticket).unwrap();

    let mut light_doc = open(vec![
        PluginInput::from_memory("Base.esm", fixture(1, 0x800, &[], &[(0x800, false)]), false),
        PluginInput::from_memory(
            "Light.esl",
            fixture(0x200, 0x800, &[], &[(0x800, false)]),
            false,
        ),
        PluginInput::from_memory(
            "Draft.esp",
            fixture(0, 0x800, &["Base.esm", "Light.esl"], &[]),
            true,
        ),
    ]);
    let light_ticket = light_doc.reserve_own_form(&light_doc.revision()).unwrap();
    assert_eq!(
        (
            light_ticket.plan().key.local().raw(),
            light_ticket.plan().raw_form_id,
            light_ticket.plan().published_form_id
        ),
        (0x800, 0x02000800, 0x01000800)
    );
    light_doc.cancel_own_form(light_ticket).unwrap();
}
