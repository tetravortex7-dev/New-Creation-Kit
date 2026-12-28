use crate::redo_tests::{
    base_esm_bytes, child_esp_bytes, exec_redo, exec_replace, exec_undo, open_default_doc,
    slot_raws,
};
use crate::{
    CancelControl, Command, Document, DocumentConfig, Error, InspectorProjection, OpenRequest,
    Phase, PluginInput, SaveAsRequest, SlotRange, UnsupportedFeature,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static REDO_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = REDO_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("redo-test-{label}-{}-{seq}", std::process::id()));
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
fn noop_and_failed_edits_preserve_redo_and_divergent_edit_clears_it() {
    let (mut doc, rev0) = open_default_doc(DocumentConfig::default(), true);
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let named_flst = doc.find_form("mod.esp", 0x802).unwrap();
    let native_kywd = doc.find_form("base.esm", 0x801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst, 0, 1);
    let (rev2, _, _) = exec_undo(&mut doc, &rev1);
    let sel = doc.select_form(&rev2, "mod.esp", 0x801).unwrap();
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));

    let (noop_rev, is_dirty, change_count) = exec_replace(&mut doc, &rev2, flst, 0, 0);
    assert_eq!(noop_rev.edit_sequence(), rev2.edit_sequence());
    assert!(!is_dirty && change_count == 0);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel.handle()
    );

    let failures = [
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
        Command::DuplicateForm {
            revision: rev2.clone(),
            form: flst,
        },
        Command::DeleteForm {
            revision: rev2.clone(),
            form: flst,
        },
        Command::RemoveOverride {
            revision: rev2.clone(),
            form: flst,
        },
        Command::Unsupported(UnsupportedFeature::VersionControl),
    ];
    for cmd in failures {
        assert!(doc.execute(cmd).is_err());
        assert_eq!(doc.revision().edit_sequence(), rev2.edit_sequence());
        assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
        assert!(!doc.is_dirty());
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            sel.handle()
        );
    }

    let (rev3, _, _) = exec_redo(&mut doc, &rev2);
    assert_eq!(slot_raws(&mut doc, flst), vec![0x802, 0x802, 0x810]);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));

    let (rev4, _, _) = exec_undo(&mut doc, &rev3);
    assert_eq!(doc.redo_depth(), 1);

    let (rev5, _, _) = exec_replace(&mut doc, &rev4, flst, 0, 2);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x810, 0x802, 0x810]);
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev5.clone(),
        }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));
    assert_eq!(doc.revision().edit_sequence(), rev5.edit_sequence());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));
}

