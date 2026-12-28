use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::move_slot_tests::{exec_move, move_fixture_esp_bytes, open_move_doc};
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_all_tests::exec_revert_all;
use crate::revert_form_tests::exec_revert_form;
use crate::swap_slots_tests::exec_swap;
use crate::{
    revert_all_group_history_entry_bytes, CancelControl, CatalogQuery, Command, Document,
    DocumentConfig, Error, IncomingQuery, OpenRequest, PendingChangesQuery, PluginInput, SlotRange,
    MOVE_GROUP_HISTORY_SLOT_BYTES, SWAP_GROUP_HISTORY_ENTRY_BYTES,
};
use ck_edit::Change;
use std::mem::size_of;

#[test]
fn noop_and_failed_revert_all_preserve_redo_selection_cursors_and_real_clears_redo() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();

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
    assert!(!chg_page4.exhausted);
    let chg_cursor4 = chg_page4.next_cursor.unwrap();

    let (other_doc, _, _) = open_move_doc(DocumentConfig::default(), false);
    let foreign_rev = other_doc.revision_for_coordinates(1, 4);

    for bad_rev in [rev3.clone(), foreign_rev] {
        assert!(matches!(
            doc.revert_all_changes(&bad_rev).unwrap_err(),
            Error::StaleRevision
        ));
        assert_eq!(doc.revision().edit_sequence(), rev4.edit_sequence());
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
        assert_eq!(doc.changes().len(), 2);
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

    doc.set_has_usage_for_test(true);
    assert!(matches!(
        doc.revert_all_changes(&rev4).unwrap_err(),
        Error::Edit(ck_edit::Error::UsageNotRebuildable)
    ));
    assert_eq!(doc.revision().edit_sequence(), rev4.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
    assert_eq!(doc.changes().len(), 2);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel4.handle()
    );
    doc.set_has_usage_for_test(false);

    let (rev5, _, _) = exec_undo(&mut doc, &rev4);
    let (rev6, dirty6, cnt6) = exec_undo(&mut doc, &rev5);
    assert!(!dirty6 && cnt6 == 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 3));

    let sel6 = doc.select_form(&rev6, "mod.esp", 0x00000802).unwrap();
    let cat_cursor6 = doc
        .catalog_page(&rev6, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor6 = doc
        .incoming_references(
            &rev6,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();

    let (noop_rev, noop_dirty, noop_cnt) = exec_revert_all(&mut doc, &rev6);
    assert_eq!(noop_rev.edit_sequence(), rev6.edit_sequence());
    assert!(!noop_dirty && noop_cnt == 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 3));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel6.handle()
    );
    assert!(doc
        .catalog_page(
            &rev6,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor6),
        )
        .is_ok());
    assert!(doc
        .incoming_references(
            &rev6,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor6),
        )
        .is_ok());

    let (rev7, _, _) = exec_redo(&mut doc, &rev6);
    let (rev8, dirty8, cnt8) = exec_redo(&mut doc, &rev7);
    assert!(dirty8 && cnt8 == 2);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));

    let sel8 = doc.select_form(&rev8, "mod.esp", 0x00000801).unwrap();
    let cat_cursor8 = doc
        .catalog_page(&rev8, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor8 = doc
        .incoming_references(
            &rev8,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor8 = doc
        .pending_changes(&rev8, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();

    let (rev9, dirty9, cnt9) = exec_revert_all(&mut doc, &rev8);
    assert!(!dirty9 && cnt9 == 0);
    assert_eq!(rev9.edit_sequence(), 9);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (3, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(
            &rev9,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor8),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.incoming_references(
            &rev9,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor8),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.pending_changes(
            &rev9,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor8),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.inspect_selection(&rev9, &sel8, SlotRange::default())
            .unwrap_err(),
        Error::StaleHandle
    ));
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev9.clone(),
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoHistory)
    ));
}

