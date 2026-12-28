use crate::catalog_tests::{base_esm_rich, light_esl_bytes};
use crate::incoming_tests::collect_all_incoming;
use crate::move_slot_tests::{exec_move, move_fixture_esp_bytes, open_move_doc};
use crate::pending_changes_tests::collect_all_pending_changes;
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_form_tests::exec_revert_form;
use crate::swap_slots_tests::exec_swap;
use crate::{
    CancelControl, CatalogQuery, Command, CommandOutput, Document, DocumentConfig,
    DocumentRevision, Error, FormHandle, IncomingQuery, InspectorProjection, OpenRequest,
    PendingChangesQuery, SaveAsRequest, SlotRange,
};
use ck_edit::Change;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static DOC_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = DOC_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "revert-all-doc-{label}-{}-{seq}",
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

pub(crate) fn exec_revert_all(
    doc: &mut Document,
    revision: &DocumentRevision,
) -> (DocumentRevision, bool, usize) {
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc
        .execute(Command::RevertAllChanges {
            revision: revision.clone(),
        })
        .unwrap()
    else {
        panic!("expected edited");
    };
    (revision, is_dirty, change_count)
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
fn revert_all_multi_form_mixed_ops_exact_changes_cursors_undo_redo_and_divergent_edit() {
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

    let orig_a = doc.projected_slots(flst_a).unwrap();
    let orig_b = doc.projected_slots(flst_b).unwrap();
    let orig_dup = doc.projected_slots(flst_dup).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 2);
    let (rev2, _, _) = exec_move(&mut doc, &rev1, flst_a, 0, 3);
    let (rev3, _, _) = exec_swap(&mut doc, &rev2, flst_b, 0, 2);
    let (rev4, _, _) = exec_move(&mut doc, &rev3, flst_dup, 0, 2);
    let (rev5, _, _) = exec_revert_form(&mut doc, &rev4, flst_dup);
    let (rev6, dirty6, cnt6) = exec_swap(&mut doc, &rev5, flst_dup, 1, 2);

    assert!(dirty6 && cnt6 == 8);
    assert_eq!(rev6.edit_sequence(), 6);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 0));

    let changes_before: Vec<Change> = doc.changes().to_vec();
    assert_eq!(changes_before.len(), 8);
    let dirty_a = doc.projected_slots(flst_a).unwrap();
    let dirty_b = doc.projected_slots(flst_b).unwrap();
    let dirty_dup = doc.projected_slots(flst_dup).unwrap();
    assert_incoming_matches_oracle(&mut doc, &targets);

    let sel6 = doc.select_form(&rev6, "mod.esp", 0x00000801).unwrap();
    let cat_page6 = doc
        .catalog_page(&rev6, &CatalogQuery::new().with_page_size(2), None)
        .unwrap();
    assert!(!cat_page6.exhausted);
    let cat_cursor6 = cat_page6.next_cursor.unwrap();
    let inc_page6 = doc
        .incoming_references(
            &rev6,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap();
    assert!(!inc_page6.exhausted);
    let inc_cursor6 = inc_page6.next_cursor.unwrap();
    let chg_page6 = doc
        .pending_changes(&rev6, &PendingChangesQuery::new().with_page_size(2), None)
        .unwrap();
    assert!(!chg_page6.exhausted);
    assert_eq!(chg_page6.total_changed_forms, 3);
    assert_eq!(chg_page6.total_changed_slots, 8);
    let chg_cursor6 = chg_page6.next_cursor.unwrap();

    let (rev7, dirty7, cnt7) = exec_revert_all(&mut doc, &rev6);
    assert!(!dirty7 && cnt7 == 0);
    assert!(!doc.is_dirty());
    assert_eq!(rev7.edit_sequence(), 7);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (7, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(
            &rev7,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor6),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.incoming_references(
            &rev7,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor6),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.pending_changes(
            &rev7,
            &PendingChangesQuery::new().with_page_size(2),
            Some(&chg_cursor6),
        )
        .unwrap_err(),
        Error::StaleCursor
    ));
    assert!(matches!(
        doc.inspect_selection(&rev7, &sel6, SlotRange::default())
            .unwrap_err(),
        Error::StaleHandle
    ));

    assert_eq!(doc.projected_slots(flst_a).unwrap(), orig_a);
    assert_eq!(doc.projected_slots(flst_b).unwrap(), orig_b);
    assert_eq!(doc.projected_slots(flst_dup).unwrap(), orig_dup);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let (preview7, _, page7) = collect_all_pending_changes(&doc, &PendingChangesQuery::default());
    assert!(!page7.is_dirty);
    assert_eq!(page7.total_changed_forms, 0);
    assert_eq!(page7.total_changed_slots, 0);
    assert!(preview7.is_empty());

    for form in [flst_a, flst_b, flst_dup] {
        let insp = doc.inspect_form(&rev7, form, SlotRange::default()).unwrap();
        let InspectorProjection::PartialFormList(flst_page) = insp.projection else {
            panic!("expected PartialFormList");
        };
        assert_eq!(flst_page.modified_slot_count, 0);
        assert!(flst_page
            .slots
            .iter()
            .all(|s| !s.is_modified && s.effective_raw == s.original_raw));
    }

    let sel7 = doc.select_form(&rev7, "mod.esp", 0x00000802).unwrap();
    let cat_cursor7 = doc
        .catalog_page(&rev7, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor7 = doc
        .incoming_references(
            &rev7,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let CommandOutput::Edited {
        revision: rev7_noop,
        is_dirty: noop_dirty,
        change_count: noop_cnt,
    } = doc.revert_all_changes(&rev7).unwrap()
    else {
        panic!("expected edited");
    };
    assert_eq!(rev7_noop.edit_sequence(), rev7.edit_sequence());
    assert!(!noop_dirty && noop_cnt == 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (7, 0));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel7.handle()
    );
    assert!(doc
        .catalog_page(
            &rev7,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor7),
        )
        .is_ok());
    assert!(doc
        .incoming_references(
            &rev7,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor7),
        )
        .is_ok());

    let (rev8, dirty8, cnt8) = exec_undo(&mut doc, &rev7);
    assert!(dirty8 && cnt8 == 8);
    assert_eq!(rev8.edit_sequence(), 8);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 1));
    assert!(doc.current_selection().unwrap().is_none());
    assert_eq!(doc.changes(), changes_before.as_slice());
    assert_eq!(doc.projected_slots(flst_a).unwrap(), dirty_a);
    assert_eq!(doc.projected_slots(flst_b).unwrap(), dirty_b);
    assert_eq!(doc.projected_slots(flst_dup).unwrap(), dirty_dup);
    let (preview8, _, page8) =
        collect_all_pending_changes(&doc, &PendingChangesQuery::new().with_page_size(3));
    assert!(page8.is_dirty);
    assert_eq!(page8.total_changed_forms, 3);
    assert_eq!(page8.total_changed_slots, 8);
    assert_eq!(preview8.len(), 8);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let (rev9, dirty9, cnt9) = exec_redo(&mut doc, &rev8);
    assert!(!dirty9 && cnt9 == 0);
    assert_eq!(rev9.edit_sequence(), 9);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (7, 0));
    assert_eq!(doc.projected_slots(flst_a).unwrap(), orig_a);
    assert_eq!(doc.projected_slots(flst_b).unwrap(), orig_b);
    assert_eq!(doc.projected_slots(flst_dup).unwrap(), orig_dup);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let (rev10, dirty10, cnt10) = exec_undo(&mut doc, &rev9);
    assert!(dirty10 && cnt10 == 8);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 1));
    let (rev11, dirty11, cnt11) = exec_replace(&mut doc, &rev10, flst_b, 1, 0);
    assert!(dirty11 && cnt11 == 9);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (7, 0));
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev11.clone(),
        })
        .unwrap_err(),
        Error::Edit(ck_edit::Error::NoHistory)
    ));

    let (rev12, dirty12, cnt12) = exec_revert_all(&mut doc, &rev11);
    assert!(!dirty12 && cnt12 == 0);
    assert_eq!(rev12.edit_sequence(), 12);
    doc.close(false).unwrap();
    assert!(!doc.is_open());
}

