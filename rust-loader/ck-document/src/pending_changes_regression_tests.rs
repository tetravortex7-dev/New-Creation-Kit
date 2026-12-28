use crate::catalog_tests::base_esm_rich;
use crate::pending_changes_tests::{collect_all_pending_changes, multi_form_esp_bytes};
use crate::redo_tests::{
    base_esm_bytes, child_esp_bytes, exec_redo, exec_replace, exec_undo, open_default_doc,
};
use crate::types::DEFAULT_HISTORY_LIMIT;
use crate::{
    CancelControl, Command, Document, DocumentConfig, Error, OpenRequest, PendingChangesQuery,
    Phase, PluginInput, SaveAsRequest, UnsupportedFeature, MAX_RESULT_ALLOCATION_BYTES,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static PENDING_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = PENDING_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("pending-test-{label}-{}-{seq}", std::process::id()));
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

#[test]
fn exact_namespaces_spaces_equals_long_4096_and_cursor_filter_mismatch() {
    let mut doc_space = Document::new(DocumentConfig::default());
    let open_space = doc_space
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", multi_form_esp_bytes(false), false),
                PluginInput::from_memory(" Mod.esp", multi_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst_space = doc_space.find_form(" Mod.esp", 0x00000801).unwrap();
    let (rev1, _, _) = exec_replace(&mut doc_space, &open_space.revision, flst_space, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc_space, &rev1, flst_space, 1, 2);

    let q_space = PendingChangesQuery::new()
        .with_namespace(" MOD.ESP")
        .with_page_size(1);
    let p1 = doc_space.pending_changes(&rev2, &q_space, None).unwrap();
    assert!(p1.is_dirty);
    assert_eq!(p1.active_plugin.as_deref(), Some(" mod.esp"));
    assert_eq!(p1.total_changed_forms, 1);
    assert_eq!(p1.total_changed_slots, 2);
    assert_eq!(p1.changes.len(), 1);
    assert_eq!(p1.changes[0].source_namespace, " mod.esp");
    let c1 = p1.next_cursor.as_ref().unwrap();

    for mismatch in [
        PendingChangesQuery::new().with_page_size(1),
        PendingChangesQuery::new()
            .with_namespace("Mod.esp")
            .with_page_size(1),
        PendingChangesQuery::new()
            .with_namespace("base.esm")
            .with_page_size(1),
    ] {
        assert!(
            matches!(
                doc_space.pending_changes(&rev2, &mismatch, Some(c1)),
                Err(Error::CursorFilterMismatch)
            ),
            "expected CursorFilterMismatch for {mismatch:?}"
        );
    }

    let equiv = PendingChangesQuery::new()
        .with_namespace(" mod.esp")
        .with_page_size(10);
    let p2 = doc_space.pending_changes(&rev2, &equiv, Some(c1)).unwrap();
    assert_eq!(p2.changes.len(), 1);
    assert!(p2.exhausted);
    assert!(p2.next_cursor.is_none());
    assert_eq!(p2.cumulative_returned, 2);

    let plain_filter = doc_space
        .pending_changes(
            &rev2,
            &PendingChangesQuery::new().with_namespace("Mod.esp"),
            None,
        )
        .unwrap();
    assert!(plain_filter.is_dirty);
    assert_eq!(plain_filter.total_changed_forms, 1);
    assert_eq!(plain_filter.total_changed_slots, 2);
    assert!(plain_filter.changes.is_empty());
    assert!(plain_filter.exhausted);
    assert!(plain_filter.next_cursor.is_none());

    let missing_filter = doc_space
        .pending_changes(
            &rev2,
            &PendingChangesQuery::new().with_namespace("missing.esp"),
            None,
        )
        .unwrap();
    assert!(missing_filter.changes.is_empty());
    assert!(missing_filter.exhausted);

    let mut doc_eq = Document::new(DocumentConfig::default());
    let open_eq = doc_eq
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("A=B.esp", multi_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst_eq = doc_eq.find_form("A=B.esp", 0x00000801).unwrap();
    let (eq_rev1, _, _) = exec_replace(&mut doc_eq, &open_eq.revision, flst_eq, 0, 1);
    let eq_page = doc_eq
        .pending_changes(
            &eq_rev1,
            &PendingChangesQuery::new().with_namespace("A=B.esp"),
            None,
        )
        .unwrap();
    assert_eq!(eq_page.changes.len(), 1);
    assert_eq!(eq_page.changes[0].source_namespace, "a=b.esp");

    let long_name = format!("{}.esp", "q".repeat(4092));
    assert_eq!(long_name.len(), 4096);
    let mut long_doc = Document::new(DocumentConfig::default());
    let open_long = long_doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory(long_name.clone(), multi_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let long_flst = long_doc.find_form(&long_name, 0x00000801).unwrap();
    let (long_r1, _, _) = exec_replace(&mut long_doc, &open_long.revision, long_flst, 0, 1);
    let (long_r2, _, _) = exec_replace(&mut long_doc, &long_r1, long_flst, 1, 2);
    let long_page = long_doc
        .pending_changes(&long_r2, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(long_page.changes.len(), 2);
    assert_eq!(long_page.changes[0].source_namespace.len(), 4096);
    assert!(long_page.changes[0]
        .source_namespace
        .ptr_eq(&long_page.changes[1].source_namespace));
    assert!(long_page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
}

#[test]
fn revision_cursor_stale_foreign_closed_readonly_and_no_held_generations() {
    let cfg = DocumentConfig::default().with_max_generations(1).unwrap();
    let mut doc = Document::new(cfg);
    let closed_rev = doc.revision();
    assert!(matches!(
        doc.pending_changes(&closed_rev, &PendingChangesQuery::default(), None),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.pending_changes(
            &closed_rev,
            &PendingChangesQuery::new().with_page_size(0),
            None
        ),
        Err(Error::NoDocument)
    ));

    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
        PluginInput::from_memory(
            "Mod.esp",
            child_esp_bytes(&[0x801, 0x802, 0x810], false),
            true,
        ),
    ]);
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    let flst1 = doc.find_form("mod.esp", 0x801).unwrap();
    let (rev1, _, _) = exec_replace(&mut doc, &open1.revision, flst1, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst1, 1, 2);
    let sel2 = doc.select_form(&rev2, "mod.esp", 0x801).unwrap();
    let reader = doc.reader();

    let q1 = PendingChangesQuery::new().with_page_size(1);
    let page1 = doc.pending_changes(&rev2, &q1, None).unwrap();
    let cursor1 = page1.next_cursor.clone().unwrap();

    assert!(doc.is_dirty());
    assert_eq!(doc.changes().len(), 2);
    assert_eq!(doc.undo_depth(), 2);
    assert_eq!(doc.redo_depth(), 0);
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 2);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel2.handle()
    );
    assert_eq!(reader.current().unwrap().generation(), 1);

    assert!(matches!(
        doc.pending_changes(&rev1, &q1, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.pending_changes(&rev2, &PendingChangesQuery::new().with_page_size(0), None),
        Err(Error::InvalidQuery(_))
    ));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel2.handle()
    );
    assert_eq!(doc.undo_depth(), 2);
    assert_eq!(doc.redo_depth(), 0);

    let mut other = Document::new(DocumentConfig::default());
    let other_open = other.open(req.clone(), CancelControl::none()).unwrap();
    let other_flst = other.find_form("mod.esp", 0x801).unwrap();
    let (o1, _, _) = exec_replace(&mut other, &other_open.revision, other_flst, 0, 1);
    let (o2, _, _) = exec_replace(&mut other, &o1, other_flst, 1, 2);
    let foreign_cursor = other
        .pending_changes(&o2, &q1, None)
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        doc.pending_changes(&o2, &q1, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.pending_changes(&rev2, &q1, Some(&foreign_cursor)),
        Err(Error::StaleCursor)
    ));

    let adm_err = doc
        .open(
            req.clone().with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(
        adm_err,
        Error::OpenFailed {
            phase: Phase::Admission,
            ..
        }
    ));
    assert!(doc.pending_changes(&rev2, &q1, Some(&cursor1)).is_ok());

    doc.close(true).unwrap();
    assert!(matches!(
        doc.pending_changes(&rev2, &q1, Some(&cursor1)),
        Err(Error::NoDocument)
    ));

    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(page1.changes.len(), 1);
    assert_eq!(cursor1.generation(), 1);
    assert!(matches!(
        doc.pending_changes(&rev2, &q1, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.pending_changes(&open2.revision, &q1, Some(&cursor1)),
        Err(Error::StaleCursor)
    ));
}

#[test]
fn undo_redo_dirty_clean_cycles_and_invalidation_vs_preservation() {
    assert_eq!(
        DocumentConfig::default().history_limit,
        DEFAULT_HISTORY_LIMIT
    );

    let dir = ScratchDir::new("lifecycle");
    let base_path = dir.path().join("Base.esm");
    let mod_path = dir.path().join("Mod.esp");
    let original_bytes = child_esp_bytes(&[0x801, 0x802, 0x810], true);
    fs::write(&base_path, base_esm_bytes()).unwrap();
    fs::write(&mod_path, &original_bytes).unwrap();

    let mut doc = Document::new(DocumentConfig::default());
    let req = OpenRequest::new(vec![
        PluginInput::from_file(base_path.clone(), false).unwrap(),
        PluginInput::from_file(mod_path.clone(), true).unwrap(),
    ]);
    let opened = doc.open(req.clone(), CancelControl::none()).unwrap();
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let named_flst = doc.find_form("mod.esp", 0x802).unwrap();
    let native_kywd = doc.find_form("base.esm", 0x801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &opened.revision, flst, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst, 1, 2);
    let sel2 = doc.select_form(&rev2, "mod.esp", 0x801).unwrap();
    let q1 = PendingChangesQuery::new().with_page_size(1);
    let p_init = doc.pending_changes(&rev2, &q1, None).unwrap();
    let cursor2 = p_init.next_cursor.clone().unwrap();

    let (noop_rev, _, _) = exec_replace(&mut doc, &rev2, flst, 0, 1);
    assert_eq!(noop_rev.edit_sequence(), rev2.edit_sequence());
    assert!(doc.pending_changes(&rev2, &q1, Some(&cursor2)).is_ok());

    for bad_cmd in [
        Command::ReplaceListSlot {
            revision: rev2.clone(),
            form: flst,
            index: 99,
            original_value_from: 0,
        },
        Command::ReplaceListSlot {
            revision: rev2.clone(),
            form: native_kywd,
            index: 0,
            original_value_from: 0,
        },
        Command::ReplaceListSlot {
            revision: rev2.clone(),
            form: named_flst,
            index: 0,
            original_value_from: 1,
        },
        Command::CreateForm {
            revision: rev2.clone(),
        },
        Command::Unsupported(UnsupportedFeature::VersionControl),
    ] {
        assert!(doc.execute(bad_cmd).is_err());
        assert!(doc.pending_changes(&rev2, &q1, Some(&cursor2)).is_ok());
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel2.handle()
        );
    }

    assert!(matches!(
        doc.open(
            req.clone().with_discard_unsaved(true),
            CancelControl::at_phase(Phase::Publish),
        ),
        Err(Error::Cancelled {
            phase: Phase::Publish,
            ..
        })
    ));
    assert!(matches!(
        doc.open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Bad.esp",
                b"BAD".to_vec(),
                false,
            )])
            .with_discard_unsaved(true),
            CancelControl::none(),
        ),
        Err(Error::OpenFailed {
            phase: Phase::Sources,
            ..
        })
    ));
    assert!(doc.pending_changes(&rev2, &q1, Some(&cursor2)).is_ok());
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel2.handle()
    );

    let save_report = doc
        .save_as(
            &rev2,
            &SaveAsRequest::new(dir.path().to_path_buf(), "non-reopen-save"),
        )
        .unwrap();
    assert_eq!(save_report.changed_slots, 2);
    assert_eq!(fs::read(&mod_path).unwrap(), original_bytes);
    let after_save_page = doc.pending_changes(&rev2, &q1, Some(&cursor2)).unwrap();
    assert_eq!(after_save_page.changes.len(), 1);
    assert_eq!(after_save_page.changes[0].slot_index, 1);
    assert!(after_save_page.exhausted);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel2.handle()
    );

    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst, 0, 0);
    assert!(matches!(
        doc.pending_changes(&rev3, &q1, Some(&cursor2)),
        Err(Error::StaleCursor)
    ));
    let (rev4, _, _) = exec_replace(&mut doc, &rev3, flst, 1, 1);
    let clean_page = doc
        .pending_changes(&rev4, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(!clean_page.is_dirty);
    assert_eq!(clean_page.total_changed_forms, 0);
    assert_eq!(clean_page.total_changed_slots, 0);
    assert!(clean_page.changes.is_empty());

    let (rev5, _, _) = exec_undo(&mut doc, &rev4);
    let p5 = doc
        .pending_changes(&rev5, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(p5.is_dirty);
    assert_eq!(p5.total_changed_forms, 1);
    assert_eq!(p5.total_changed_slots, 1);
    assert_eq!(p5.changes[0].slot_index, 1);

    let (rev6, _, _) = exec_redo(&mut doc, &rev5);
    let p6 = doc
        .pending_changes(&rev6, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(!p6.is_dirty);
    assert_eq!(p6.total_changed_forms, 0);
    assert_eq!(p6.total_changed_slots, 0);

    let (rev7, _, _) = exec_undo(&mut doc, &rev6);
    let (rev8, _, _) = exec_undo(&mut doc, &rev7);
    let p8_first = doc.pending_changes(&rev8, &q1, None).unwrap();
    let cursor8 = p8_first.next_cursor.clone().unwrap();
    let (all8, _, _) = collect_all_pending_changes(&doc, &q1);
    assert_eq!(all8.len(), 2);

    let (rev9, _, _) = exec_undo(&mut doc, &rev8);
    assert!(matches!(
        doc.pending_changes(&rev9, &q1, Some(&cursor8)),
        Err(Error::StaleCursor)
    ));
    let (rev10, _, _) = exec_undo(&mut doc, &rev9);
    let p10 = doc
        .pending_changes(&rev10, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(!p10.is_dirty);
    assert_eq!(p10.total_changed_slots, 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 4));

    let (rev11, _, _) = exec_redo(&mut doc, &rev10);
    let (rev12, _, _) = exec_redo(&mut doc, &rev11);
    let cursor12 = doc
        .pending_changes(&rev12, &q1, None)
        .unwrap()
        .next_cursor
        .unwrap();
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 2));

    let reopen_cancel = doc
        .save_as_and_reopen(
            &rev12,
            &SaveAsRequest::new(dir.path().to_path_buf(), "reopen-cancelled"),
            CancelControl::at_phase(Phase::Publish),
        )
        .unwrap_err();
    assert!(matches!(reopen_cancel, Error::ReopenFailedAfterSave { .. }));
    assert!(doc.pending_changes(&rev12, &q1, Some(&cursor12)).is_ok());

    let reopened = doc
        .save_as_and_reopen(
            &rev12,
            &SaveAsRequest::new(dir.path().to_path_buf(), "reopen-ok"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopened.open.generation, 2);
    assert!(matches!(
        doc.pending_changes(&reopened.open.revision, &q1, Some(&cursor12)),
        Err(Error::StaleCursor)
    ));
    let clean_after_reopen = doc
        .pending_changes(
            &reopened.open.revision,
            &PendingChangesQuery::default(),
            None,
        )
        .unwrap();
    assert!(!clean_after_reopen.is_dirty);
    assert_eq!(clean_after_reopen.total_changed_forms, 0);
    assert_eq!(clean_after_reopen.total_changed_slots, 0);
    assert_eq!(fs::read(&mod_path).unwrap(), original_bytes);

    let (mut doc_hist, r0) = open_default_doc(DocumentConfig::default(), false);
    let f = doc_hist.find_form("mod.esp", 0x801).unwrap();
    let (r1, _, _) = exec_replace(&mut doc_hist, &r0, f, 0, 1);
    for _ in 0..5 {
        let p = doc_hist
            .pending_changes(&r1, &PendingChangesQuery::default(), None)
            .unwrap();
        assert_eq!(p.total_changed_slots, 1);
    }
    assert_eq!((doc_hist.undo_depth(), doc_hist.redo_depth()), (1, 0));
}
