use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::move_slot_tests::{exec_move, move_fixture_esp_bytes, open_move_doc};
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_form_tests::exec_revert_form;
use crate::swap_slots_tests::exec_swap;
use crate::{
    CancelControl, CatalogQuery, Command, Document, DocumentConfig, Error, IncomingQuery,
    OpenRequest, PendingChangesQuery, PluginInput, SlotRange, MOVE_GROUP_HISTORY_SLOT_BYTES,
    SWAP_GROUP_HISTORY_ENTRY_BYTES,
};
use ck_edit::Change;
use std::mem::size_of;

#[test]
fn pending_changes_cursor_regression_and_noop_failed_moves_preserve_state() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let flst_dup = doc.find_form("mod.esp", 0x00000803).unwrap();
    let named = doc.find_form("mod.esp", 0x00000804).unwrap();
    let flagged = doc.find_form("mod.esp", 0x00000805).unwrap();
    let empty = doc.find_form("mod.esp", 0x00000806).unwrap();
    let single = doc.find_form("mod.esp", 0x00000807).unwrap();
    let own_kywd = doc.find_form("mod.esp", 0x00000809).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let base_flst = doc.find_form("base.esm", 0x00000820).unwrap();
    let light_k1 = doc.find_form("light.esl", 0x00000801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_b, 0, 1);
    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst_b, 2, 0);
    let (rev4, _, _) = exec_undo(&mut doc, &rev3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
    assert!(doc.is_dirty());
    assert_eq!(doc.changes().len(), 2);

    let sel4 = doc.select_form(&rev4, "mod.esp", 0x00000801).unwrap();
    let cat_cursor4 = doc
        .catalog_page(&rev4, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor4 = doc
        .incoming_references(
            &rev4,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_page4 = doc
        .pending_changes(&rev4, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap();
    assert_eq!(chg_page4.changes.len(), 1);
    assert!(!chg_page4.exhausted);
    assert_eq!(chg_page4.total_changed_slots, 2);
    let chg_cursor4 = chg_page4.next_cursor.unwrap();

    for (form, from_index, to_index) in [
        (flst_a, 0, 0),
        (flst_a, 0, 1),
        (flst_a, 1, 0),
        (flst_dup, 0, 1),
        (flst_dup, 1, 0),
        (single, 0, 0),
    ] {
        let (nr, nd, nc) = exec_move(&mut doc, &rev4, form, from_index, to_index);
        assert_eq!(nr.edit_sequence(), rev4.edit_sequence());
        assert!(nd && nc == 2);
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel4.handle()
        );
        assert!(doc
            .catalog_page(
                &rev4,
                &CatalogQuery::new().with_page_size(2),
                Some(&cat_cursor4),
            )
            .is_ok());
        assert!(doc
            .incoming_references(
                &rev4,
                base_k1,
                &IncomingQuery::new().with_page_size(1),
                Some(&inc_cursor4),
            )
            .is_ok());
        let next_chg = doc
            .pending_changes(
                &rev4,
                &PendingChangesQuery::new().with_page_size(1),
                Some(&chg_cursor4),
            )
            .unwrap();
        assert_eq!(next_chg.changes.len(), 1);
        assert!(next_chg.exhausted);
    }

    for (form, index_a, index_b) in [(flst_a, 0, 0), (flst_a, 0, 1), (flst_dup, 0, 1)] {
        let (nr, nd, nc) = exec_swap(&mut doc, &rev4, form, index_a, index_b);
        assert_eq!(nr.edit_sequence(), rev4.edit_sequence());
        assert!(nd && nc == 2);
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
        let next_chg = doc
            .pending_changes(
                &rev4,
                &PendingChangesQuery::new().with_page_size(1),
                Some(&chg_cursor4),
            )
            .unwrap();
        assert_eq!(next_chg.changes.len(), 1);
        assert!(next_chg.exhausted);
    }

    let (other_doc, other_rev, _) = open_move_doc(DocumentConfig::default(), false);
    let foreign_handle = other_doc.find_form("mod.esp", 0x00000801).unwrap();
    let foreign_rev = other_doc.revision_for_coordinates(1, 4);
    let foreign_sel = other_doc
        .resolve_selection_by_key(&other_rev, "mod.esp", 0x00000801)
        .unwrap();

    let failures = [
        (
            Command::MoveListSlot {
                revision: rev3.clone(),
                form: flst_a,
                from_index: 0,
                to_index: 2,
            },
            "stale_rev",
        ),
        (
            Command::MoveListSlot {
                revision: foreign_rev,
                form: flst_a,
                from_index: 0,
                to_index: 2,
            },
            "foreign_rev",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: foreign_handle,
                from_index: 0,
                to_index: 2,
            },
            "foreign_handle",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: flst_a,
                from_index: 4,
                to_index: 0,
            },
            "no_slot",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: flst_a,
                from_index: 0,
                to_index: 4,
            },
            "no_slot",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: empty,
                from_index: 0,
                to_index: 0,
            },
            "no_slot",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: single,
                from_index: 0,
                to_index: 1,
            },
            "no_slot",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: single,
                from_index: 1,
                to_index: 0,
            },
            "no_slot",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: base_k1,
                from_index: 0,
                to_index: 0,
            },
            "not_active_own",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: base_flst,
                from_index: 0,
                to_index: 1,
            },
            "not_active_own",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: light_k1,
                from_index: 0,
                to_index: 0,
            },
            "not_active_own",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: named,
                from_index: 0,
                to_index: 0,
            },
            "incomplete_schema",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: flagged,
                from_index: 0,
                to_index: 1,
            },
            "incomplete_schema",
        ),
        (
            Command::MoveListSlot {
                revision: rev4.clone(),
                form: own_kywd,
                from_index: 0,
                to_index: 0,
            },
            "incomplete_schema",
        ),
    ];
    for (cmd, kind) in failures {
        let err = doc.execute(cmd).unwrap_err();
        match kind {
            "stale_rev" | "foreign_rev" => assert!(matches!(err, Error::StaleRevision)),
            "foreign_handle" => assert!(matches!(err, Error::Edit(ck_edit::Error::UnknownForm))),
            "no_slot" => assert!(matches!(err, Error::Edit(ck_edit::Error::NoSlot))),
            "not_active_own" => assert!(matches!(
                err,
                Error::Edit(ck_edit::Error::NotActiveOwnDefinition)
            )),
            "incomplete_schema" => {
                assert!(matches!(err, Error::Edit(ck_edit::Error::IncompleteSchema)))
            }
            _ => unreachable!(),
        }
        assert_eq!(doc.revision().edit_sequence(), rev4.edit_sequence());
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
        assert_eq!(doc.changes().len(), 2);
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel4.handle()
        );
        assert!(doc
            .pending_changes(
                &rev4,
                &PendingChangesQuery::new().with_page_size(1),
                Some(&chg_cursor4),
            )
            .is_ok());
    }

    assert!(matches!(
        doc.move_list_slot_by_key(&rev4, "missing.esp", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::FormNotFound
    ));
    assert!(matches!(
        doc.move_list_slot_by_key(&rev4, "", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::InvalidSelection(_)
    ));
    assert!(matches!(
        doc.move_list_slot_by_key(&rev4, "mod.esp", 0, 0, 1)
            .unwrap_err(),
        Error::InvalidSelection(_)
    ));
    assert!(matches!(
        doc.move_list_slot_for_selection(&rev4, &foreign_sel, 0, 1)
            .unwrap_err(),
        Error::StaleHandle
    ));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));

    let (rev5, dirty5, cnt5) = exec_move(&mut doc, &rev4, flst_a, 0, 2);
    assert!(dirty5 && cnt5 == 4);
    assert_eq!(rev5.edit_sequence(), 5);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (3, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(
            &rev5,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor4),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.incoming_references(
            &rev5,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor4),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.pending_changes(
            &rev5,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor4),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.inspect_selection(&rev5, &sel4, SlotRange::default())
            .unwrap_err(),
        Error::StaleHandle
    ));
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev5.clone(),
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoHistory)
    ));

    let chg_page5 = doc
        .pending_changes(&rev5, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap();
    assert_eq!(chg_page5.changes.len(), 1);
    assert!(!chg_page5.exhausted);
    let chg_cursor5 = chg_page5.next_cursor.unwrap();
    let (rev5_noop, _, _) = exec_swap(&mut doc, &rev5, flst_a, 1, 1);
    assert_eq!(rev5_noop.edit_sequence(), rev5.edit_sequence());
    assert!(doc
        .pending_changes(
            &rev5,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor5),
        )
        .is_ok());
    let (rev6, _, _) = exec_swap(&mut doc, &rev5, flst_a, 0, 3);
    assert_eq!(rev6.edit_sequence(), 6);
    assert!(matches!(
        doc.pending_changes(
            &rev6,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor5),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
}

#[test]
fn closed_readonly_cross_generation_and_revision_exhaustion() {
    let mut doc = Document::new(DocumentConfig::default());
    let closed_rev = doc.revision();
    let (sample_doc, _, _) = open_move_doc(DocumentConfig::default(), false);
    let sample_handle = sample_doc.find_form("mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: closed_rev.clone(),
            form: sample_handle,
            from_index: 0,
            to_index: 1,
        })
        .unwrap_err(),
        Error::NoDocument
    ));
    assert!(matches!(
        doc.move_list_slot_by_key(&closed_rev, "mod.esp", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::NoDocument
    ));

    let ro_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory("Mod.esp", move_fixture_esp_bytes(true), false),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let ro_flst = doc.find_form("mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: ro_open.revision.clone(),
            form: ro_flst,
            from_index: 0,
            to_index: 2,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));
    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: ro_open.revision.clone(),
            form: ro_flst,
            from_index: 0,
            to_index: 0,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));
    assert!(matches!(
        doc.move_list_slot_by_key(&ro_open.revision, "mod.esp", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));

    let active_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", move_fixture_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(active_open.generation, 2);
    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: active_open.revision.clone(),
            form: ro_flst,
            from_index: 0,
            to_index: 2,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::UnknownForm)
    ));

    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let (r1, _, _) = exec_replace(&mut doc, &active_open.revision, flst_a, 0, 1);
    let (r2, _, _) = exec_replace(&mut doc, &r1, flst_b, 0, 1);
    let _ = exec_undo(&mut doc, &r2);
    doc.set_edit_sequence_for_test(u64::MAX);
    let rev_max = doc.revision();
    let sel_max = doc.select_form(&rev_max, "mod.esp", 0x00000801).unwrap();

    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: rev_max.clone(),
            form: flst_a,
            from_index: 0,
            to_index: 2,
        })
        .unwrap_err(),
        Error::RevisionExhausted
    ));
    assert_eq!(doc.revision().edit_sequence(), u64::MAX);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(doc.changes().len(), 1);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );

    let (noop_max, nd, nc) = exec_move(&mut doc, &rev_max, flst_a, 0, 0);
    assert_eq!(noop_max.edit_sequence(), u64::MAX);
    assert!(nd && nc == 1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );
}