#[test]
fn exhausted_redo_no_document_foreign_revisions_no_active_and_overflow() {
    let mut doc = Document::new(DocumentConfig::default());
    let closed_rev = doc.revision();
    assert_eq!(doc.redo_depth(), 0);
    assert_eq!(doc.status().redo_depth, 0);
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: closed_rev,
        }),
        Err(Error::NoDocument)
    ));

    let ro_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
                PluginInput::from_memory(
                    "Mod.esp",
                    child_esp_bytes(&[0x801, 0x802, 0x810], false),
                    false,
                ),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: ro_open.revision,
        }),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));

    let (mut doc, rev0) = open_default_doc(DocumentConfig::default(), false);
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let sel0 = doc.select_form(&rev0, "mod.esp", 0x801).unwrap();
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev0.clone(),
        }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel0.handle()
    );
    assert_eq!(doc.revision().edit_sequence(), 0);

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst, 0, 1);
    let (rev2, _, _) = exec_undo(&mut doc, &rev1);
    let sel2 = doc.select_form(&rev2, "mod.esp", 0x801).unwrap();

    let other_doc = Document::new(DocumentConfig::default());
    let foreign_rev = other_doc.revision_for_coordinates(1, 2);
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: foreign_rev,
        }),
        Err(Error::StaleRevision)
    ));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel2.handle()
    );

    doc.set_edit_sequence_for_test(u64::MAX);
    let rev_max = doc.revision();
    let sel_max = doc.select_form(&rev_max, "mod.esp", 0x801).unwrap();
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev_max.clone(),
        }),
        Err(Error::RevisionExhausted)
    ));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    assert_eq!(doc.revision().edit_sequence(), u64::MAX);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );
    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: rev_max.clone(),
            form: flst,
            index: 0,
            original_value_from: 2,
        }),
        Err(Error::RevisionExhausted)
    ));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_max.handle()
    );
    let (noop_max, _, _) = exec_replace(&mut doc, &rev_max, flst, 0, 0);
    assert_eq!(noop_max.edit_sequence(), u64::MAX);
    assert_eq!(doc.redo_depth(), 1);

    let (mut doc_undo_max, r0) = open_default_doc(DocumentConfig::default(), false);
    let f_u = doc_undo_max.find_form("mod.esp", 0x801).unwrap();
    let _ = exec_replace(&mut doc_undo_max, &r0, f_u, 0, 1);
    doc_undo_max.set_edit_sequence_for_test(u64::MAX);
    let r_max = doc_undo_max.revision();
    let sel_u = doc_undo_max.select_form(&r_max, "mod.esp", 0x801).unwrap();
    assert!(matches!(
        doc_undo_max.execute(Command::Undo { revision: r_max }),
        Err(Error::RevisionExhausted)
    ));
    assert_eq!(
        (doc_undo_max.undo_depth(), doc_undo_max.redo_depth()),
        (1, 0)
    );
    assert!(doc_undo_max.is_dirty());
    assert_eq!(
        doc_undo_max.current_selection().unwrap().unwrap().handle(),
        sel_u.handle()
    );
}

