use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_form_tests::exec_revert_form;
use crate::swap_slots_tests::{exec_swap, open_swap_doc, swap_fixture_esp_bytes};
use crate::{
    CancelControl, CatalogQuery, Command, Document, DocumentConfig, Error, IncomingQuery,
    OpenRequest, PendingChangesQuery, PluginInput, SlotRange, SWAP_GROUP_HISTORY_ENTRY_BYTES,
};
use ck_edit::Change;
use std::mem::size_of;

#[test]
fn noop_and_failed_swaps_preserve_redo_selection_cursors_and_real_swap_invalidates() {
    let (mut doc, rev0, _) = open_swap_doc(DocumentConfig::default(), true);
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
    let (rev3, _, _) = exec_undo(&mut doc, &rev2);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert!(doc.is_dirty());
    assert_eq!(doc.changes().len(), 1);

    let sel3 = doc.select_form(&rev3, "mod.esp", 0x00000801).unwrap();
    let cat_cursor3 = doc
        .catalog_page(&rev3, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor3 = doc
        .incoming_references(
            &rev3,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor3 = doc
        .pending_changes(&rev3, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap();
    assert_eq!(chg_cursor3.changes.len(), 1);

    for (form, index_a, index_b) in [
        (flst_a, 0, 0),
        (flst_a, 0, 1),
        (flst_dup, 0, 1),
        (single, 0, 0),
    ] {
        let (nr, nd, nc) = exec_swap(&mut doc, &rev3, form, index_a, index_b);
        assert_eq!(nr.edit_sequence(), rev3.edit_sequence());
        assert!(nd && nc == 1);
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel3.handle()
        );
        assert!(doc
            .catalog_page(
                &rev3,
                &CatalogQuery::new().with_page_size(2),
                Some(&cat_cursor3),
            )
            .is_ok());
        assert!(doc
            .incoming_references(
                &rev3,
                base_k1,
                &IncomingQuery::new().with_page_size(1),
                Some(&inc_cursor3),
            )
            .is_ok());
    }

    let (other_doc, other_rev, _) = open_swap_doc(DocumentConfig::default(), false);
    let foreign_handle = other_doc.find_form("mod.esp", 0x00000801).unwrap();
    let foreign_rev = other_doc.revision_for_coordinates(1, 3);
    let foreign_sel = other_doc
        .resolve_selection_by_key(&other_rev, "mod.esp", 0x00000801)
        .unwrap();

    let failures = [
        (
            Command::SwapListSlots {
                revision: rev2.clone(),
                form: flst_a,
                index_a: 0,
                index_b: 2,
            },
            "stale_rev",
        ),
        (
            Command::SwapListSlots {
                revision: foreign_rev,
                form: flst_a,
                index_a: 0,
                index_b: 2,
            },
            "foreign_rev",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: foreign_handle,
                index_a: 0,
                index_b: 1,
            },
            "foreign_handle",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: flst_a,
                index_a: 4,
                index_b: 0,
            },
            "no_slot",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: flst_a,
                index_a: 0,
                index_b: 4,
            },
            "no_slot",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: empty,
                index_a: 0,
                index_b: 0,
            },
            "no_slot",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: single,
                index_a: 0,
                index_b: 1,
            },
            "no_slot",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: base_k1,
                index_a: 0,
                index_b: 0,
            },
            "not_active_own",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: base_flst,
                index_a: 0,
                index_b: 1,
            },
            "not_active_own",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: light_k1,
                index_a: 0,
                index_b: 0,
            },
            "not_active_own",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: named,
                index_a: 0,
                index_b: 0,
            },
            "incomplete_schema",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: flagged,
                index_a: 0,
                index_b: 1,
            },
            "incomplete_schema",
        ),
        (
            Command::SwapListSlots {
                revision: rev3.clone(),
                form: own_kywd,
                index_a: 0,
                index_b: 0,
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
        assert_eq!(doc.revision().edit_sequence(), rev3.edit_sequence());
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
        assert_eq!(doc.changes().len(), 1);
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel3.handle()
        );
    }

    assert!(matches!(
        doc.swap_list_slots_by_key(&rev3, "missing.esp", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::FormNotFound
    ));
    assert!(matches!(
        doc.swap_list_slots_by_key(&rev3, "", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::InvalidSelection(_)
    ));
    assert!(matches!(
        doc.swap_list_slots_by_key(&rev3, "mod.esp", 0, 0, 1)
            .unwrap_err(),
        Error::InvalidSelection(_)
    ));
    assert!(matches!(
        doc.swap_list_slots_for_selection(&rev3, &foreign_sel, 0, 1)
            .unwrap_err(),
        Error::StaleHandle
    ));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));

    let (rev4, dirty4, cnt4) = exec_swap(&mut doc, &rev3, flst_a, 0, 2);
    assert!(dirty4 && cnt4 == 2);
    assert_eq!(rev4.edit_sequence(), 4);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(
            &rev4,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor3),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.incoming_references(
            &rev4,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor3),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.inspect_selection(&rev4, &sel3, SlotRange::default())
            .unwrap_err(),
        Error::StaleHandle
    ));
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev4.clone(),
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoHistory)
    ));
}