#[test]
fn closed_readonly_and_revision_exhaustion() {
    let mut doc = Document::new(DocumentConfig::default());
    let closed_rev = doc.revision();
    assert!(matches!(
        doc.execute(Command::RevertAllChanges {
            revision: closed_rev.clone(),
        })
        .unwrap_err(),
        Error::NoDocument
    ));
    assert!(matches!(
        doc.revert_all_changes(&closed_rev).unwrap_err(),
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
    let ro_sel = doc
        .select_form(&ro_open.revision, "mod.esp", 0x00000801)
        .unwrap();
    assert!(matches!(
        doc.execute(Command::RevertAllChanges {
            revision: ro_open.revision.clone(),
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));
    assert!(matches!(
        doc.revert_all_changes(&ro_open.revision).unwrap_err(),
        Error::Edit(ck_edit::Error::NoActiveFile)
    ));
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        ro_sel.handle()
    );

    let active_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", move_fixture_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let (r1, _, _) = exec_replace(&mut doc, &active_open.revision, flst_a, 0, 1);
    let (r2, _, _) = exec_replace(&mut doc, &r1, flst_b, 0, 1);
    let _ = exec_undo(&mut doc, &r2);

    doc.set_edit_sequence_for_test(u64::MAX);
    let rev_max = doc.revision();
    let sel_max = doc.select_form(&rev_max, "mod.esp", 0x00000801).unwrap();
    let chg_before = doc.changes().to_vec();
    assert!(matches!(
        doc.revert_all_changes(&rev_max).unwrap_err(),
        Error::RevisionExhausted
    ));
    assert_eq!(doc.revision().edit_sequence(), u64::MAX);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(doc.changes(), chg_before.as_slice());
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );

    doc.set_edit_sequence_for_test(10);
    let r10 = doc.revision();
    let _ = exec_undo(&mut doc, &r10);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 2));
    doc.set_edit_sequence_for_test(u64::MAX);
    let rev_max_clean = doc.revision();
    let sel_max_clean = doc
        .select_form(&rev_max_clean, "mod.esp", 0x00000801)
        .unwrap();
    let (noop_max, noop_dirty, noop_cnt) = exec_revert_all(&mut doc, &rev_max_clean);
    assert_eq!(noop_max.edit_sequence(), u64::MAX);
    assert!(!noop_dirty && noop_cnt == 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 2));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max_clean.handle()
    );
}

