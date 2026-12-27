mod support;
use ck_edit::{Editor, Error, Operation};
use ck_session::{Session, View};
use ck_store::FormHandle;
use ck_usage::{Event, Identity};
use support::*;

fn bytes(extra: &[u8]) -> Vec<u8> {
    let mut body = [0x810u32, 0x811, 0x810]
        .into_iter()
        .flat_map(|v| sub(b"LNAM", &v.to_le_bytes()))
        .collect::<Vec<_>>();
    body.extend(extra);
    envelope(&[
        (
            b"KYWD",
            vec![record(b"KYWD", 0x810, &[]), record(b"KYWD", 0x811, &[])],
        ),
        (b"FLST", vec![record(b"FLST", 0x812, &body)]),
    ])
}
fn snapshot(extra: &[u8], active: bool) -> (Session, View) {
    let src = source(bytes(extra));
    let mut session = Session::new(2, 8 << 20);
    let v = session.load(&[plugin(&src, active)]).unwrap();
    (session, v)
}
fn replace(form: FormHandle, index: usize, from: usize) -> Operation {
    Operation::ReplaceListSlot {
        form,
        index,
        original_value_from: from,
    }
}
#[test]
fn physical_delta_reloads_and_undo_preserves_source() {
    let original = bytes(&[]);
    let (mut session, view) = snapshot(&[], true);
    let f = find(&view, 0x812);
    let x = find(&view, 0x810);
    let y = find(&view, 0x811);
    let base_row = view.forms().iter().position(|row| row.handle == f).unwrap();
    let mut editor = Editor::new(&mut session, 8).unwrap();
    let start = editor.revision();
    let after = editor.apply(&start, replace(f, 0, 1)).unwrap();
    assert_eq!(editor.projected_incoming(x).unwrap(), vec![(f, 2)]);
    assert_eq!(editor.projected_incoming(y).unwrap(), vec![(f, 0), (f, 1)]);
    assert_eq!(editor.projected_slot(f, 0).unwrap().raw, 0x811);
    assert_eq!(view.slots_at(base_row).unwrap()[0].raw, 0x810);
    let d = editor.changes().next().unwrap();
    assert_eq!(
        (d.form, d.index, d.before.raw, d.after.raw),
        (f, 0, 0x810, 0x811)
    );
    assert_eq!(
        d.version,
        editor.base().registry().form(f).unwrap().versions[0]
    );
    let offset = d.file_offset as usize;
    assert_eq!(&original[offset..offset + 4], &d.before.raw.to_le_bytes());
    let mut copy = original.clone();
    copy[offset..offset + 4].copy_from_slice(&d.after.raw.to_le_bytes());
    let src = source(copy);
    let mut new_session = Session::new(2, 8 << 20);
    let next = new_session.load(&[plugin(&src, true)]).unwrap();
    let check = Editor::new(&mut new_session, 1).unwrap();
    let new_f = find(&next, 0x812);
    assert_eq!(
        check.projected_incoming(find(&next, 0x811)).unwrap(),
        vec![(new_f, 0), (new_f, 1)]
    );
    assert_eq!(check.projected_slot(f, 0), Err(Error::UnknownForm));
    let undone = editor.undo(&after).unwrap();
    assert_eq!(undone.sequence(), 2);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.projected_incoming(x).unwrap(), vec![(f, 0), (f, 2)]);
    assert_eq!(original, bytes(&[]));
}
#[test]
fn unrelated_revisions_stale_even_when_sequence_matches() {
    let (mut session, v) = snapshot(&[], true);
    let f = find(&v, 0x812);
    let b = Editor::new(&mut session, 4).unwrap().revision();
    let mut a = Editor::new(&mut session, 4).unwrap();
    let start = a.revision();
    assert_eq!(
        a.apply(&b, replace(f, 0, 1)).unwrap_err(),
        Error::StaleRevision
    );
    let change = a.apply(&start, replace(f, 0, 1)).unwrap();
    assert_eq!(
        a.apply(&start, replace(f, 0, 2)).unwrap_err(),
        Error::StaleRevision
    );
    assert_eq!(a.undo(&start).unwrap_err(), Error::StaleRevision);
    a.undo(&change).unwrap();
    assert_eq!(
        a.apply(&start, replace(f, 0, 1)).unwrap_err(),
        Error::StaleRevision
    );
}
#[test]
fn undo_restores_intermediate_delta_and_noops_consume_nothing() {
    let (mut session, v) = snapshot(&[], true);
    let f = find(&v, 0x812);
    let mut e = Editor::new(&mut session, 2).unwrap();
    let r = e.apply(&e.revision(), replace(f, 0, 2)).unwrap();
    assert_eq!(r.sequence(), 0);
    assert_eq!(e.undo(&r).unwrap_err(), Error::NoHistory);
    let r = e.apply(&r, replace(f, 0, 1)).unwrap();
    let r = e.apply(&r, replace(f, 0, 0)).unwrap();
    assert_eq!(e.changes().len(), 0);
    assert_eq!(
        e.apply(&r, replace(f, 2, 1)).unwrap_err(),
        Error::HistoryLimit
    );
    let r = e.undo(&r).unwrap();
    assert_eq!(e.changes().len(), 1);
    assert_eq!(e.projected_slot(f, 0).unwrap().raw, 0x811);
    e.undo(&r).unwrap();
    assert_eq!(e.changes().len(), 0);
}
#[test]
fn invalid_operations_preserve_existing_diff_and_history() {
    let (mut session, v) = snapshot(&[], true);
    let f = find(&v, 0x812);
    let native = find(&v, 0x811);
    let mut e = Editor::new(&mut session, 4).unwrap();
    let rev = e.apply(&e.revision(), replace(f, 0, 1)).unwrap();
    let expected = *e.changes().next().unwrap();
    for (op, error) in [
        (replace(f, usize::MAX, 1), Error::NoSlot),
        (replace(f, 1, usize::MAX), Error::NoSlot),
        (replace(native, 0, 0), Error::IncompleteSchema),
        (Operation::CreateForm, Error::UnsupportedRemap),
        (Operation::DuplicateForm(f), Error::UnsupportedRemap),
        (Operation::DeleteForm(f), Error::IncompleteDependencies),
        (Operation::RemoveOverride(f), Error::IncompleteDependencies),
    ] {
        assert_eq!(e.apply(&rev, op).unwrap_err(), error);
        assert_eq!(e.changes().copied().collect::<Vec<_>>(), vec![expected]);
        assert_eq!(e.revision().sequence(), 1);
    }
    e.undo(&rev).unwrap();
    assert_eq!(e.changes().len(), 0);
}
#[test]
fn unknown_subrecords_and_missing_active_file_fail_closed() {
    let (mut session, v) = snapshot(&sub(b"ZZZZ", &0x810u32.to_le_bytes()), true);
    let f = find(&v, 0x812);
    let mut e = Editor::new(&mut session, 4).unwrap();
    assert_eq!(
        e.apply(&e.revision(), replace(f, 0, 1)).unwrap_err(),
        Error::IncompleteSchema
    );
    assert_eq!(e.changes().len(), 0);
    assert_eq!(
        Editor::new(&mut snapshot(&[], false).0, 4).err(),
        Some(Error::NoActiveFile)
    );
}
#[test]
fn usage_evidence_is_not_reused_after_a_replacement() {
    let src = source(bytes(&[]));
    let mut session = Session::new(2, 8 << 20);
    let v = session
        .load_with(
            &[plugin(&src, true)],
            None,
            Some(&mut |r, u| {
                u.apply(
                    Identity::from_form(r.forms_in_canonical_key_order()[0]).unwrap(),
                    Event::ConstructEmpty,
                )
                .map_err(|e| format!("{e:?}"))
            }),
            |_| true,
        )
        .unwrap();
    let f = find(&v, 0x812);
    let mut e = Editor::new(&mut session, 5).unwrap();
    assert_eq!(
        e.apply(&e.revision(), replace(f, 0, 1)).unwrap_err(),
        Error::UsageNotRebuildable
    );
    assert_eq!(e.revision().sequence(), 0);
}