#[test]
fn closed_readonly_cross_generation_and_revision_exhaustion() {
    let mut doc = Document::new(DocumentConfig::default());
    let closed_rev = doc.revision();
    let (sample_doc, _, _) = open_swap_doc(DocumentConfig::default(), false);
    let sample_handle = sample_doc.find_form("mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::SwapListSlots {
            revision: closed_rev.clone(),
            form: sample_handle,
            index_a: 0,
            index_b: 1,
        })
        .unwrap_err(),
        Error::NoDocument
    ));
    assert!(matches!(
        doc.swap_list_slots_by_key(&closed_rev, "mod.esp", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::NoDocument
    ));

    let ro_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory("Mod.esp", swap_fixture_esp_bytes(true), false),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let ro_flst = doc.find_form("mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::SwapListSlots {
            revision: ro_open.revision.clone(),
            form: ro_flst,
            index_a: 0,
            index_b: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));
    assert!(matches!(
        doc.execute(Command::SwapListSlots {
            revision: ro_open.revision.clone(),
            form: ro_flst,
            index_a: 0,
            index_b: 0,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));
    assert!(matches!(
        doc.swap_list_slots_by_key(&ro_open.revision, "mod.esp", 0x00000801, 0, 1)
            .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));

    let active_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", swap_fixture_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(active_open.generation, 2);
    assert!(matches!(
        doc.execute(Command::SwapListSlots {
            revision: active_open.revision.clone(),
            form: ro_flst,
            index_a: 0,
            index_b: 1,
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
        doc.execute(Command::SwapListSlots {
            revision: rev_max.clone(),
            form: flst_a,
            index_a: 0,
            index_b: 2,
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

    let (noop_max, nd, nc) = exec_swap(&mut doc, &rev_max, flst_a, 0, 0);
    assert_eq!(noop_max.edit_sequence(), u64::MAX);
    assert!(nd && nc == 1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );
}

#[test]
fn grouped_budget_limits_and_cumulative_interplay_with_revert_form() {
    let (mut doc, rev0, _) = open_swap_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();

    assert!(SWAP_GROUP_HISTORY_ENTRY_BYTES > 2 * size_of::<Change>());
    let two_changes = 2 * size_of::<Change>();
    let swap_plus_one = SWAP_GROUP_HISTORY_ENTRY_BYTES + size_of::<Change>();
    doc.set_group_history_budget_for_test(two_changes);
    let sel0 = doc.select_form(&rev0, "mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc.execute(Command::SwapListSlots {
            revision: rev0.clone(),
            form: flst_a,
            index_a: 0,
            index_b: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == SWAP_GROUP_HISTORY_ENTRY_BYTES && budget_bytes == two_changes
    ));
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert!(!doc.is_dirty());
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel0.handle()
    );

    doc.set_group_history_budget_for_test(swap_plus_one);
    let (r1, d1, c1) = exec_swap(&mut doc, &rev0, flst_a, 0, 1);
    assert!(d1 && c1 == 2);
    let (r2, _, _) = exec_replace(&mut doc, &r1, flst_b, 0, 1);
    let (r3, _, _) = exec_undo(&mut doc, &r2);
    let sel3 = doc.select_form(&r3, "mod.esp", 0x00000801).unwrap();

    assert!(matches!(
        doc.execute(Command::SwapListSlots {
            revision: r3.clone(),
            form: flst_b,
            index_a: 0,
            index_b: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == 2 * SWAP_GROUP_HISTORY_ENTRY_BYTES
            && budget_bytes == swap_plus_one
    ));
    assert!(matches!(
        doc.execute(Command::RevertFormChanges {
            revision: r3.clone(),
            form: flst_a,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == SWAP_GROUP_HISTORY_ENTRY_BYTES + 2 * size_of::<Change>()
            && budget_bytes == swap_plus_one
    ));
    assert_eq!(doc.revision().edit_sequence(), r3.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(doc.changes().len(), 2);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel3.handle()
    );

    let (r4, _, _) = exec_redo(&mut doc, &r3);
    let (r5, d5, c5) = exec_revert_form(&mut doc, &r4, flst_b);
    assert!(d5 && c5 == 2);
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x820, 0x801, 0x810]);
    let (r6, _, _) = exec_undo(&mut doc, &r5);
    let (r7, _, _) = exec_undo(&mut doc, &r6);
    let (r8, d8, c8) = exec_undo(&mut doc, &r7);
    assert!(!d8 && c8 == 0);
    let (r9, d9, c9) = exec_swap(&mut doc, &r8, flst_b, 0, 2);
    assert!(d9 && c9 == 2);
    assert_eq!(r9.edit_sequence(), 9);
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x810, 0x801, 0x820]);

    let mut cfg0 = DocumentConfig::default();
    cfg0.history_limit = 0;
    let (mut doc0, z0, _) = open_swap_doc(cfg0, false);
    let f0 = doc0.find_form("mod.esp", 0x00000801).unwrap();
    let (zn, _, _) = exec_swap(&mut doc0, &z0, f0, 0, 0);
    assert_eq!(zn.edit_sequence(), 0);
    assert!(matches!(
        doc0.execute(Command::SwapListSlots {
            revision: z0,
            form: f0,
            index_a: 0,
            index_b: 1,
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryLimit)
    ));

    let mut cfg2 = DocumentConfig::default();
    cfg2.history_limit = 2;
    let (mut doc2, b0, _) = open_swap_doc(cfg2, false);
    let f2 = doc2.find_form("mod.esp", 0x00000801).unwrap();
    let (b1, _, _) = exec_swap(&mut doc2, &b0, f2, 0, 1);
    let (b2, _, _) = exec_swap(&mut doc2, &b1, f2, 2, 3);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert!(matches!(
        doc2.execute(Command::SwapListSlots {
            revision: b2.clone(),
            form: f2,
            index_a: 0,
            index_b: 2,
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
    assert!(d5 && c5 == 2);
    let (b6, d6, c6) = exec_redo(&mut doc2, &b5);
    assert!(!d6 && c6 == 0);
    assert_eq!(b6.edit_sequence(), 6);
}

#[test]
fn pending_changes_cursor_survives_swap_noop_and_is_stale_after_real_swap() {
    let (mut doc, rev0, _) = open_swap_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let flst_dup = doc.find_form("mod.esp", 0x00000803).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_b, 0, 1);
    assert_eq!(doc.changes().len(), 2);

    let page = doc
        .pending_changes(&rev2, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap();
    assert_eq!(page.changes.len(), 1);
    assert!(!page.exhausted);
    let cursor = page.next_cursor.unwrap();

    for (form, index_a, index_b) in [(flst_a, 0, 0), (flst_a, 0, 1), (flst_dup, 0, 1)] {
        let (nr, nd, nc) = exec_swap(&mut doc, &rev2, form, index_a, index_b);
        assert_eq!(nr.edit_sequence(), rev2.edit_sequence());
        assert!(nd && nc == 2);
        let page2 = doc
            .pending_changes(
                &rev2,
                &PendingChangesQuery::new().with_page_size(1),
                Some(&cursor),
            )
            .unwrap();
        assert_eq!(page2.changes.len(), 1);
        assert!(page2.exhausted);
    }

    let (rev3, dirty3, cnt3) = exec_swap(&mut doc, &rev2, flst_a, 0, 2);
    assert!(dirty3 && cnt3 == 3);
    assert_eq!(rev3.edit_sequence(), 3);
    assert!(matches!(
        doc.pending_changes(
            &rev3,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&cursor),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
}