#[test]
fn group_budget_fast_path_cumulative_mixed_and_history_limits_0_1_2_3() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();

    let (r1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (r2, _, _) = exec_replace(&mut doc, &r1, flst_b, 0, 1);
    let sel2 = doc.select_form(&r2, "mod.esp", 0x00000801).unwrap();
    let chg_cursor2 = doc
        .pending_changes(&r2, &PendingChangesQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();

    let need2 = revert_all_group_history_entry_bytes(2).unwrap();
    doc.set_group_history_budget_for_test(need2 - 1);
    assert!(matches!(
        doc.revert_all_changes(&r2).unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == need2 && budget_bytes == need2 - 1
    ));
    assert_eq!(doc.revision().edit_sequence(), r2.edit_sequence());
    assert_eq!(doc.changes().len(), 2);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel2.handle()
    );
    assert!(doc
        .pending_changes(
            &r2,
            &PendingChangesQuery::new().with_page_size(1),
            Some(&chg_cursor2),
        )
        .is_ok());

    let (mut mix_doc, m0, _) = open_move_doc(DocumentConfig::default(), false);
    let ma = mix_doc.find_form("mod.esp", 0x00000801).unwrap();
    let mb = mix_doc.find_form("mod.esp", 0x00000802).unwrap();
    let md = mix_doc.find_form("mod.esp", 0x00000803).unwrap();
    let move3 = 3 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let revert_form1 = size_of::<Change>();
    let revert_all5 = revert_all_group_history_entry_bytes(5).unwrap();
    let cumulative_needed = SWAP_GROUP_HISTORY_ENTRY_BYTES + move3 + revert_form1 + revert_all5;
    mix_doc.set_group_history_budget_for_test(cumulative_needed - 1);

    let (m1, _, _) = exec_swap(&mut mix_doc, &m0, ma, 0, 3);
    let (m2, _, _) = exec_move(&mut mix_doc, &m1, mb, 0, 2);
    let (m3, _, _) = exec_replace(&mut mix_doc, &m2, md, 0, 2);
    let (m4, _, _) = exec_revert_form(&mut mix_doc, &m3, md);
    assert_eq!(mix_doc.changes().len(), 5);
    let m_sel = mix_doc.select_form(&m4, "mod.esp", 0x00000801).unwrap();
    let m_chg_cursor = mix_doc
        .pending_changes(&m4, &PendingChangesQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        mix_doc.revert_all_changes(&m4).unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == cumulative_needed && budget_bytes == cumulative_needed - 1
    ));
    assert_eq!(mix_doc.revision().edit_sequence(), m4.edit_sequence());
    assert_eq!(mix_doc.changes().len(), 5);
    assert_eq!(
        mix_doc.current_selection().unwrap().unwrap().handle(),
        m_sel.handle()
    );
    assert!(mix_doc
        .pending_changes(
            &m4,
            &PendingChangesQuery::new().with_page_size(2),
            Some(&m_chg_cursor),
        )
        .is_ok());

    let (m5, _, _) = exec_undo(&mut mix_doc, &m4);
    let (m6, d6, c6) = exec_undo(&mut mix_doc, &m5);
    assert!(d6 && c6 == 5);
    let (m7, d7, c7) = exec_revert_all(&mut mix_doc, &m6);
    assert!(!d7 && c7 == 0);
    assert_eq!(m7.edit_sequence(), 7);
    let (m8, d8, c8) = exec_undo(&mut mix_doc, &m7);
    assert!(d8 && c8 == 5);
    assert_eq!(slot_raws(&mut mix_doc, mb), vec![0x801, 0x810, 0x820]);
    let (m9, d9, c9) = exec_redo(&mut mix_doc, &m8);
    assert!(!d9 && c9 == 0);
    assert_eq!(m9.edit_sequence(), 9);

    mix_doc.set_group_history_budget_for_test(cumulative_needed);
    let (m10, _, _) = exec_undo(&mut mix_doc, &m9);
    let (m11, _, _) = exec_replace(&mut mix_doc, &m10, md, 0, 2);
    let (m12, _, _) = exec_revert_form(&mut mix_doc, &m11, md);
    let (m13, d13, c13) = exec_revert_all(&mut mix_doc, &m12);
    assert!(!d13 && c13 == 0);
    assert_eq!(m13.edit_sequence(), 13);

    let mut cfg0 = DocumentConfig::default();
    cfg0.history_limit = 0;
    let (mut doc0, z0, _) = open_move_doc(cfg0, false);
    let (zn, zd, zc) = exec_revert_all(&mut doc0, &z0);
    assert_eq!(zn.edit_sequence(), 0);
    assert!(!zd && zc == 0);
    assert_eq!((doc0.undo_depth(), doc0.redo_depth()), (0, 0));

    let mut cfg1 = DocumentConfig::default();
    cfg1.history_limit = 1;
    let (mut doc1, o0, _) = open_move_doc(cfg1, false);
    let f1 = doc1.find_form("mod.esp", 0x00000801).unwrap();
    let (o1, _, _) = exec_replace(&mut doc1, &o0, f1, 0, 1);
    let sel1 = doc1.select_form(&o1, "mod.esp", 0x00000801).unwrap();
    assert!(matches!(
        doc1.revert_all_changes(&o1).unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryLimit)
    ));
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert_eq!(doc1.changes().len(), 1);
    assert_eq!(
        doc1.current_selection().unwrap().unwrap().handle(),
        sel1.handle()
    );
    let (o2, _, _) = exec_undo(&mut doc1, &o1);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    let (o2_noop, _, _) = exec_revert_all(&mut doc1, &o2);
    assert_eq!(o2_noop.edit_sequence(), o2.edit_sequence());
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    let (o3, od3, oc3) = exec_redo(&mut doc1, &o2);
    assert!(od3 && oc3 == 1);
    assert_eq!(o3.edit_sequence(), 3);

    let mut cfg2 = DocumentConfig::default();
    cfg2.history_limit = 2;
    let (mut doc2, b0, _) = open_move_doc(cfg2, false);
    let f2a = doc2.find_form("mod.esp", 0x00000801).unwrap();
    let f2b = doc2.find_form("mod.esp", 0x00000802).unwrap();
    let (b1, _, _) = exec_replace(&mut doc2, &b0, f2a, 0, 1);
    let (b2, _, _) = exec_replace(&mut doc2, &b1, f2b, 0, 1);
    assert!(matches!(
        doc2.revert_all_changes(&b2).unwrap_err(),
        Error::Edit(ck_edit::Error::HistoryLimit)
    ));
    let (b3, _, _) = exec_undo(&mut doc2, &b2);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (1, 1));
    let (b4, bd4, bc4) = exec_revert_all(&mut doc2, &b3);
    assert!(!bd4 && bc4 == 0);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert!(doc2.undo_depth() + doc2.redo_depth() <= 2);
    let (b5, bd5, bc5) = exec_undo(&mut doc2, &b4);
    assert!(bd5 && bc5 == 1);
    let (b6, bd6, bc6) = exec_redo(&mut doc2, &b5);
    assert!(!bd6 && bc6 == 0);
    assert_eq!(b6.edit_sequence(), 6);

    let mut cfg3 = DocumentConfig::default();
    cfg3.history_limit = 3;
    let (mut doc3, c0, _) = open_move_doc(cfg3, false);
    let f3a = doc3.find_form("mod.esp", 0x00000801).unwrap();
    let f3b = doc3.find_form("mod.esp", 0x00000802).unwrap();
    let (c1, _, _) = exec_replace(&mut doc3, &c0, f3a, 0, 1);
    let (c2, _, _) = exec_replace(&mut doc3, &c1, f3b, 0, 1);
    let (c3, cd3, cc3) = exec_revert_all(&mut doc3, &c2);
    assert!(!cd3 && cc3 == 0);
    assert_eq!((doc3.undo_depth(), doc3.redo_depth()), (3, 0));
    let (c4, cd4, cc4) = exec_undo(&mut doc3, &c3);
    assert!(cd4 && cc4 == 2);
    let (c5, cd5, cc5) = exec_redo(&mut doc3, &c4);
    assert!(!cd5 && cc5 == 0);
    assert_eq!(c5.edit_sequence(), 5);
}