#[test]
fn bounded_history_limits_zero_one_and_two() {
    let mut cfg0 = DocumentConfig::default();
    cfg0.history_limit = 0;
    let (mut doc0, r0) = open_default_doc(cfg0, false);
    let f0 = doc0.find_form("mod.esp", 0x801).unwrap();
    assert!(matches!(
        doc0.execute(Command::ReplaceListSlot {
            revision: r0.clone(),
            form: f0,
            index: 0,
            original_value_from: 1,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    assert_eq!((doc0.undo_depth(), doc0.redo_depth()), (0, 0));
    assert!(doc0
        .execute(Command::ReplaceListSlot {
            revision: r0.clone(),
            form: f0,
            index: 0,
            original_value_from: 0,
        })
        .is_ok());
    assert!(matches!(
        doc0.execute(Command::Undo {
            revision: r0.clone(),
        }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));
    assert!(matches!(
        doc0.execute(Command::Redo { revision: r0 }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));

    let mut cfg1 = DocumentConfig::default();
    cfg1.history_limit = 1;
    let (mut doc1, r0) = open_default_doc(cfg1, false);
    let f1 = doc1.find_form("mod.esp", 0x801).unwrap();
    let (r1, _, _) = exec_replace(&mut doc1, &r0, f1, 0, 1);
    assert_eq!(doc1.undo_depth() + doc1.redo_depth(), 1);
    let sel1 = doc1.select_form(&r1, "mod.esp", 0x801).unwrap();
    assert!(matches!(
        doc1.execute(Command::ReplaceListSlot {
            revision: r1.clone(),
            form: f1,
            index: 1,
            original_value_from: 2,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert_eq!(
        doc1.current_selection().unwrap().unwrap().handle(),
        sel1.handle()
    );

    let (r2, _, _) = exec_undo(&mut doc1, &r1);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    assert!(doc1.undo_depth() + doc1.redo_depth() <= 1);

    let (r3, _, _) = exec_redo(&mut doc1, &r2);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert_eq!(slot_raws(&mut doc1, f1), vec![0x802, 0x802, 0x810]);

    let (r4, _, _) = exec_undo(&mut doc1, &r3);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));
    assert!(doc1
        .execute(Command::ReplaceListSlot {
            revision: r4.clone(),
            form: f1,
            index: 9,
            original_value_from: 0,
        })
        .is_err());
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (0, 1));

    let (r5, _, _) = exec_replace(&mut doc1, &r4, f1, 0, 2);
    assert_eq!((doc1.undo_depth(), doc1.redo_depth()), (1, 0));
    assert_eq!(slot_raws(&mut doc1, f1), vec![0x810, 0x802, 0x810]);
    assert!(matches!(
        doc1.execute(Command::Redo {
            revision: r5.clone(),
        }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));
    assert!(matches!(
        doc1.execute(Command::ReplaceListSlot {
            revision: r5,
            form: f1,
            index: 1,
            original_value_from: 0,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));

    let mut cfg2 = DocumentConfig::default();
    cfg2.history_limit = 2;
    let (mut doc2, b0) = open_default_doc(cfg2, false);
    let f2 = doc2.find_form("mod.esp", 0x801).unwrap();
    let (b1, _, _) = exec_replace(&mut doc2, &b0, f2, 0, 1);
    let (b2, _, _) = exec_replace(&mut doc2, &b1, f2, 1, 2);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert!(matches!(
        doc2.execute(Command::ReplaceListSlot {
            revision: b2.clone(),
            form: f2,
            index: 2,
            original_value_from: 0,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    let (b3, _, _) = exec_undo(&mut doc2, &b2);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (1, 1));
    let (b4, _, _) = exec_undo(&mut doc2, &b3);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (0, 2));
    let (b5, _, _) = exec_redo(&mut doc2, &b4);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (1, 1));
    let (b6, _, _) = exec_replace(&mut doc2, &b5, f2, 2, 0);
    assert_eq!((doc2.undo_depth(), doc2.redo_depth()), (2, 0));
    assert_eq!(slot_raws(&mut doc2, f2), vec![0x802, 0x802, 0x801]);
    assert!(matches!(
        doc2.execute(Command::ReplaceListSlot {
            revision: b6,
            form: f2,
            index: 0,
            original_value_from: 0,
        }),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
}

#[test]
fn save_as_preserves_history_and_lifecycle_reload_close_cancel_fail_and_reopen_round_trip() {
    let dir = ScratchDir::new("save-reopen");
    let base_path = dir.path().join("Base.esm");
    let mod_path = dir.path().join("Mod.esp");
    let original_bytes = child_esp_bytes(&[0x801, 0x802, 0x810], false);
    fs::write(&base_path, base_esm_bytes()).unwrap();
    fs::write(&mod_path, &original_bytes).unwrap();

    let mut doc = Document::new(DocumentConfig::default());
    let req = OpenRequest::new(vec![
        PluginInput::from_file(base_path.clone(), false).unwrap(),
        PluginInput::from_file(mod_path.clone(), true).unwrap(),
    ]);
    let opened = doc.open(req.clone(), CancelControl::none()).unwrap();
    let flst = doc.find_form("mod.esp", 0x801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &opened.revision, flst, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst, 1, 2);
    let (rev3, _, _) = exec_undo(&mut doc, &rev2);
    let sel3 = doc.select_form(&rev3, "mod.esp", 0x801).unwrap();
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert!(doc.is_dirty());

    assert!(matches!(doc.close(false), Err(Error::UnsavedChanges)));
    assert!(matches!(
        doc.open(req.clone(), CancelControl::none()),
        Err(Error::UnsavedChanges)
    ));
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
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
                PluginInput::from_memory(
                    "Bad.esp",
                    child_esp_bytes(&[0x999, 0x802, 0x810], false),
                    true,
                ),
            ])
            .with_discard_unsaved(true),
            CancelControl::none(),
        ),
        Err(Error::OpenFailed {
            phase: Phase::Validate,
            ..
        })
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert!(doc.is_dirty());
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel3.handle()
    );

    let existing = dir.path().join("taken");
    fs::create_dir(&existing).unwrap();
    assert!(doc
        .save_as(
            &rev3,
            &SaveAsRequest::new(dir.path().to_path_buf(), "taken"),
        )
        .is_err());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));

    let save1 = doc
        .save_as(
            &rev3,
            &SaveAsRequest::new(dir.path().to_path_buf(), "save-one-edit"),
        )
        .unwrap();
    assert_eq!(save1.changed_slots, 1);
    assert_eq!(
        fs::read(&save1.output).unwrap(),
        child_esp_bytes(&[0x802, 0x802, 0x810], false)
    );
    assert_eq!(fs::read(&mod_path).unwrap(), original_bytes);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    assert_eq!(doc.revision().edit_sequence(), 3);
    assert!(doc.is_dirty());
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel3.handle()
    );

    let (rev4, _, _) = exec_undo(&mut doc, &rev3);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 2));
    let save_clean = doc
        .save_as(
            &rev4,
            &SaveAsRequest::new(dir.path().to_path_buf(), "save-clean-with-redo"),
        )
        .unwrap();
    assert_eq!(save_clean.changed_slots, 0);
    assert_eq!(fs::read(&save_clean.output).unwrap(), original_bytes);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 2));

    let (rev5, _, _) = exec_redo(&mut doc, &rev4);
    let (rev6, _, _) = exec_redo(&mut doc, &rev5);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x802, 0x810, 0x810]);

    let reopen_cancel = doc
        .save_as_and_reopen(
            &rev6,
            &SaveAsRequest::new(dir.path().to_path_buf(), "reopen-cancelled"),
            CancelControl::at_phase(Phase::Publish),
        )
        .unwrap_err();
    let Error::ReopenFailedAfterSave { source, .. } = reopen_cancel else {
        panic!("expected ReopenFailedAfterSave");
    };
    assert!(matches!(
        *source,
        Error::Cancelled {
            phase: Phase::Publish,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert!(doc.is_dirty());

    let reopen_ok = doc
        .save_as_and_reopen(
            &rev6,
            &SaveAsRequest::new(dir.path().to_path_buf(), "reopen-ok"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopen_ok.save.changed_slots, 2);
    assert_eq!(reopen_ok.open.generation, 2);
    assert_eq!(reopen_ok.open.revision.edit_sequence(), 0);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));
    assert_eq!(doc.status().redo_depth, 0);
    assert_eq!(
        fs::read(&reopen_ok.save.output).unwrap(),
        child_esp_bytes(&[0x802, 0x810, 0x810], false)
    );
    assert_eq!(fs::read(&mod_path).unwrap(), original_bytes);

    let flst2 = doc.find_form("mod.esp", 0x801).unwrap();
    assert_eq!(slot_raws(&mut doc, flst2), vec![0x802, 0x810, 0x810]);
    let info2 = doc
        .inspect_form(&reopen_ok.open.revision, flst2, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(flst2_page) = info2.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(flst2_page.modified_slot_count, 0);
    assert_eq!(
        flst2_page
            .slots
            .iter()
            .map(|s| s.effective_raw)
            .collect::<Vec<_>>(),
        vec![0x802, 0x810, 0x810]
    );
    assert!(matches!(
        doc.execute(Command::Redo {
            revision: reopen_ok.open.revision.clone(),
        }),
        Err(Error::Edit(ck_edit::Error::NoHistory))
    ));

    let (g2_r1, _, _) = exec_replace(&mut doc, &reopen_ok.open.revision, flst2, 0, 1);
    let _ = exec_undo(&mut doc, &g2_r1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    assert!(!doc.is_dirty());

    let reloaded = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(reloaded.generation, 3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));

    let flst3 = doc.find_form("mod.esp", 0x801).unwrap();
    let (g3_r1, _, _) = exec_replace(&mut doc, &reloaded.revision, flst3, 0, 1);
    let _ = exec_undo(&mut doc, &g3_r1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    doc.close(false).unwrap();
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));
}
