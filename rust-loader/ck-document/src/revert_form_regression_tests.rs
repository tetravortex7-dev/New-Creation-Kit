use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_form_tests::{exec_revert_form, open_two_form_doc, two_form_esp_bytes};
use crate::{
    CancelControl, CatalogQuery, Command, Document, DocumentConfig, Error, IncomingQuery,
    OpenRequest, PendingChangesQuery, PluginInput,
};
use ck_edit::Change;
use std::mem::size_of;

#[test]
fn noop_and_failed_reverts_preserve_redo_selection_cursors_and_real_revert_clears_redo() {
    let (mut doc, rev0, _) = open_two_form_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let clean_flst = doc.find_form("mod.esp", 0x00000803).unwrap();
    let named_flst = doc.find_form("mod.esp", 0x00000804).unwrap();
    let flagged_flst = doc.find_form("mod.esp", 0x00000805).unwrap();
    let own_kywd = doc.find_form("mod.esp", 0x00000806).unwrap();
    let base_kywd = doc.find_form("base.esm", 0x00000801).unwrap();
    let base_flst = doc.find_form("base.esm", 0x00000820).unwrap();
    let light_kywd = doc.find_form("light.esl", 0x00000801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_a, 1, 2);
    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst_b, 0, 1);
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
            base_kywd,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor4 = doc
        .pending_changes(&rev4, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();

    let (noop_rev, noop_dirty, noop_cnt) = exec_revert_form(&mut doc, &rev4, clean_flst);
    assert_eq!(noop_rev.edit_sequence(), rev4.edit_sequence());
    assert!(noop_dirty && noop_cnt == 2);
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
            base_kywd,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor4),
        )
        .is_ok());
    assert!(doc
        .pending_changes(
            &rev4,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor4),
        )
        .is_ok());

    let (other_doc, other_rev, _) = open_two_form_doc(DocumentConfig::default(), false);
    let foreign_handle = other_doc.find_form("mod.esp", 0x00000801).unwrap();
    let foreign_rev = other_doc.revision_for_coordinates(1, 4);
    let foreign_sel = other_doc
        .resolve_selection_by_key(&other_rev, "mod.esp", 0x00000801)
        .unwrap();

    let cmd_failures = [
        (
            Command::RevertFormChanges {
                revision: rev3.clone(),
                form: flst_a,
            },
            "stale_rev",
        ),
        (
            Command::RevertFormChanges {
                revision: foreign_rev,
                form: flst_a,
            },
            "foreign_rev",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: foreign_handle,
            },
            "foreign_handle",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: base_kywd,
            },
            "override_base_kywd",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: base_flst,
            },
            "master_flst",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: light_kywd,
            },
            "light_kywd",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: named_flst,
            },
            "named_flst",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: flagged_flst,
            },
            "flagged_flst",
        ),
        (
            Command::RevertFormChanges {
                revision: rev4.clone(),
                form: own_kywd,
            },
            "own_kywd",
        ),
    ];
    for (cmd, label) in cmd_failures {
        let err = doc.execute(cmd).unwrap_err();
        match label {
            "stale_rev" | "foreign_rev" => assert!(matches!(err, Error::StaleRevision)),
            "foreign_handle" => assert!(matches!(err, Error::Edit(ck_edit::Error::UnknownForm))),
            "override_base_kywd" | "master_flst" | "light_kywd" => {
                assert!(matches!(
                    err,
                    Error::Edit(ck_edit::Error::NotActiveOwnDefinition)
                ))
            }
            "named_flst" | "flagged_flst" | "own_kywd" => {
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
    }

    assert!(matches!(
        doc.revert_form_changes_by_key(&rev4, "missing.esp", 0x00000801),
        Err(Error::FormNotFound)
    ));
    assert!(matches!(
        doc.revert_form_changes_by_key(&rev4, "light.esl", 0x00001000),
        Err(Error::FormNotFound)
    ));
    assert!(matches!(
        doc.revert_form_changes_by_key(&rev4, "", 0x00000801),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.revert_form_changes_by_key(&rev4, "mod.esp", 0),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.revert_form_changes_for_selection(&rev4, &foreign_sel),
        Err(Error::StaleHandle)
    ));
    assert_eq!(doc.revision().edit_sequence(), rev4.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
    assert!(doc
        .pending_changes(
            &rev4,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor4),
        )
        .is_ok());

    let (rev5, dirty5, cnt5) = exec_revert_form(&mut doc, &rev4, flst_a);
    assert!(!dirty5 && cnt5 == 0);
    assert_eq!(rev5.edit_sequence(), 5);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (3, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev5.clone(),
        }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));
}

