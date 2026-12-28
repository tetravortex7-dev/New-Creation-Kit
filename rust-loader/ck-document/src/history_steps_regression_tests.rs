use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::history_steps_tests::{exec_redo_steps, exec_undo_steps};
use crate::move_slot_tests::{exec_move, move_fixture_esp_bytes, open_move_doc};
use crate::redo_tests::{exec_replace, slot_raws};
use crate::swap_slots_tests::exec_swap;
use crate::{
    CancelControl, CatalogQuery, Command, Document, DocumentConfig, Error, IncomingQuery,
    OpenRequest, PendingChangesQuery, PluginInput, SlotRange, MOVE_GROUP_HISTORY_SLOT_BYTES,
    SWAP_GROUP_HISTORY_ENTRY_BYTES,
};

#[test]
fn invalid_steps_zero_and_over_depth_preserve_all_state_and_cursors() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();

    assert!(matches!(
        doc.undo_steps(&rev0, 0).unwrap_err(),
        Error::Edit(ck_edit::Error::InvalidStepCount { requested: 0 })
    ));
    assert!(matches!(
        doc.redo_steps(&rev0, 0).unwrap_err(),
        Error::Edit(ck_edit::Error::InvalidStepCount { requested: 0 })
    ));
    assert!(matches!(
        doc.undo_steps(&rev0, 1).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 1,
            available: 0,
        })
    ));
    assert!(matches!(
        doc.redo_steps(&rev0, 1).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 1,
            available: 0,
        })
    ));
    assert!(matches!(
        doc.undo_steps(&rev0, usize::MAX).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: usize::MAX,
            available: 0,
        })
    ));
    assert!(matches!(
        doc.redo_steps(&rev0, usize::MAX).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: usize::MAX,
            available: 0,
        })
    ));
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 2);
    let (rev2, _, _) = exec_swap(&mut doc, &rev1, flst_b, 0, 2);
    let (rev3, _, _) = exec_move(&mut doc, &rev2, flst_a, 0, 3);
    let (rev4, _, _) = exec_replace(&mut doc, &rev3, flst_b, 1, 0);
    let u = exec_undo_steps(&mut doc, &rev4, 2);
    let rev5 = u.revision;
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 2));
    let changes_before = doc.changes().to_vec();
    assert_eq!(changes_before.len(), 3);

    let sel5 = doc.select_form(&rev5, "mod.esp", 0x00000801).unwrap();
    let cat_cursor5 = doc
        .catalog_page(&rev5, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor5 = doc
        .incoming_references(
            &rev5,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor5 = doc
        .pending_changes(&rev5, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();

    let cases: Vec<(Command, ck_edit::Error)> = vec![
        (
            Command::UndoSteps {
                revision: rev5.clone(),
                steps: 0,
            },
            ck_edit::Error::InvalidStepCount { requested: 0 },
        ),
        (
            Command::RedoSteps {
                revision: rev5.clone(),
                steps: 0,
            },
            ck_edit::Error::InvalidStepCount { requested: 0 },
        ),
        (
            Command::UndoSteps {
                revision: rev5.clone(),
                steps: 3,
            },
            ck_edit::Error::InsufficientHistory {
                requested: 3,
                available: 2,
            },
        ),
        (
            Command::RedoSteps {
                revision: rev5.clone(),
                steps: 3,
            },
            ck_edit::Error::InsufficientHistory {
                requested: 3,
                available: 2,
            },
        ),
        (
            Command::UndoSteps {
                revision: rev5.clone(),
                steps: usize::MAX,
            },
            ck_edit::Error::InsufficientHistory {
                requested: usize::MAX,
                available: 2,
            },
        ),
        (
            Command::RedoSteps {
                revision: rev5.clone(),
                steps: usize::MAX,
            },
            ck_edit::Error::InsufficientHistory {
                requested: usize::MAX,
                available: 2,
            },
        ),
    ];
    for (cmd, expected_edit_err) in cases {
        let err = doc.execute(cmd).unwrap_err();
        assert!(matches!(err, Error::Edit(actual) if actual == expected_edit_err));
        assert_eq!(doc.revision().edit_sequence(), rev5.edit_sequence());
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 2));
        assert_eq!(doc.changes(), changes_before.as_slice());
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel5.handle()
        );
        assert!(doc
            .inspect_selection(&rev5, &sel5, SlotRange::default())
            .is_ok());
        assert!(doc
            .catalog_page(
                &rev5,
                &CatalogQuery::new().with_page_size(2),
                Some(&cat_cursor5),
            )
            .is_ok());
        assert!(doc
            .incoming_references(
                &rev5,
                base_k1,
                &IncomingQuery::new().with_page_size(1),
                Some(&inc_cursor5),
            )
            .is_ok());
        assert!(doc
            .pending_changes(
                &rev5,
                &PendingChangesQuery::new().with_page_size(1),
                Some(&chg_cursor5),
            )
            .is_ok());
    }
}