#[test]
fn revert_all_save_as_exact_bytes_untouched_source_and_reopen() {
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
    let rev0 = opened.revision;
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let flst_dup = doc.find_form("mod.esp", 0x00000803).unwrap();
    let orig_a_raws = slot_raws(&mut doc, flst_a);
    let orig_b_raws = slot_raws(&mut doc, flst_b);
    let orig_dup_raws = slot_raws(&mut doc, flst_dup);

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 2);
    let (rev2, _, _) = exec_move(&mut doc, &rev1, flst_a, 0, 3);
    let (rev3, _, _) = exec_swap(&mut doc, &rev2, flst_b, 0, 2);
    let (rev4, dirty4, cnt4) = exec_move(&mut doc, &rev3, flst_dup, 0, 2);
    assert!(dirty4 && cnt4 == 8);
    let dirty_changes: Vec<Change> = doc.changes().to_vec();

    let dirty_save = doc
        .save_as(
            &rev4,
            &SaveAsRequest::new(dir.path().to_path_buf(), "dirty-copy"),
        )
        .unwrap();
    assert_eq!(dirty_save.changed_slots, 8);
    let dirty_bytes = fs::read(&dirty_save.output).unwrap();
    assert_eq!(dirty_bytes.len(), original_mod_bytes.len());
    assert_ne!(dirty_bytes, original_mod_bytes);
    let mut expected_dirty = original_mod_bytes.clone();
    for c in &dirty_changes {
        let off = usize::try_from(c.file_offset).unwrap();
        assert_eq!(&expected_dirty[off..off + 4], &c.before.raw.to_le_bytes());
        expected_dirty[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }
    assert_eq!(dirty_bytes, expected_dirty);
    assert_eq!(fs::read(&mod_path).unwrap(), original_mod_bytes);

    let (rev5, dirty5, cnt5) = exec_revert_all(&mut doc, &rev4);
    assert!(!dirty5 && cnt5 == 0);
    let reverted_save = doc
        .save_as(
            &rev5,
            &SaveAsRequest::new(dir.path().to_path_buf(), "reverted-copy"),
        )
        .unwrap();
    assert_eq!(reverted_save.changed_slots, 0);
    let reverted_bytes = fs::read(&reverted_save.output).unwrap();
    assert_eq!(reverted_bytes, original_mod_bytes);
    assert_ne!(reverted_bytes, dirty_bytes);
    assert_eq!(fs::read(&mod_path).unwrap(), original_mod_bytes);

    let (rev6, dirty6, cnt6) = exec_undo(&mut doc, &rev5);
    assert!(dirty6 && cnt6 == 8);
    let undone_save = doc
        .save_as(
            &rev6,
            &SaveAsRequest::new(dir.path().to_path_buf(), "undone-copy"),
        )
        .unwrap();
    assert_eq!(undone_save.changed_slots, 8);
    let undone_bytes = fs::read(&undone_save.output).unwrap();
    assert_eq!(undone_bytes, dirty_bytes);
    assert_ne!(undone_bytes, reverted_bytes);
    assert_eq!(fs::read(&mod_path).unwrap(), original_mod_bytes);

    let (rev7, dirty7, cnt7) = exec_redo(&mut doc, &rev6);
    assert!(!dirty7 && cnt7 == 0);
    let reopened = doc
        .save_as_and_reopen(
            &rev7,
            &SaveAsRequest::new(dir.path().to_path_buf(), "reopen-copy"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopened.save.changed_slots, 0);
    assert_eq!(fs::read(&reopened.save.output).unwrap(), original_mod_bytes);
    assert_eq!(reopened.open.generation, 2);
    assert_eq!(reopened.open.revision.edit_sequence(), 0);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));

    let flst_a2 = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b2 = doc.find_form("mod.esp", 0x00000802).unwrap();
    let flst_dup2 = doc.find_form("mod.esp", 0x00000803).unwrap();
    assert_eq!(slot_raws(&mut doc, flst_a2), orig_a_raws);
    assert_eq!(slot_raws(&mut doc, flst_b2), orig_b_raws);
    assert_eq!(slot_raws(&mut doc, flst_dup2), orig_dup_raws);
    assert_eq!(fs::read(&mod_path).unwrap(), original_mod_bytes);
}
