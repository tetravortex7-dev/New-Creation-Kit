use crate::kywd_tests::{mixed_plugin, set_kywd, temp_root};
use crate::typed_inspector_tests::open_doc;
use crate::*;

fn draft() -> Document {
    let mut d = open_doc(vec![PluginInput::from_memory(
        "Test.esp",
        mixed_plugin(),
        true,
    )]);
    let k = d.find_form("Test.esp", 0x801).unwrap();
    set_kywd(&mut d, k, KywdField::Tnam, 1).unwrap();
    set_kywd(&mut d, k, KywdField::Cnam, 2).unwrap();
    set_kywd(&mut d, k, KywdField::Cnam, 3).unwrap();
    let g = d.find_form("Test.esp", 0x805).unwrap();
    d.execute(Command::SetGlobFltv {
        revision: d.revision(),
        form: g,
        bits: 0x80000000,
    })
    .unwrap();
    let l = d.find_form("Test.esp", 0x806).unwrap();
    d.copy_current_list_slot(&d.revision(), l, 0, 1).unwrap();
    d
}

#[test]
fn all_pending_changes_exact_projection_and_replay() {
    let mut d = draft();
    let k = d.find_form("Test.esp", 0x801).unwrap();
    let rev = d.revision();
    d.select_handle(&rev, k).unwrap();
    let q = AllPendingChangesQuery {
        namespace: Some("TEST.esp".into()),
        page_size: 2,
        ..Default::default()
    };
    let page = d.all_pending_changes(&rev, &q, None).unwrap();
    assert_eq!(
        (
            page.start_index,
            page.next_index,
            page.total_changes,
            page.matching_changes
        ),
        (0, 2, 4, 4)
    );
    assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    let [PendingChange::Flst(slot), PendingChange::GlobFltv { source, change }] =
        page.changes.as_slice()
    else {
        panic!()
    };
    assert_eq!(
        slot.as_ref(),
        &d.pending_changes(&rev, &PendingChangesQuery::default(), None)
            .unwrap()
            .changes[0]
    );
    assert_eq!(
        (source.namespace(), source.local_id(), source.handle()),
        ("test.esp", 0x805, change.form)
    );
    assert_eq!((change.before, change.after), (0, 0x80000000));
    set_kywd(&mut d, k, KywdField::Cnam, 3).unwrap();
    let root = temp_root("all-pending");
    let request = SaveAsRequest::new(root.clone(), "export");
    d.save_as(&rev, &request).unwrap();
    assert!(
        matches!(d.save_as(&rev,&request),Err(Error::Save(ck_save::Error::Io(e))) if e.kind()==std::io::ErrorKind::AlreadyExists)
    );
    std::fs::remove_dir_all(root).unwrap();
    let cursor = page.next_cursor.as_ref().unwrap();
    let tail = d.all_pending_changes(&rev, &q, Some(cursor)).unwrap();
    assert_eq!((tail.start_index, tail.next_index), (2, 4));
    assert!(tail.next_cursor.is_none());
    let [PendingChange::Kywd { source, change: c }, PendingChange::Kywd { change: t, .. }] =
        tail.changes.as_slice()
    else {
        panic!()
    };
    assert_eq!(
        (source.namespace(), source.local_id(), source.handle()),
        ("test.esp", 0x801, k)
    );
    assert_eq!((c.field, c.before, c.after), (KywdField::Cnam, 0xffffff, 3));
    assert_eq!((t.field, t.before, t.after), (KywdField::Tnam, 0, 1));
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), k);
    assert_eq!((d.undo_depth(), d.redo_depth()), (5, 0));
    d.revert_all_changes(&rev).unwrap();
    assert!(matches!(
        d.all_pending_changes(&rev, &q, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.all_pending_changes(&d.revision(), &q, Some(cursor)),
        Err(Error::StaleCursor)
    ));
    let count = |d: &Document| {
        d.all_pending_changes(&d.revision(), &q, None)
            .unwrap()
            .total_changes
    };
    assert_eq!(count(&d), 0);
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(count(&d), 4);
    d.redo_steps(&d.revision(), 1).unwrap();
    assert_eq!(count(&d), 0);
    d.undo_steps(&d.revision(), 1).unwrap();
    set_kywd(&mut d, k, KywdField::Cnam, 0xffffff).unwrap();
    assert_eq!(count(&d), 3);
}

#[test]
fn all_pending_changes_scope_bounds_and_owner() {
    let d = draft();
    let rev = d.revision();
    let mut q = AllPendingChangesQuery {
        page_size: 1,
        ..Default::default()
    };
    let first = d.all_pending_changes(&rev, &q, None).unwrap();
    let cursor = first.next_cursor.as_ref().unwrap();
    let other = draft();
    assert!(matches!(
        other.all_pending_changes(&other.revision(), &q, Some(cursor)),
        Err(Error::StaleCursor)
    ));
    for (scope, n) in [
        (PendingScope::Flst, 1),
        (PendingScope::Glob, 1),
        (PendingScope::Kywd, 2),
    ] {
        q.scope = scope;
        assert!(matches!(
            d.all_pending_changes(&rev, &q, Some(cursor)),
            Err(Error::CursorFilterMismatch)
        ));
        assert_eq!(
            d.all_pending_changes(&rev, &q, None)
                .unwrap()
                .matching_changes,
            n
        );
    }
    q.scope = PendingScope::All;
    q.namespace = Some("other.esp".into());
    assert!(matches!(
        d.all_pending_changes(&rev, &q, Some(cursor)),
        Err(Error::CursorFilterMismatch)
    ));
    let empty = d.all_pending_changes(&rev, &q, None).unwrap();
    assert_eq!((empty.total_changes, empty.matching_changes), (4, 0));
    assert!(empty.changes.is_empty() && empty.next_cursor.is_none());
    for ns in [String::new(), "a".repeat(257), "bad\n".into()] {
        q.namespace = Some(ns);
        assert!(matches!(
            d.all_pending_changes(&rev, &q, None),
            Err(Error::InvalidQuery(_))
        ));
    }
    q.namespace = None;
    for n in [0, 257] {
        q.page_size = n;
        assert!(matches!(
            d.all_pending_changes(&rev, &q, None),
            Err(Error::InvalidQuery(_))
        ));
    }
    q.page_size = 256;
    assert_eq!(
        d.all_pending_changes(&rev, &q, Some(cursor))
            .unwrap()
            .changes
            .len(),
        3
    );
}
