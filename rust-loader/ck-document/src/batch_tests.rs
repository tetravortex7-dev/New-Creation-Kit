use crate::move_slot_tests::open_move_doc;
use crate::redo_tests::{exec_redo, exec_replace, exec_undo};
use crate::*;

fn copies(pairs: &[(usize, usize)]) -> SlotCopies {
    SlotCopies::new(pairs).unwrap()
}

#[test]
fn batch_simultaneous_current_values_and_exactly_one_history_entry() {
    let (mut doc, rev, _) = open_move_doc(DocumentConfig::default(), true);
    let f = doc.find_form("mod.esp", 0x801).unwrap();
    let s = doc.projected_slots(f).unwrap();
    let (r, _, _) = exec_replace(&mut doc, &rev, f, 0, 2);
    let before = doc.changes().to_vec();
    let CommandOutput::BatchEdited {
        revision,
        changed_destinations,
        change_count,
        is_dirty,
    } = doc
        .execute(Command::BatchCopyListSlots {
            revision: r,
            form: f,
            copies: copies(&[(3, 0), (1, 0), (0, 1), (2, 2)]),
        })
        .unwrap()
    else {
        panic!()
    };
    assert_eq!((changed_destinations, change_count, is_dirty), (3, 3, true));
    assert_eq!(doc.projected_slots(f).unwrap(), [s[1], s[2], s[2], s[2]]);
    let after = doc.changes().to_vec();
    let (r, _, _) = exec_undo(&mut doc, &revision);
    assert_eq!(doc.changes(), before);
    let (r, _, _) = exec_redo(&mut doc, &r);
    assert_eq!(doc.changes(), after);
    let undone = doc.undo_steps(&r, 2).unwrap();
    assert_eq!(
        (undone.undo_depth, undone.redo_depth, undone.change_count),
        (0, 2, 0)
    );
    let redone = doc.redo_steps(&undone.revision, 2).unwrap();
    assert_eq!((redone.undo_depth, redone.redo_depth), (2, 0));
    assert_eq!(doc.changes(), after);
    doc.batch_copy_list_slots(&redone.revision, f, copies(&[(0, 1), (2, 0)]))
        .unwrap();
    assert_eq!(doc.projected_slots(f).unwrap(), [s[2], s[2], s[1], s[2]]);
    assert_eq!(doc.changes()[0], before[0]);
}