#[test]
fn closed_readonly_stale_and_foreign_revisions_rejected_before_step_validation() {
    let mut doc = Document::new(DocumentConfig::default());
    let closed_rev = doc.revision();
    for steps in [0, 1, 5] {
        assert!(matches!(
            doc.undo_steps(&closed_rev, steps).unwrap_err(),
            Error::NoDocument
        ));
        assert!(matches!(
            doc.redo_steps(&closed_rev, steps).unwrap_err(),
            Error::NoDocument
        ));
    }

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
    let ro_sel = doc
        .select_form(&ro_open.revision, "mod.esp", 0x00000801)
        .unwrap();
    for steps in [0, 1, 5] {
        assert!(matches!(
            doc.undo_steps(&ro_open.revision, steps).unwrap_err(),
            Error::Edit(ck_edit::Error::NoActiveFile)
        ));
        assert!(matches!(
            doc.redo_steps(&ro_open.revision, steps).unwrap_err(),
            Error::Edit(ck_edit::Error::NoActiveFile)
        ));
    }
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        ro_sel.handle()
    );

    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_a, 1, 2);
    let u = exec_undo_steps(&mut doc, &rev2, 1);
    let rev3 = u.revision;
    let sel3 = doc.select_form(&rev3, "mod.esp", 0x00000801).unwrap();

    let (other_doc, _, _) = open_move_doc(DocumentConfig::default(), false);
    let foreign_rev = other_doc.revision_for_coordinates(1, rev3.edit_sequence());

    for bad_rev in [rev2, foreign_rev] {
        for steps in [0, 1, 5] {
            assert!(matches!(
                doc.undo_steps(&bad_rev, steps).unwrap_err(),
                Error::StaleRevision
            ));
            assert!(matches!(
                doc.redo_steps(&bad_rev, steps).unwrap_err(),
                Error::StaleRevision
            ));
        }
    }
    assert_eq!(doc.revision().edit_sequence(), rev3.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel3.handle()
    );
}

#[test]
fn revision_exhaustion_overflow_atomic_for_undo_steps_and_redo_steps() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_swap(&mut doc, &rev1, flst_b, 0, 2);
    let (rev3, _, _) = exec_move(&mut doc, &rev2, flst_a, 0, 3);
    let (rev4, _, _) = exec_replace(&mut doc, &rev3, flst_b, 1, 0);
    let _ = exec_undo_steps(&mut doc, &rev4, 2);

    doc.set_edit_sequence_for_test(u64::MAX);
    let rev_max = doc.revision();
    let changes_before = doc.changes().to_vec();
    let sel_max = doc.select_form(&rev_max, "mod.esp", 0x00000801).unwrap();
    let cat_cursor = doc
        .catalog_page(&rev_max, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor = doc
        .incoming_references(
            &rev_max,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor = doc
        .pending_changes(
            &rev_max,
            &PendingChangesQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        doc.undo_steps(&rev_max, 0).unwrap_err(),
        Error::Edit(ck_edit::Error::InvalidStepCount { requested: 0 })
    ));
    assert!(matches!(
        doc.undo_steps(&rev_max, 3).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 3,
            available: 2,
        })
    ));
    assert!(matches!(
        doc.redo_steps(&rev_max, 0).unwrap_err(),
        Error::Edit(ck_edit::Error::InvalidStepCount { requested: 0 })
    ));
    assert!(matches!(
        doc.redo_steps(&rev_max, 3).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 3,
            available: 2,
        })
    ));

    for steps in [1, 2] {
        assert!(matches!(
            doc.undo_steps(&rev_max, steps).unwrap_err(),
            Error::RevisionExhausted
        ));
        assert!(matches!(
            doc.redo_steps(&rev_max, steps).unwrap_err(),
            Error::RevisionExhausted
        ));
        assert_eq!(doc.revision().edit_sequence(), u64::MAX);
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 2));
        assert_eq!(doc.changes(), changes_before.as_slice());
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel_max.handle()
        );
        assert!(doc
            .catalog_page(
                &rev_max,
                &CatalogQuery::new().with_page_size(2),
                Some(&cat_cursor),
            )
            .is_ok());
        assert!(doc
            .incoming_references(
                &rev_max,
                base_k1,
                &IncomingQuery::new().with_page_size(1),
                Some(&inc_cursor),
            )
            .is_ok());
        assert!(doc
            .pending_changes(
                &rev_max,
                &PendingChangesQuery::new().with_page_size(1),
                Some(&chg_cursor),
            )
            .is_ok());
    }
}