#[test]
fn grouped_budget_limits_0_1_2_and_cumulative_interplay_with_swap_and_revert() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();

    let move2 = 2 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let move3 = 3 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let short_budget = move2 - 1;
    doc.set_group_history_budget_for_test(short_budget);
    let sel0 = doc.select_form(&rev0, "mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: rev0.clone(),
            form: flst_a,
            from_index: 0,
            to_index: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == move2 && budget_bytes == short_budget
    ));
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert!(!doc.is_dirty());
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel0.handle()
    );

    let shared_budget = move2 + SWAP_GROUP_HISTORY_ENTRY_BYTES + size_of::<Change>();
    doc.set_group_history_budget_for_test(shared_budget);
    let (r1, d1, c1) = exec_move(&mut doc, &rev0, flst_a, 0, 1);
    assert!(d1 && c1 == 2);
    let (r2, d2, c2) = exec_swap(&mut doc, &r1, flst_b, 0, 1);
    assert!(d2 && c2 == 4);
    let (r3, _, _) = exec_replace(&mut doc, &r2, flst_b, 2, 0);
    let (r4, _, _) = exec_undo(&mut doc, &r3);
    let sel4 = doc.select_form(&r4, "mod.esp", 0x00000801).unwrap();

    assert!(matches!(
        doc.execute(Command::MoveListSlot {
            revision: r4.clone(),
            form: flst_a,
            from_index: 0,
            to_index: 2,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == move2 + SWAP_GROUP_HISTORY_ENTRY_BYTES + move3
            && budget_bytes == shared_budget
    ));
    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: r4.clone(),
            form: flst_a,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == move2 + SWAP_GROUP_HISTORY_ENTRY_BYTES + 2 * size_of::<Change>()
            && budget_bytes == shared_budget
    ));
    assert_eq!(doc.revision().edit_sequence(), r4.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
    assert_eq!(doc.changes().len(), 4);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel4.handle()
    );

    let (r5, d5, c5) = exec_undo(&mut doc, &r4);
    assert!(d5 && c5 == 2);
    let (r6, d6, c6) = exec_move(&mut doc, &r5, flst_b, 0, 1);
    assert!(d6 && c6 == 4);
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x820, 0x810]);
    let (r7, _, _) = exec_undo(&mut doc, &r6);
    let (r8, d8, c8) = exec_undo(&mut doc, &r7);
    assert!(!d8 && c8 == 0);
    assert_eq!(r8.edit_sequence(), 8);

    let mut cfg0 = DocumentConfig::default();
    cfg0.history_limit = 0;
    let (mut doc0, z0, _) = open_move_doc(cfg0, false);
    let f0 = doc0.find_form("mod.esp", 0x00000801).unwrap();
    let f0_dup = doc0.find_form("mod.esp", 0x00000803).unwrap();
    let (zn1, _, _) = exec_move(&mut doc0, &z0, f0, 0, 0);
    assert_eq!(zn1.edit_sequence(), 0);
    let (zn2, _, _) = exec_move(&mut doc0, &z0, f0_dup, 0, 1);
    assert_eq!(zn2.edit_sequence(), 0);
    assert!(matches!(
        doc0.execute(Command::MoveListSlot {
            revision: z0,
            form: f0,
            from_index: 0,
            to_index: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryLimit)
    ));

    let mut cfg1 = DocumentConfig::default();
    cfg1.history_limit = 1;
    let (mut doc1, o0, _) = open_move_doc(cfg1, false);
    let f1 = doc1.find_form("mod.esp", 0x00000801).unwrap();
    let (o1, d1, c1) = exec_move(&mut doc1, &o0, f1, 0, 2);
    assert!(d1 && c1 == 3);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert!(matches!(
        doc1.execute(Command::MoveListSlot {
            revision: o1.clone(),
            form: f1,
            from_index: 1,
            to_index: 3,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryLimit)
    ));
    let (o2, d2, c2) = exec_undo(&mut doc1, &o1);
    assert!(!d2 && c2 == 0);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    let (o3, d3, c3) = exec_redo(&mut doc1, &o2);
    assert!(d3 && c3 == 3);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    let (o4, _, _) = exec_undo(&mut doc1, &o3);
    let (o5, d5, c5) = exec_move(&mut doc1, &o4, f1, 3, 0);
    assert!(d5 && c5 == 4);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert!(doc1.undo_depth() + doc1.redo_depth() <= 1);
    assert_eq!(o5.edit_sequence(), 5);

    let mut cfg2 = DocumentConfig::default();
    cfg2.history_limit = 2;
    let (mut doc2, b0, _) = open_move_doc(cfg2, false);
    let f2 = doc2.find_form("mod.esp", 0x00000801).unwrap();
    let (b1, _, _) = exec_move(&mut doc2, &b0, f2, 0, 2);
    let (b2, _, _) = exec_swap(&mut doc2, &b1, f2, 2, 3);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert!(matches!(
        doc2.execute(Command::MoveListSlot {
            revision: b2.clone(),
            form: f2,
            from_index: 0,
            to_index: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryLimit)
    ));
    let (b3, _, _) = exec_undo(&mut doc2, &b2);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (1, 1));
    let (b4, d4, c4) = exec_revert_form(&mut doc2, &b3, f2);
    assert!(!d4 && c4 == 0);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert!(doc2.undo_depth() + doc2.redo_depth() <= 2);
    let (b5, d5, c5) = exec_undo(&mut doc2, &b4);
    assert!(d5 && c5 == 3);
    let (b6, d6, c6) = exec_redo(&mut doc2, &b5);
    assert!(!d6 && c6 == 0);
    assert_eq!(b6.edit_sequence(), 6);
}
