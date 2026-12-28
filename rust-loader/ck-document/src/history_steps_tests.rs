use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::incoming_tests::collect_all_incoming;
use crate::move_slot_tests::{exec_move, move_fixture_esp_bytes, open_move_doc};
use crate::pending_changes_tests::collect_all_pending_changes;
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_all_tests::exec_revert_all;
use crate::revert_form_tests::exec_revert_form;
use crate::swap_slots_tests::exec_swap;
use crate::{
    CancelControl, CatalogQuery, Command, CommandOutput, Document, DocumentConfig,
    DocumentRevision, Error, FormHandle, HistoryStepReport, IncomingQuery, InspectorProjection,
    OpenRequest, PendingChangesQuery, SaveAsRequest, SlotRange,
};
use ck_edit::Change;
use ck_session::Slot;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static STEPS_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = STEPS_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "history-steps-doc-{label}-{}-{seq}",
                std::process::id()
            ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(crate) fn exec_undo_steps(
    doc: &mut Document,
    revision: &DocumentRevision,
    steps: usize,
) -> HistoryStepReport {
    let CommandOutput::HistoryStepped(report) = doc
        .execute(Command::UndoSteps {
            revision: revision.clone(),
            steps,
        })
        .unwrap()
    else {
        panic!("expected HistoryStepped");
    };
    report
}

pub(crate) fn exec_redo_steps(
    doc: &mut Document,
    revision: &DocumentRevision,
    steps: usize,
) -> HistoryStepReport {
    let CommandOutput::HistoryStepped(report) = doc
        .execute(Command::RedoSteps {
            revision: revision.clone(),
            steps,
        })
        .unwrap()
    else {
        panic!("expected HistoryStepped");
    };
    report
}

struct Snapshot {
    changes: Vec<Change>,
    slots_a: Vec<Slot>,
    slots_b: Vec<Slot>,
    slots_dup: Vec<Slot>,
}

fn capture_snapshot(
    doc: &mut Document,
    flst_a: FormHandle,
    flst_b: FormHandle,
    flst_dup: FormHandle,
) -> Snapshot {
    Snapshot {
        changes: doc.changes().to_vec(),
        slots_a: doc.projected_slots(flst_a).unwrap(),
        slots_b: doc.projected_slots(flst_b).unwrap(),
        slots_dup: doc.projected_slots(flst_dup).unwrap(),
    }
}

fn assert_snapshot(
    doc: &mut Document,
    flst_a: FormHandle,
    flst_b: FormHandle,
    flst_dup: FormHandle,
    expected: &Snapshot,
) {
    assert_eq!(doc.changes(), expected.changes.as_slice());
    assert_eq!(doc.projected_slots(flst_a).unwrap(), expected.slots_a);
    assert_eq!(doc.projected_slots(flst_b).unwrap(), expected.slots_b);
    assert_eq!(doc.projected_slots(flst_dup).unwrap(), expected.slots_dup);
}

fn assert_incoming_matches_oracle(doc: &mut Document, targets: &[FormHandle]) {
    for &target in targets {
        let oracle = doc.projected_incoming(target).unwrap();
        let (refs, _, _) =
            collect_all_incoming(doc, target, &IncomingQuery::new().with_page_size(2));
        let paged: Vec<(FormHandle, usize)> = refs
            .iter()
            .map(|r| (r.source_handle, r.slot_index))
            .collect();
        assert_eq!(paged, oracle);
    }
}

