use crate::catalog_tests::{
    base_esm_rich, group, light_esl_bytes, patch_esp_bytes, record, sub, tes4,
};
use crate::incoming_tests::collect_all_incoming;
use crate::{
    CancelControl, Command, CommandOutput, Document, DocumentConfig, Error, FormNamespaceClass,
    IncomingQuery, IncomingReferenceCoverage, IncomingScanStatus, OpenRequest, Phase, PluginInput,
    MAX_RESULT_ALLOCATION_BYTES,
};

fn mod_flst_bytes(slots: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    for &id in slots {
        body.extend(sub(b"LNAM", &id.to_le_bytes()));
    }
    let flst = record(b"FLST", 0x01000801, 0, &body);
    [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst])].concat()
}

fn long_master_with_flst_bytes() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &[]);
    let f1 = record(
        b"FLST",
        0x00000802,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0x1, 2, &[]),
        group(b"KYWD", &[k1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

#[test]
fn stale_foreign_cursor_edit_undo_reload_close_cancel_and_no_mutation() {
    let cfg = DocumentConfig::default().with_max_generations(2).unwrap();
    let mut doc = Document::new(cfg);
    let closed_rev = doc.revision();
    assert!(matches!(
        doc.incoming_references_for_selected(&closed_rev, &IncomingQuery::default(), None),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.incoming_references_by_key(
            &closed_rev,
            "base.esm",
            0x801,
            &IncomingQuery::default(),
            None
        ),
        Err(Error::NoDocument)
    ));

    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
    ]);
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    let rev0 = open1.revision.clone();
    let reader = doc.reader();
    let sel0 = doc.select_form(&rev0, "base.esm", 0x00000801).unwrap();
    let target0 = sel0.handle();
    let own_flst = doc.find_form("patch.esp", 0x00000801).unwrap();

    let q1 = IncomingQuery::new().with_page_size(1);
    let p0 = doc
        .incoming_references_for_selected(&rev0, &q1, None)
        .unwrap();
    let cursor0 = p0.next_cursor.clone().unwrap();

    assert!(!doc.is_dirty());
    assert!(doc.changes().is_empty());
    assert_eq!(doc.undo_depth(), 0);
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), target0);
    assert_eq!(reader.current().unwrap().generation(), 1);

    let _ = doc
        .incoming_references_by_key(&rev0, "base.esm", 0x00000810, &q1, None)
        .unwrap();
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), target0);

    let mut other = Document::new(DocumentConfig::default());
    let other_open = other.open(req.clone(), CancelControl::none()).unwrap();
    let other_sel = other
        .select_form(&other_open.revision, "base.esm", 0x00000801)
        .unwrap();
    let other_cursor = other
        .incoming_references_for_selection(&other_open.revision, &other_sel, &q1, None)
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        doc.incoming_references(&other_open.revision, target0, &q1, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.incoming_references(&rev0, target0, &q1, Some(&other_cursor)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references_for_selected(&rev0, &q1, Some(&other_cursor)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references(&rev0, other_sel.handle(), &q1, None),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.incoming_references_for_selection(&rev0, &other_sel, &q1, None),
        Err(Error::StaleHandle)
    ));

    let cancel_err = doc
        .open(
            req.clone().with_discard_unsaved(true),
            CancelControl::at_phase(Phase::Publish),
        )
        .unwrap_err();
    assert!(matches!(
        cancel_err,
        Error::Cancelled {
            phase: Phase::Publish,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), target0);
    let after_cancel = doc
        .incoming_references_for_selected(&rev0, &q1, Some(&cursor0))
        .unwrap();
    assert_eq!(after_cancel.references.len(), 1);

    let bad_err = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Corrupt.esp",
                b"BAD".to_vec(),
                false,
            )])
            .with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(
        bad_err,
        Error::OpenFailed {
            phase: Phase::Sources,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), target0);
    assert!(doc
        .incoming_references_for_selection(&rev0, &sel0, &q1, Some(&cursor0))
        .is_ok());

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: own_flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    assert!(matches!(
        doc.incoming_references(&rev0, target0, &q1, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.incoming_references(&rev1, target0, &q1, Some(&cursor0)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references_for_selected(&rev1, &q1, Some(&cursor0)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references_for_selected(&rev1, &q1, None),
        Err(Error::NoSelection)
    ));
    assert!(matches!(
        doc.incoming_references_for_selection(&rev1, &sel0, &q1, None),
        Err(Error::StaleHandle)
    ));
    let raw_after_edit = doc
        .incoming_references(&rev1, target0, &IncomingQuery::default(), None)
        .unwrap();
    assert_eq!(raw_after_edit.references.len(), 3);

    let sel1 = doc.select_form(&rev1, "base.esm", 0x00000801).unwrap();
    let cursor1 = doc
        .incoming_references_for_selection(&rev1, &sel1, &q1, None)
        .unwrap()
        .next_cursor
        .unwrap();

    let CommandOutput::Edited { revision: rev2, .. } =
        doc.execute(Command::Undo { revision: rev1 }).unwrap()
    else {
        panic!("expected undo");
    };
    assert!(matches!(
        doc.incoming_references(&rev2, target0, &q1, Some(&cursor1)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references_for_selection(&rev2, &sel1, &q1, None),
        Err(Error::StaleHandle)
    ));
    let raw_after_undo = doc
        .incoming_references(&rev2, target0, &IncomingQuery::default(), None)
        .unwrap();
    assert_eq!(raw_after_undo.references.len(), 4);

    let cursor2 = doc
        .incoming_references(&rev2, target0, &q1, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert!(matches!(
        doc.incoming_references(&rev2, target0, &q1, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.incoming_references(&open2.revision, target0, &q1, Some(&cursor2)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references(&open2.revision, target0, &q1, None),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.incoming_references_for_selection(&open2.revision, &sel0, &q1, None),
        Err(Error::StaleHandle)
    ));

    doc.close(false).unwrap();
    assert!(matches!(
        doc.incoming_references(&open2.revision, target0, &q1, None),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.incoming_references_for_selected(&open2.revision, &q1, None),
        Err(Error::NoDocument)
    ));
}

#[test]
fn cursor_target_and_source_namespace_mismatch_vs_normalized_equivalent() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let g1 = doc.find_form("base.esm", 0x00000810).unwrap();

    let q1 = IncomingQuery::new()
        .with_source_namespace("Patch.ESP")
        .with_page_size(1);
    let p1 = doc.incoming_references(&rev, k1, &q1, None).unwrap();
    assert_eq!(p1.references.len(), 1);
    assert_eq!(p1.references[0].source_namespace, "patch.esp");
    let cursor = p1.next_cursor.as_ref().unwrap();

    assert!(matches!(
        doc.incoming_references(&rev, g1, &q1, Some(cursor)),
        Err(Error::CursorFilterMismatch)
    ));
    for changed in [
        IncomingQuery::new().with_page_size(1),
        IncomingQuery::new()
            .with_source_namespace("base.esm")
            .with_page_size(1),
        IncomingQuery::new()
            .with_source_namespace(" Patch.esp")
            .with_page_size(1),
    ] {
        assert!(
            matches!(
                doc.incoming_references(&rev, k1, &changed, Some(cursor)),
                Err(Error::CursorFilterMismatch)
            ),
            "expected mismatch for {changed:?}"
        );
    }

    let equiv = IncomingQuery::new()
        .with_source_namespace("patch.esp")
        .with_page_size(10)
        .with_max_form_candidates(4)
        .with_max_slots_scanned(16);
    let p2 = doc
        .incoming_references(&rev, k1, &equiv, Some(cursor))
        .unwrap();
    assert_eq!(p2.references.len(), 2);
    assert!(p2.exhausted);
    assert_eq!(p2.cumulative_returned, 3);

    let missing_ns = doc
        .incoming_references(
            &rev,
            k1,
            &IncomingQuery::new().with_source_namespace("missing.esp"),
            None,
        )
        .unwrap();
    assert!(missing_ns.references.is_empty());
    assert!(missing_ns.exhausted);
    assert_eq!(missing_ns.scan_status, IncomingScanStatus::Complete);
    assert_eq!(missing_ns.forms_scanned, 0);
    assert_eq!(missing_ns.slots_scanned, 0);
}

#[test]
fn single_generation_no_held_view_on_incoming_cursor_or_page() {
    let cfg = DocumentConfig::default().with_max_generations(1).unwrap();
    let mut doc = Document::new(cfg);
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
    ]);
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    let rev0 = open1.revision;
    let sel0 = doc.select_form(&rev0, "base.esm", 0x00000801).unwrap();
    let page0 = doc
        .incoming_references_for_selection(
            &rev0,
            &sel0,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap();
    let cursor0 = page0.next_cursor.clone().unwrap();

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
    assert!(doc
        .incoming_references_for_selection(
            &rev0,
            &sel0,
            &IncomingQuery::new().with_page_size(1),
            Some(&cursor0),
        )
        .is_ok());

    doc.close(false).unwrap();
    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(page0.references.len(), 1);
    assert_eq!(cursor0.generation(), 1);
    assert_eq!(sel0.generation(), 1);
    assert!(matches!(
        doc.incoming_references_for_selection(
            &open2.revision,
            &sel0,
            &IncomingQuery::new().with_page_size(1),
            Some(&cursor0),
        ),
        Err(Error::StaleCursor)
    ));
}

#[test]
fn exact_namespace_spaces_equals_long_4096_light_and_result_budget() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory(
                    "Mod.esp",
                    mod_flst_bytes(&[0x00000801, 0x00000810]),
                    false,
                ),
                PluginInput::from_memory(
                    " Mod.esp",
                    mod_flst_bytes(&[0x00000801, 0x00000801]),
                    false,
                ),
                PluginInput::from_memory("A=B.esp", mod_flst_bytes(&[0x00000801]), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let k1 = doc.find_form("base.esm", 0x00000801).unwrap();

    let (all_k1, _, _) = collect_all_incoming(&doc, k1, &IncomingQuery::default());
    assert_eq!(
        all_k1
            .iter()
            .map(|r| (r.source_namespace.as_str(), r.source_local_id, r.slot_index))
            .collect::<Vec<_>>(),
        vec![
            (" mod.esp", 0x00000801, 0),
            (" mod.esp", 0x00000801, 1),
            ("a=b.esp", 0x00000801, 0),
            ("base.esm", 0x00000820, 0),
            ("mod.esp", 0x00000801, 0),
        ]
    );
    assert!(all_k1[0]
        .source_namespace
        .ptr_eq(&all_k1[1].source_namespace));

    let space_only = doc
        .incoming_references(
            &rev,
            k1,
            &IncomingQuery::new().with_source_namespace(" Mod.esp"),
            None,
        )
        .unwrap();
    assert_eq!(space_only.references.len(), 2);
    assert!(space_only
        .references
        .iter()
        .all(|r| r.source_namespace == " mod.esp"));

    let eq_only = doc
        .incoming_references(
            &rev,
            k1,
            &IncomingQuery::new().with_source_namespace("A=B.esp"),
            None,
        )
        .unwrap();
    assert_eq!(eq_only.references.len(), 1);
    assert_eq!(eq_only.references[0].source_namespace, "a=b.esp");

    let light_page = doc
        .incoming_references_by_key(
            &rev,
            "light.esl",
            0x00000801,
            &IncomingQuery::default(),
            None,
        )
        .unwrap();
    assert_eq!(light_page.target.namespace_class, FormNamespaceClass::Light);
    assert!(light_page.references.is_empty());
    assert!(matches!(
        doc.incoming_references_by_key(
            &rev,
            "light.esl",
            0x00001000,
            &IncomingQuery::default(),
            None
        ),
        Err(Error::FormNotFound)
    ));

    let long_name = format!("{}.esm", "z".repeat(4092));
    assert_eq!(long_name.len(), 4096);
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    let mut long_doc = Document::new(cfg);
    let long_open = long_doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                long_name.clone(),
                long_master_with_flst_bytes(),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let long_page = long_doc
        .incoming_references_by_key(
            &long_open.revision,
            &long_name,
            0x00000801,
            &IncomingQuery::default(),
            None,
        )
        .unwrap();
    assert_eq!(
        long_page.coverage,
        IncomingReferenceCoverage::PartialPhysicalFlst
    );
    assert_eq!(long_page.references.len(), 2);
    assert!(long_page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    assert_eq!(long_page.target.namespace.len(), 4096);
    assert!(long_page.references[0]
        .source_namespace
        .ptr_eq(&long_page.target.namespace));
    assert!(long_page.references[1]
        .source_namespace
        .ptr_eq(&long_page.target.namespace));

    let long_target = long_page.target.handle;
    assert!(matches!(
        long_doc.incoming_references_with_budget(
            &long_open.revision,
            long_target,
            &IncomingQuery::default(),
            None,
            64
        ),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: 64,
            ..
        })
    ));
}
