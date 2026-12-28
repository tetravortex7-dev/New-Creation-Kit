use crate::move_slot_tests::open_move_doc;
use crate::redo_tests::{exec_redo, exec_replace, exec_undo};
use crate::{Command, CommandOutput, DocumentConfig, Error};

#[test]
fn copy_tracks_projection_and_restores_destination_across_mixed_history() {
    let (mut doc, rev, _) = open_move_doc(DocumentConfig::default(), true);
    let form = doc.find_form("mod.esp", 0x801).unwrap();
    let slots = doc.projected_slots(form).unwrap();
    doc.swap_list_slots(&rev, form, 0, 1).unwrap();
    let swapped = doc.changes().to_vec();
    let selection = doc.select_handle(&doc.revision(), form).unwrap();
    doc.copy_current_list_slot_for_selection(&doc.revision(), &selection, 0, 1)
        .unwrap();
    assert!(doc.current_selection().unwrap().is_none());
    assert_eq!(doc.changes(), &swapped[..1]);
    let rev = doc.revision();
    let (rev, _, _) = exec_undo(&mut doc, &rev);
    assert_eq!(doc.changes(), swapped);
    let (rev, _, _) = exec_redo(&mut doc, &rev);
    assert_eq!(doc.changes(), &swapped[..1]);
    let CommandOutput::Edited {
        revision,
        change_count,
        is_dirty,
    } = doc
        .execute(Command::CopyCurrentListSlot {
            revision: rev,
            form,
            from_index: 0,
            to_index: 2,
        })
        .unwrap()
    else {
        panic!()
    };
    assert!(is_dirty);
    assert_eq!(change_count, 2);
    let (rev, _, _) = exec_replace(&mut doc, &revision, form, 3, 0);
    assert_eq!(
        doc.projected_slots(form).unwrap(),
        [slots[1], slots[1], slots[1], slots[0]]
    );
    let expected = doc.changes().to_vec();
    let undo = doc.undo_steps(&rev, 4).unwrap();
    assert!(!undo.is_dirty);
    assert_eq!(undo.redo_depth, 4);
    let redo = doc.redo_steps(&undo.revision, 4).unwrap();
    assert_eq!((redo.undo_depth, redo.redo_depth), (4, 0));
    assert_eq!(doc.changes(), expected);
}

#[test]
fn noop_and_invalid_copy_preserve_selection_revision_and_redo() {
    let (mut doc, original, _) = open_move_doc(DocumentConfig::default(), true);
    let (other, foreign, _) = open_move_doc(DocumentConfig::default(), true);
    let form = doc.find_form("mod.esp", 0x801).unwrap();
    let alien = other.find_form("mod.esp", 0x801).unwrap();
    let old = doc.select_handle(&original, form).unwrap();
    let (rev, _, _) = exec_replace(&mut doc, &original, form, 0, 1);
    doc.copy_current_list_slot_by_key(&rev, "mod.esp", 0x801, 0, 2)
        .unwrap();
    let rev = doc.revision();
    let (rev, _, _) = exec_undo(&mut doc, &rev);
    let before = doc.changes().to_vec();
    doc.select_handle(&rev, form).unwrap();
    for (a, b) in [(0, 0), (0, 1)] {
        doc.copy_current_list_slot(&rev, form, a, b).unwrap();
    }
    for (a, b) in [(4, 4), (usize::MAX, 0), (0, 4)] {
        assert!(matches!(
            doc.copy_current_list_slot(&rev, form, a, b),
            Err(Error::Edit(ck_edit::Error::NoSlot))
        ));
    }
    for stale in [original, foreign] {
        assert!(matches!(
            doc.copy_current_list_slot(&stale, form, 0, 0),
            Err(Error::StaleRevision)
        ));
    }
    assert!(matches!(
        doc.copy_current_list_slot(&rev, alien, 0, 0),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    assert!(matches!(
        doc.copy_current_list_slot_for_selection(&rev, &old, 0, 0),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.copy_current_list_slot_by_key(&rev, "mod.esp", 0x805, 0, 0),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), form);
    assert_eq!(doc.changes(), before);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    exec_redo(&mut doc, &rev);
    assert_eq!(doc.changes().len(), 2);
}