#[test]
fn multi_step_undo_and_redo_steps_one_partial_and_exact_depth_with_mixed_grouped_history() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let flst_dup = doc.find_form("mod.esp", 0x00000803).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let base_g1 = doc.find_form("base.esm", 0x00000810).unwrap();
    let base_f1 = doc.find_form("base.esm", 0x00000820).unwrap();
    let light_k1 = doc.find_form("light.esl", 0x00000801).unwrap();
    let own_kywd = doc.find_form("mod.esp", 0x00000809).unwrap();
    let targets = [base_k1, base_g1, base_f1, light_k1, own_kywd];

    let snap0 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 2);
    let snap1 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev2, _, _) = exec_move(&mut doc, &rev1, flst_a, 0, 3);
    let snap2 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev3, _, _) = exec_swap(&mut doc, &rev2, flst_b, 0, 2);
    let snap3 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev4, _, _) = exec_move(&mut doc, &rev3, flst_dup, 0, 2);
    let snap4 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev5, _, _) = exec_revert_form(&mut doc, &rev4, flst_dup);
    let snap5 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev6, _, _) = exec_swap(&mut doc, &rev5, flst_dup, 1, 2);
    let snap6 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);
    let (rev7, dirty7, cnt7) = exec_revert_all(&mut doc, &rev6);
    let snap7 = capture_snapshot(&mut doc, flst_a, flst_b, flst_dup);

    assert!(!dirty7 && cnt7 == 0);
    assert_eq!(rev7.edit_sequence(), 7);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (7, 0));

    let u1 = exec_undo_steps(&mut doc, &rev7, 1);
    assert_eq!(u1.revision.edit_sequence(), 8);
    assert_eq!(u1.applied_steps, 1);
    assert!(u1.is_dirty && u1.change_count == 8);
    assert_eq!((u1.undo_depth, u1.redo_depth), (6, 1));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 1));
    assert_eq!(doc.status().undo_depth, 6);
    assert_eq!(doc.status().redo_depth, 1);
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap6);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let u2 = exec_undo_steps(&mut doc, &u1.revision, 3);
    assert_eq!(u2.revision.edit_sequence(), 9);
    assert_eq!(u2.applied_steps, 3);
    assert!(u2.is_dirty && u2.change_count == snap3.changes.len());
    assert_eq!((u2.undo_depth, u2.redo_depth), (3, 4));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap3);
    let (preview3, _, page3) =
        collect_all_pending_changes(&doc, &PendingChangesQuery::new().with_page_size(2));
    assert!(page3.is_dirty);
    assert_eq!(page3.total_changed_slots, snap3.changes.len());
    assert_eq!(preview3.len(), snap3.changes.len());
    assert_incoming_matches_oracle(&mut doc, &targets);

    let u3 = doc.undo_steps(&u2.revision, 3).unwrap();
    assert_eq!(u3.revision.edit_sequence(), 10);
    assert_eq!(u3.applied_steps, 3);
    assert!(!u3.is_dirty && u3.change_count == 0);
    assert_eq!((u3.undo_depth, u3.redo_depth), (0, 7));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap0);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let r1 = exec_redo_steps(&mut doc, &u3.revision, 2);
    assert_eq!(r1.revision.edit_sequence(), 11);
    assert_eq!(r1.applied_steps, 2);
    assert!(r1.is_dirty && r1.change_count == snap2.changes.len());
    assert_eq!((r1.undo_depth, r1.redo_depth), (2, 5));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap2);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let r2 = doc.redo_steps(&r1.revision, 1).unwrap();
    assert_eq!(r2.revision.edit_sequence(), 12);
    assert_eq!(r2.applied_steps, 1);
    assert_eq!((r2.undo_depth, r2.redo_depth), (3, 4));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap3);

    let (r3_rev, _, _) = exec_redo(&mut doc, &r2.revision);
    assert_eq!(r3_rev.edit_sequence(), 13);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (4, 3));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap4);

    let r4 = exec_redo_steps(&mut doc, &r3_rev, 3);
    assert_eq!(r4.revision.edit_sequence(), 14);
    assert_eq!(r4.applied_steps, 3);
    assert!(!r4.is_dirty && r4.change_count == 0);
    assert_eq!((r4.undo_depth, r4.redo_depth), (7, 0));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap7);

    let (u4_rev, _, _) = exec_undo(&mut doc, &r4.revision);
    assert_eq!(u4_rev.edit_sequence(), 15);
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap6);

    let u5 = exec_undo_steps(&mut doc, &u4_rev, 1);
    assert_eq!(u5.revision.edit_sequence(), 16);
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap5);

    let u6 = exec_undo_steps(&mut doc, &u5.revision, 4);
    assert_eq!(u6.revision.edit_sequence(), 17);
    assert_eq!((u6.undo_depth, u6.redo_depth), (1, 6));
    assert_snapshot(&mut doc, flst_a, flst_b, flst_dup, &snap1);

    let (noop_rev, _, _) = exec_replace(&mut doc, &u6.revision, flst_b, 0, 0);
    assert_eq!(noop_rev.edit_sequence(), u6.revision.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 6));

    let (div_rev, div_dirty, div_cnt) = exec_replace(&mut doc, &u6.revision, flst_b, 0, 1);
    assert!(div_dirty && div_cnt == 2);
    assert_eq!(div_rev.edit_sequence(), 18);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert!(matches!(
        doc.redo_steps(&div_rev, 1).unwrap_err(),
        Error::Edit(ck_edit::Error::InsufficientHistory {
            requested: 1,
            available: 0,
        })
    ));
}