#[test]
fn atomic_failure_mid_batch_group_budget_and_history_limits_0_1_3() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();

    let (r1, _, _) = exec_swap(&mut doc, &rev0, flst_a, 0, 3);
    let (r2, _, _) = exec_move(&mut doc, &r1, flst_b, 0, 2);
    let (r3, _, _) = exec_move(&mut doc, &r2, flst_a, 0, 3);
    let u = exec_undo_steps(&mut doc, &r3, 2);
    let rev_mid = u.revision;
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 2));
    let changes_mid = doc.changes().to_vec();
    let slots_a_mid = slot_raws(&mut doc, flst_a);
    let slots_b_mid = slot_raws(&mut doc, flst_b);

    let b1 = SWAP_GROUP_HISTORY_ENTRY_BYTES;
    let b2 = 3 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let b3 = 4 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    doc.set_group_history_budget_for_test(b1 + b2);

    let sel_mid = doc.select_form(&rev_mid, "mod.esp", 0x00000801).unwrap();
    let cat_cursor = doc
        .catalog_page(&rev_mid, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor = doc
        .incoming_references(
            &rev_mid,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor = doc
        .pending_changes(
            &rev_mid,
            &PendingChangesQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        doc.redo_steps(&rev_mid, 2).unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == b1 + b2 + b3 && budget_bytes == b1 + b2
    ));
    assert_eq!(doc.revision().edit_sequence(), rev_mid.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 2));
    assert_eq!(doc.changes(), changes_mid.as_slice());
    assert_eq!(slot_raws(&mut doc, flst_a), slots_a_mid);
    assert_eq!(slot_raws(&mut doc, flst_b), slots_b_mid);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_mid.handle()
    );
    assert!(doc
        .catalog_page(
            &rev_mid,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor),
        )
        .is_ok());
    assert!(doc
        .incoming_references(
            &rev_mid,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor),
        )
        .is_ok());
    assert!(doc
        .pending_changes(
            &rev_mid,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor),
        )
        .is_ok());

    let redo1 = exec_redo_steps(&mut doc, &rev_mid, 1);
    assert_eq!(redo1.applied_steps, 1);
    assert_eq!((redo1.undo_depth, redo1.redo_depth), (2, 1));

    let mut cfg0 = DocumentConfig::default();
    cfg0.history_limit = 0;
    let (mut doc0, z0, _) = open_move_doc(cfg0, false);
    assert!(matches!(
        doc0.undo_steps(&z0, 0).unwrap_err(),
        Error::Edit(ck_edit::Error::InvalidStepCount { requested: 0 })
    ));
    assert!(matches!(
        doc0.undo_steps(&z0, 1).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 1,
            available: 0,
        })
    ));
    assert!(matches!(
        doc0.redo_steps(&z0, 1).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 1,
            available: 0,
        })
    ));

    let mut cfg1 = DocumentConfig::default();
    cfg1.history_limit = 1;
    let (mut doc1, o0, _) = open_move_doc(cfg1, false);
    let f1 = doc1.find_form("mod.esp", 0x00000801).unwrap();
    let (o1, _, _) = exec_replace(&mut doc1, &o0, f1, 0, 1);
    assert!(matches!(
        doc1.undo_steps(&o1, 2).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 2,
            available: 1,
        })
    ));
    let o2 = exec_undo_steps(&mut doc1, &o1, 1);
    assert_eq!((o2.undo_depth, o2.redo_depth), (0, 1));
    assert!(doc1.undo_depth() + doc1.redo_depth() <= 1);
    let o3 = exec_redo_steps(&mut doc1, &o2.revision, 1);
    assert_eq!((o3.undo_depth, o3.redo_depth), (1, 0));
    assert!(doc1.undo_depth() + doc1.redo_depth() <= 1);

    let mut cfg3 = DocumentConfig::default();
    cfg3.history_limit = 3;
    let (mut doc3, c0, _) = open_move_doc(cfg3, false);
    let f3a = doc3.find_form("mod.esp", 0x00000801).unwrap();
    let f3b = doc3.find_form("mod.esp", 0x00000802).unwrap();
    let (c1, _, _) = exec_replace(&mut doc3, &c0, f3a, 0, 1);
    let (c2, _, _) = exec_swap(&mut doc3, &c1, f3b, 0, 2);
    let (c3, _, _) = exec_move(&mut doc3, &c2, f3a, 0, 3);
    assert_eq!((doc3.undo_depth(), doc3.redo_depth()), (3, 0));
    let c4 = exec_undo_steps(&mut doc3, &c3, 3);
    assert_eq!((c4.undo_depth, c4.redo_depth), (0, 3));
    assert!(doc3.undo_depth() + doc3.redo_depth() <= 3);
    let c5 = exec_redo_steps(&mut doc3, &c4.revision, 3);
    assert_eq!((c5.undo_depth, c5.redo_depth), (3, 0));
    assert!(doc3.undo_depth() + doc3.redo_depth() <= 3);
}