#[test]
fn invalid_noop_and_scope_preserve_dirty_redo_selection_cursor() {
    let (mut doc, initial, _) = open_move_doc(DocumentConfig::default(), true);
    let f = doc.find_form("mod.esp", 0x801).unwrap();
    let named = doc.find_form("mod.esp", 0x804).unwrap();
    let master = doc.find_form("base.esm", 0x820).unwrap();
    let (r, _, _) = exec_replace(&mut doc, &initial, f, 0, 1);
    doc.batch_copy_list_slots(&r, f, copies(&[(0, 2), (1, 2)]))
        .unwrap();
    let undo = doc.undo_steps(&doc.revision(), 1).unwrap();
    let rev = undo.revision;
    let changes = doc.changes().to_vec();
    doc.select_handle(&rev, f).unwrap();
    let q = CatalogQuery::new().with_page_size(1);
    let cursor = doc
        .catalog_page(&rev, &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let CommandOutput::BatchEdited {
        changed_destinations,
        revision,
        ..
    } = doc
        .batch_copy_list_slots(&rev, f, copies(&[(0, 1), (1, 0)]))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(changed_destinations, 0);
    assert!(revision.matches(&rev));
    for pairs in [[(0, 2), (3, 4)], [(0, 2), (usize::MAX, 1)]] {
        assert!(matches!(
            doc.batch_copy_list_slots(&rev, f, copies(&pairs)),
            Err(Error::Edit(ck_edit::Error::NoSlot))
        ));
    }
    assert!(matches!(
        doc.batch_copy_list_slots(&initial, f, copies(&[(0, 0)])),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.batch_copy_list_slots(&rev, named, copies(&[(0, 0)])),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(matches!(
        doc.batch_copy_list_slots(&rev, master, copies(&[(0, 0)])),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert_eq!(doc.changes(), changes);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), f);
    assert!(doc.catalog_page(&rev, &q, Some(&cursor)).is_ok());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    let redone = doc.redo_steps(&rev, 1).unwrap();
    assert_eq!(redone.change_count, 2);
}

#[test]
fn batch_bounds_and_duplicate_destinations_are_typed() {
    for requested in [0, 257] {
        assert!(
            matches!(SlotCopies::new(&vec![(0,1);requested]), Err(ck_edit::Error::InvalidBatchCount{requested:n,maximum:256}) if n==requested)
        );
    }
    assert!(matches!(
        SlotCopies::new(&[(0, 1), (1, 1), (0, 1)]),
        Err(ck_edit::Error::DuplicateDestination { index: 0 })
    ));
    assert_eq!(
        copies(&(0..256).map(|i| (i, 0)).collect::<Vec<_>>()).replay_bytes(),
        256 * std::mem::size_of::<(usize, usize)>()
    );
}

#[test]
fn mixed_group_and_replay_budgets_are_cumulative_and_branch_atomic() {
    let (mut doc, rev, _) = open_move_doc(DocumentConfig::default(), true);
    let f = doc.find_form("mod.esp", 0x801).unwrap();
    let slot = BATCH_HISTORY_SLOT_BYTES;
    let pair = copies(&[(0, 1)]).replay_bytes();
    doc.batch_replay_budget = pair * 2;
    doc.set_group_history_budget_for_test(SWAP_GROUP_HISTORY_ENTRY_BYTES + slot);
    doc.swap_list_slots(&rev, f, 0, 1).unwrap();
    let before = doc.changes().to_vec();
    let rev = doc.revision();
    assert!(
        matches!(doc.batch_copy_list_slots(&rev,f,copies(&[(0,1),(1,0)])),Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded{requested_bytes,budget_bytes})) if requested_bytes==SWAP_GROUP_HISTORY_ENTRY_BYTES+2*slot && budget_bytes==SWAP_GROUP_HISTORY_ENTRY_BYTES+slot)
    );
    assert_eq!(doc.changes(), before);
    doc.batch_copy_list_slots(&rev, f, copies(&[(0, 1), (2, 2)]))
        .unwrap();
    assert_eq!(doc.changes(), &before[1..]);
    assert_eq!(doc.undo_depth(), 2);
    let full = doc.revision();
    let full_changes = doc.changes().to_vec();
    let CommandOutput::BatchEdited {
        revision,
        changed_destinations,
        ..
    } = doc
        .batch_copy_list_slots(&full, f, copies(&[(0, 0), (2, 2)]))
        .unwrap()
    else {
        panic!()
    };
    assert!(revision.matches(&full));
    assert_eq!((changed_destinations, doc.undo_depth()), (0, 2));
    assert_eq!(doc.changes(), full_changes);
    doc.set_group_history_budget_for_test(usize::MAX);
    let revision = doc.revision();
    assert!(
        matches!(doc.batch_copy_list_slots(&revision,f,copies(&[(2,0)])),Err(Error::BatchReplayBudgetExceeded{requested_bytes,budget_bytes}) if requested_bytes==pair*3 && budget_bytes==pair*2)
    );
    assert!(doc.revision().matches(&revision));
    assert_eq!(doc.changes(), &before[1..]);
    let (r, _, _) = exec_undo(&mut doc, &revision);
    let (r, _, _) = exec_redo(&mut doc, &r);
    let (r, _, _) = exec_undo(&mut doc, &r);
    doc.batch_copy_list_slots(&r, f, copies(&[(2, 0), (0, 0)]))
        .unwrap();
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert!(matches!(
        doc.batch_copy_list_slots(&doc.revision(), f, copies(&[(3, 2)])),
        Err(Error::BatchReplayBudgetExceeded { .. })
    ));
}

#[test]
fn full_256_slot_rotation_is_one_step_and_reverts_byte_for_byte() {
    use crate::catalog_tests::{base_esm_rich, group, record, sub, tes4};
    let mut doc = Document::new(DocumentConfig::default());
    let body = (0..256)
        .flat_map(|i| sub(b"LNAM", &(0x801u32 + i % 2).to_le_bytes()))
        .collect::<Vec<_>>();
    let plugin = [
        tes4(0, 1, &[b"Base.esm\0"]),
        group(b"FLST", &[record(b"FLST", 0x01000801, 0, &body)]),
    ]
    .concat();
    let r = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Batch.esp", plugin, true),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    let f = doc.find_form("batch.esp", 0x801).unwrap();
    let before = doc.projected_slots(f).unwrap();
    let pairs = copies(
        &(0..256)
            .rev()
            .map(|i| (i, (i + 1) % 256))
            .collect::<Vec<_>>(),
    );
    let CommandOutput::BatchEdited {
        changed_destinations,
        change_count,
        revision,
        ..
    } = doc.batch_copy_list_slots(&r, f, pairs.clone()).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        (changed_destinations, change_count, doc.undo_depth()),
        (256, 256, 1)
    );
    let mut rotated = before.clone();
    rotated.rotate_left(1);
    assert_eq!(doc.projected_slots(f).unwrap(), rotated);
    doc.batch_copy_list_slots(&revision, f, pairs).unwrap();
    assert_eq!(doc.projected_slots(f).unwrap(), before);
    assert!(!doc.is_dirty());
    assert_eq!(doc.undo_depth(), 2);
    let r = doc.revision();
    exec_undo(&mut doc, &r);
    assert_eq!(doc.projected_slots(f).unwrap(), rotated);
}