#[test]
fn closed_readonly_cross_generation_and_revision_overflow() {
    let mut doc = Document::new(DocumentConfig::default());
    let closed_rev = doc.revision();
    let (sample_doc, _, _) = open_two_form_doc(DocumentConfig::default(), false);
    let sample_handle = sample_doc.find_form("mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: closed_rev.clone(),
            form: sample_handle,
        }),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.revert_form_changes_by_key(&closed_rev, "mod.esp", 0x00000801),
        Err(Error::NoDocument)
    ));

    let ro_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory("Mod.esp", two_form_esp_bytes(true), false),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let ro_flst = doc.find_form("mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: ro_open.revision.clone(),
            form: ro_flst,
        }),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));
    assert!(matches!(
        doc.revert_form_changes_by_key(&ro_open.revision, "mod.esp", 0x00000801),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));

    let active_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", two_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(active_open.generation, 2);
    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: active_open.revision.clone(),
            form: ro_flst,
        }),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));

    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let clean_flst = doc.find_form("mod.esp", 0x00000803).unwrap();
    let (r1, _, _) = exec_replace(&mut doc, &active_open.revision, flst_a, 0, 1);
    let (r2, _, _) = exec_replace(&mut doc, &r1, flst_b, 0, 1);
    let _ = exec_undo(&mut doc, &r2);
    doc.set_edit_sequence_for_test(u64::MAX);
    let rev_max = doc.revision();
    let sel_max = doc.select_form(&rev_max, "mod.esp", 0x00000801).unwrap();

    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: rev_max.clone(),
            form: flst_a,
        }),
        Err(Error::RevisionExhausted)
    ));
    assert_eq!(doc.revision().edit_sequence(), u64::MAX);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(doc.changes().len(), 1);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );

    let (noop_max, noop_dirty, noop_cnt) = exec_revert_form(&mut doc, &rev_max, clean_flst);
    assert_eq!(noop_max.edit_sequence(), u64::MAX);
    assert!(noop_dirty && noop_cnt == 1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );
}

#[test]
fn budget_failure_no_partial_state_and_cumulative_recovery() {
    let (mut doc, rev0, _) = open_two_form_doc(DocumentConfig::default(), false);
    let two_slot_budget = 2 * size_of::<Change>();
    doc.set_group_history_budget_for_test(two_slot_budget);

    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let clean_flst = doc.find_form("mod.esp", 0x00000803).unwrap();

    let (r1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (r2, _, _) = exec_replace(&mut doc, &r1, flst_a, 1, 2);
    let (r3, _, _) = exec_replace(&mut doc, &r2, flst_a, 2, 3);
    let (r4, _, _) = exec_replace(&mut doc, &r3, flst_b, 0, 1);
    let (r5, _, _) = exec_replace(&mut doc, &r4, flst_b, 1, 2);
    let (r6, _, _) = exec_replace(&mut doc, &r5, clean_flst, 0, 1);
    let (r7, _, _) = exec_undo(&mut doc, &r6);
    let sel7 = doc.select_form(&r7, "mod.esp", 0x00000801).unwrap();
    let chg_cursor7 = doc
        .pending_changes(&r7, &PendingChangesQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: r7.clone(),
            form: flst_a,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        })) if requested_bytes == 3 * size_of::<Change>() && budget_bytes == two_slot_budget
    ));
    assert_eq!(doc.revision().edit_sequence(), r7.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (5, 1));
    assert_eq!(doc.changes().len(), 5);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x810, 0x802, 0x820, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x810, 0x810]);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel7.handle()
    );
    assert!(doc
        .pending_changes(
            &r7,
            &PendingChangesQuery::new().with_page_size(2),
            Some(&chg_cursor7),
        )
        .is_ok());

    let (r8, dirty8, cnt8) = exec_revert_form(&mut doc, &r7, flst_b);
    assert!(dirty8 && cnt8 == 3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 0));
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x820, 0x801, 0x810]);

    let (r9, _, _) = exec_replace(&mut doc, &r8, flst_b, 0, 1);
    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: r9.clone(),
            form: flst_b,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        })) if requested_bytes == 3 * size_of::<Change>() && budget_bytes == two_slot_budget
    ));
    assert_eq!(doc.revision().edit_sequence(), r9.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (7, 0));
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x810]);

    let (r10, _, _) = exec_undo(&mut doc, &r9);
    let (r11, _, _) = exec_undo(&mut doc, &r10);
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x810, 0x810]);
    let (r12, dirty12, cnt12) = exec_revert_form(&mut doc, &r11, flst_b);
    assert!(dirty12 && cnt12 == 3);
    assert_eq!(r12.edit_sequence(), 12);
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x820, 0x801, 0x810]);
}

