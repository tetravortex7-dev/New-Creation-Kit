mod support;

use ck_edit::Editor;
use ck_masters::SourceRevision;
use ck_save::{save_copy, Error};
use ck_session::Session;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use support::*;

const B: u64 = 32 << 20;

fn fixture(first_slot: u32) -> Vec<u8> {
    env(
        &[],
        &[
            (
                b"KYWD",
                vec![
                    rec(b"KYWD", 0x810, &sub(b"ZZZZ", &[0x90, 0, 0xff])),
                    rec(b"KYWD", 0x811, &[]),
                ],
            ),
            (b"FLST", vec![list(0x812, &[first_slot, 0x811])]),
        ],
    )
}

fn names(dir: &Path) -> Vec<OsString> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    entries.sort();
    entries
}

#[test]
fn edited_export_retries_same_directory_after_budget_and_reload_refusals() {
    let original = fixture(0x810);
    let limit = original.len();
    let source = src(original.clone());
    let inputs = [input(b"Draft.esp", &source, true)];
    let mut session = Session::new(1, B);
    let base = session.load(&[inputs[0].plugin()]).unwrap();
    let owner = find(&base, 0x812);
    let mut editor = Editor::new(&mut session, 2).unwrap();
    edit(&mut editor, owner, 0, 1).unwrap();
    let t = Temp::new();
    let marker = t.0.join(".ck-save-part");
    fs::write(&marker, b"workspace marker").unwrap();

    assert!(matches!(
        save_copy(&editor, &inputs, &t.0, "retry", limit - 1, B),
        Err(Error::Budget)
    ));
    assert_eq!(names(&t.0), [".ck-save-part"]);
    assert!(matches!(
        save_copy(&editor, &inputs, &t.0, "retry", limit, 1),
        Err(Error::Reload(_))
    ));
    assert_eq!(names(&t.0), [".ck-save-part"]);
    assert_eq!(fs::read(&marker).unwrap(), b"workspace marker");
    assert_eq!(editor.projected_slot(owner, 0).unwrap().raw, 0x811);
    assert_eq!(source.as_slice(), original);

    let saved = save_copy(&editor, &inputs, &t.0, "retry", limit, B).unwrap();
    let dir = t.0.join("retry");
    assert_eq!(names(&t.0), [".ck-save-part", "retry"]);
    assert_eq!(names(&dir), ["Draft.esp"]);
    assert_eq!(saved.output, dir.canonicalize().unwrap().join("Draft.esp"));
    assert_eq!(
        (saved.bytes, saved.changed_slots, saved.edit_sequence),
        (limit, 1, 1)
    );
    let written = fs::read(saved.output).unwrap();
    assert_eq!(written, fixture(0x811));
    let reopened_source = src(written);
    let reopened_input = ck_save::Input {
        revision: SourceRevision(11),
        ..input(b"Draft.esp", &reopened_source, true)
    };
    let mut reopened_session = Session::new(1, B);
    let reopened = reopened_session.load(&[reopened_input.plugin()]).unwrap();
    let reopened_owner = find(&reopened, 0x812);
    let row = reopened
        .forms()
        .iter()
        .position(|form| form.handle == reopened_owner)
        .unwrap();
    let slots = reopened.slots_at(row).unwrap();
    assert_eq!(slots.len(), 2);
    for slot in slots {
        assert_eq!(slot.raw, 0x811);
        let winner = reopened
            .registry()
            .version(slot.target.physical().unwrap())
            .unwrap();
        assert_eq!(winner.raw_form_id(), 0x811);
    }
    assert_eq!(source.as_slice(), original);
    assert_eq!(fs::read(marker).unwrap(), b"workspace marker");
}

#[test]
fn published_copy_and_foreign_staging_name_survive_a_second_export() {
    let original = fixture(0x810);
    let source = src(original.clone());
    let inputs = [input(b"Draft.esp", &source, true)];
    let mut session = Session::new(1, B);
    let base = session.load(&[inputs[0].plugin()]).unwrap();
    let mut editor = Editor::new(&mut session, 2).unwrap();
    let t = Temp::new();
    let first = save_copy(&editor, &inputs, &t.0, "first", original.len(), B).unwrap();
    let dir = t.0.join("first");
    assert_eq!(names(&dir), ["Draft.esp"]);
    let marker = dir.join(".ck-save-part");
    fs::write(&marker, b"already here").unwrap();
    edit(&mut editor, find(&base, 0x812), 0, 1).unwrap();

    assert!(matches!(
        save_copy(&editor, &inputs, &t.0, "first", original.len(), B),
        Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists
    ));
    assert_eq!(names(&dir), [".ck-save-part", "Draft.esp"]);
    assert_eq!(fs::read(&first.output).unwrap(), original);
    assert_eq!(fs::read(&marker).unwrap(), b"already here");
    let second = save_copy(&editor, &inputs, &t.0, "second", original.len(), B).unwrap();
    assert_eq!(names(&t.0.join("second")), ["Draft.esp"]);
    assert_eq!(fs::read(second.output).unwrap(), fixture(0x811));
    assert_eq!(fs::read(first.output).unwrap(), original);
    assert_eq!(fs::read(marker).unwrap(), b"already here");
}