#[test]
fn multi_step_cursor_and_selection_invalidation_and_raw_handle_validity() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 2);
    let (rev2, _, _) = exec_swap(&mut doc, &rev1, flst_b, 0, 2);
    let (rev3, _, _) = exec_move(&mut doc, &rev2, flst_a, 0, 3);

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
        .pending_changes(&rev3, &PendingChangesQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();

    let u = exec_undo_steps(&mut doc, &rev3, 2);
    assert_eq!(u.revision.edit_sequence(), 4);
    assert_eq!(u.applied_steps, 2);
    assert_eq!((u.undo_depth, u.redo_depth), (1, 2));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(&rev3, &CatalogQuery::new(), None)
            .unwrap_err(),
        Error::StaleRevision
    ));
    assert!(matches!(
        doc.catalog_page(
            &u.revision,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor3),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.incoming_references(
            &u.revision,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor3),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.pending_changes(
            &u.revision,
            &PendingChangesQuery::new().with_page_size(2),
            Some(&chg_cursor3),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.inspect_selection(&u.revision, &sel3, SlotRange::default())
            .unwrap_err(),
        Error::StaleHandle
    ));
    assert!(matches!(
        doc.inspect_selected(&u.revision, SlotRange::default())
            .unwrap_err(),
        Error::NoSelection
    ));

    let raw_insp = doc
        .inspect_form(&u.revision, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page) = raw_insp.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page.modified_slot_count, 1);
    assert_eq!(page.slots[0].effective_raw, 0x810);

    let sel4 = doc.select_handle(&u.revision, flst_a).unwrap();
    let cat_cursor4 = doc
        .catalog_page(&u.revision, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor4 = doc
        .incoming_references(
            &u.revision,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();

    let r = exec_redo_steps(&mut doc, &u.revision, 2);
    assert_eq!(r.revision.edit_sequence(), 5);
    assert_eq!(r.applied_steps, 2);
    assert_eq!((r.undo_depth, r.redo_depth), (3, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(
            &r.revision,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor4),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.incoming_references(
            &r.revision,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor4),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.inspect_selection(&r.revision, &sel4, SlotRange::default())
            .unwrap_err(),
        Error::StaleHandle
    ));
    let raw_insp_after = doc
        .inspect_form(&r.revision, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page_after) = raw_insp_after.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page_after.modified_slot_count, 4);
}

#[test]
fn multi_step_save_as_preserves_stacks_and_reopen_resets_with_exact_bytes() {
    let dir = ScratchDir::new("save");
    let base_path = dir.path().join("Base.esm");
    let light_path = dir.path().join("Light.esl");
    let mod_path = dir.path().join("Mod.esp");
    let original_mod_bytes = move_fixture_esp_bytes(true);
    fs::write(&base_path, base_esm_rich()).unwrap();
    fs::write(&light_path, light_esl_bytes()).unwrap();
    fs::write(&mod_path, &original_mod_bytes).unwrap();

    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::from_paths(
                vec![base_path.clone(), light_path.clone(), mod_path.clone()],
                Some("Mod.esp"),
                false,
            )
            .unwrap(),
            CancelControl::none(),
        )
        .unwrap();
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &opened.revision, flst_a, 0, 2);
    let changes_step1 = doc.changes().to_vec();
    let (rev2, _, _) = exec_move(&mut doc, &rev1, flst_a, 0, 3);
    let (rev3, _, _) = exec_swap(&mut doc, &rev2, flst_b, 0, 2);
    let changes_step3 = doc.changes().to_vec();
    let step3_a = slot_raws(&mut doc, flst_a);
    let step3_b = slot_raws(&mut doc, flst_b);

    let undone = exec_undo_steps(&mut doc, &rev3, 2);
    assert_eq!((undone.undo_depth, undone.redo_depth), (1, 2));
    assert_eq!(doc.changes(), changes_step1.as_slice());

    let save1 = doc
        .save_as(
            &undone.revision,
            &SaveAsRequest::new(dir.path().to_path_buf(), "after-undo-2"),
        )
        .unwrap();
    assert_eq!(save1.changed_slots, 1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 2));
    let mut expected_step1 = original_mod_bytes.clone();
    for c in &changes_step1 {
        let off = usize::try_from(c.file_offset).unwrap();
        expected_step1[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }
    assert_eq!(fs::read(&save1.output).unwrap(), expected_step1);
    assert_eq!(fs::read(&mod_path).unwrap(), original_mod_bytes);

    let redone = exec_redo_steps(&mut doc, &undone.revision, 2);
    assert_eq!((redone.undo_depth, redone.redo_depth), (3, 0));
    assert_eq!(doc.changes(), changes_step3.as_slice());

    let reopened = doc
        .save_as_and_reopen(
            &redone.revision,
            &SaveAsRequest::new(dir.path().to_path_buf(), "after-redo-2"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopened.save.changed_slots, changes_step3.len());
    assert_eq!(reopened.open.generation, 2);
    assert_eq!(reopened.open.revision.edit_sequence(), 0);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));

    let mut expected_step3 = original_mod_bytes.clone();
    for c in &changes_step3 {
        let off = usize::try_from(c.file_offset).unwrap();
        expected_step3[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }
    assert_eq!(fs::read(&reopened.save.output).unwrap(), expected_step3);
    assert_eq!(fs::read(&mod_path).unwrap(), original_mod_bytes);

    let flst_a2 = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b2 = doc.find_form("mod.esp", 0x00000802).unwrap();
    assert_eq!(slot_raws(&mut doc, flst_a2), step3_a);
    assert_eq!(slot_raws(&mut doc, flst_b2), step3_b);
}