#[test]
fn bounded_history_limits_zero_one_two_and_logical_step_count() {
    let mut cfg0 = DocumentConfig::default();
    cfg0.history_limit = 0;
    let (mut doc0, r0, _) = open_two_form_doc(cfg0, false);
    let f0 = doc0.find_form("mod.esp", 0x00000801).unwrap();
    let master0 = doc0.find_form("base.esm", 0x00000801).unwrap();
    let (noop0, dirty0, cnt0) = exec_revert_form(&mut doc0, &r0, f0);
    assert_eq!(noop0.edit_sequence(), 0);
    assert!(!dirty0 && cnt0 == 0);
    assert_eq!((doc0.undo_depth(), doc0.redo_depth()), (0, 0));
    assert!(matches!(
        doc0.execute(Command::RevertFormChanges {
            revision: r0,
            form: master0,
        }),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    let mut cfg1 = DocumentConfig::default();
    cfg1.history_limit = 1;
    let (mut doc1, r0, _) = open_two_form_doc(cfg1, false);
    let f1 = doc1.find_form("mod.esp", 0x00000801).unwrap();
    let (r1, _, _) = exec_replace(&mut doc1, &r0, f1, 0, 1);
    let sel1 = doc1.select_form(&r1, "mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc1.execute(Command::RevertFormChanges {
            revision: r1.clone(),
            form: f1,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert_eq!(doc1.changes().len(), 1);
    assert_eq!(
        doc1.current_selection().unwrap().unwrap().handle(),
        sel1.handle()
    );
    let (r2, _, _) = exec_undo(&mut doc1, &r1);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    let (noop1, _, _) = exec_revert_form(&mut doc1, &r2, f1);
    assert_eq!(noop1.edit_sequence(), r2.edit_sequence());
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    let (r3, dirty3, cnt3) = exec_redo(&mut doc1, &r2);
    assert!(dirty3 && cnt3 == 1);
    assert_eq!(r3.edit_sequence(), 3);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));

    let mut cfg2 = DocumentConfig::default();
    cfg2.history_limit = 2;
    let (mut doc2, b0, _) = open_two_form_doc(cfg2, false);
    let f2 = doc2.find_form("mod.esp", 0x00000801).unwrap();
    let (b1, _, _) = exec_replace(&mut doc2, &b0, f2, 0, 1);
    let (b2, _, _) = exec_replace(&mut doc2, &b1, f2, 1, 2);
    assert!(matches!(
        doc2.execute(Command::RevertFormChanges {
            revision: b2.clone(),
            form: f2,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    assert_eq!(doc2.changes().len(), 2);
    let (b3, _, _) = exec_undo(&mut doc2, &b2);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (1, 1));
    let (b4, dirty4, cnt4) = exec_revert_form(&mut doc2, &b3, f2);
    assert!(!dirty4 && cnt4 == 0);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert!(doc2.undo_depth() + doc2.redo_depth() <= 2);
    let (b5, dirty5, cnt5) = exec_undo(&mut doc2, &b4);
    assert!(dirty5 && cnt5 == 1);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (1, 1));
    let (b6, dirty6, cnt6) = exec_redo(&mut doc2, &b5);
    assert!(!dirty6 && cnt6 == 0);
    assert_eq!(b6.edit_sequence(), 6);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));

    let mut cfg3 = DocumentConfig::default();
    cfg3.history_limit = 3;
    let (mut doc3, c0, _) = open_two_form_doc(cfg3, false);
    let f3 = doc3.find_form("mod.esp", 0x00000801).unwrap();
    let (c1, _, _) = exec_replace(&mut doc3, &c0, f3, 0, 1);
    let (c2, _, _) = exec_replace(&mut doc3, &c1, f3, 1, 2);
    let (c3, dirty3, cnt3) = exec_revert_form(&mut doc3, &c2, f3);
    assert!(!dirty3 && cnt3 == 0);
    assert_eq!((doc3.undo_depth(), doc3.redo_depth()), (3, 0));
    let (c4, dirty4, cnt4) = exec_undo(&mut doc3, &c3);
    assert!(dirty4 && cnt4 == 2);
    assert_eq!((doc3.undo_depth(), doc3.redo_depth()), (2, 1));
    let (c5, dirty5, cnt5) = exec_redo(&mut doc3, &c4);
    assert!(!dirty5 && cnt5 == 0);
    assert_eq!(c5.edit_sequence(), 5);
    assert_eq!((doc3.undo_depth(), doc3.redo_depth()), (3, 0));
}
