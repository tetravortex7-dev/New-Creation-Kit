use crate::catalog_tests::{base_esm_rich, group, light_esl_bytes, record, sub, tes4};
use crate::redo_tests::{exec_replace, exec_undo, slot_raws};
use crate::{
    CancelControl, Document, DocumentConfig, Error, FormHandle, FormNamespaceClass,
    FormTypeSummary, FourCc, InspectorProjection, OpenRequest, PendingChangesCoverage,
    PendingChangesCursor, PendingChangesPage, PendingChangesQuery, PendingSlotChange, PluginInput,
    ProvenEditorIdStatus, Scope, SlotRange, SlotTargetOrigin, UsageEvidenceStatus,
    DEFAULT_PENDING_CHANGES_PAGE_SIZE, MAX_FILTER_INPUT_LEN, MAX_PENDING_CHANGES_PAGE_SIZE,
    MAX_RESULT_ALLOCATION_BYTES,
};
use std::mem::size_of;

pub(crate) fn multi_form_esp_bytes(include_light_master: bool) -> Vec<u8> {
    let mut masters: Vec<&[u8]> = vec![b"Base.esm\0"];
    let light_slot_raw = if include_light_master {
        masters.push(b"Light.esl\0");
        0x01000801u32
    } else {
        0x00000802u32
    };
    let own_high = (masters.len() as u32) << 24;
    let flst_a = record(
        b"FLST",
        own_high | 0x00000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &light_slot_raw.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        own_high | 0x00000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    [tes4(0, 2, &masters), group(b"FLST", &[flst_a, flst_b])].concat()
}

fn many_forms_esp_bytes(form_count: u32, slots_per_form: usize) -> Vec<u8> {
    let mut records = Vec::with_capacity(form_count as usize);
    for i in 0..form_count {
        let mut body = Vec::with_capacity(slots_per_form * 10);
        for s in 0..slots_per_form {
            let raw = if s + 1 == slots_per_form {
                0x00000810u32
            } else {
                0x00000801u32
            };
            body.extend(sub(b"LNAM", &raw.to_le_bytes()));
        }
        records.push(record(b"FLST", 0x01000801 + i, 0, &body));
    }
    [
        tes4(0, form_count, &[b"Base.esm\0"]),
        group(b"FLST", &records),
    ]
    .concat()
}

pub(crate) fn collect_all_pending_changes(
    doc: &Document,
    query: &PendingChangesQuery,
) -> (Vec<PendingSlotChange>, usize, PendingChangesPage) {
    let rev = doc.revision();
    let mut all = Vec::new();
    let mut cursor: Option<PendingChangesCursor> = None;
    let mut pages = 0usize;
    let last_page = loop {
        let page = doc.pending_changes(&rev, query, cursor.as_ref()).unwrap();
        pages += 1;
        assert_eq!(
            page.coverage,
            PendingChangesCoverage::PartialActiveOwnFlstLnam
        );
        assert_eq!(page.is_dirty, doc.is_dirty());
        assert_eq!(page.total_changed_slots, doc.changes().len());
        assert!(page.changes.len() <= query.page_size);
        assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
        all.extend(page.changes.clone());
        assert_eq!(page.cumulative_returned, all.len());
        if page.exhausted {
            assert!(page.next_cursor.is_none());
            break page;
        }
        let next = page.next_cursor.as_ref().unwrap();
        assert_eq!(next.generation(), rev.generation());
        assert_eq!(next.edit_sequence(), rev.edit_sequence());
        assert_eq!(next.next_index(), page.next_index);
        assert_eq!(next.cumulative_returned(), page.cumulative_returned);
        cursor = page.next_cursor.clone();
    };
    for pair in all.windows(2) {
        let a = (pair[0].source_canonical_row, pair[0].slot_index);
        let b = (pair[1].source_canonical_row, pair[1].slot_index);
        assert!(a < b, "non-monotonic pending changes: {a:?} vs {b:?}");
    }
    (all, pages, last_page)
}

#[test]
fn clean_open_document_read_only_and_active_returns_empty_exact_coverage() {
    let mut doc = Document::new(DocumentConfig::default());
    let ro = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", multi_form_esp_bytes(false), false),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let ro_page = doc
        .pending_changes(&ro.revision, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(
        ro_page.coverage,
        PendingChangesCoverage::PartialActiveOwnFlstLnam
    );
    assert!(!ro_page.is_dirty);
    assert!(ro_page.active_plugin.is_none());
    assert_eq!(ro_page.total_changed_forms, 0);
    assert_eq!(ro_page.total_changed_slots, 0);
    assert_eq!(ro_page.start_index, 0);
    assert_eq!(ro_page.next_index, 0);
    assert_eq!(ro_page.cumulative_returned, 0);
    assert!(ro_page.changes.is_empty());
    assert!(ro_page.exhausted);
    assert!(ro_page.next_cursor.is_none());
    assert!(ro_page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);

    let active = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", multi_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let active_page = doc
        .pending_changes(&active.revision, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(
        active_page.coverage,
        PendingChangesCoverage::PartialActiveOwnFlstLnam
    );
    assert!(!active_page.is_dirty);
    assert_eq!(active_page.active_plugin.as_deref(), Some("mod.esp"));
    assert_eq!(active_page.total_changed_forms, 0);
    assert_eq!(active_page.total_changed_slots, 0);
    assert!(active_page.changes.is_empty());
    assert!(active_page.exhausted);
    assert!(active_page.next_cursor.is_none());
}

#[test]
fn exact_oracle_comparison_against_changes_and_slot_projections_across_multiple_forms() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory("Mod.esp", multi_form_esp_bytes(true), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let base_g1 = doc.find_form("base.esm", 0x00000810).unwrap();
    let base_f1 = doc.find_form("base.esm", 0x00000820).unwrap();
    let light_k1 = doc.find_form("light.esl", 0x00000801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &opened.revision, flst_b, 1, 0);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_a, 2, 1);
    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst_a, 0, 2);
    let (rev4, _, _) = exec_replace(&mut doc, &rev3, flst_b, 0, 1);

    let raw_changes = doc.changes().to_vec();
    assert_eq!(raw_changes.len(), 4);

    for page_size in [1usize, 2, 3, 4, DEFAULT_PENDING_CHANGES_PAGE_SIZE] {
        let query = PendingChangesQuery::new().with_page_size(page_size);
        let (rows, _, last_page) = collect_all_pending_changes(&doc, &query);
        assert_eq!(rows.len(), raw_changes.len());
        assert_eq!(last_page.total_changed_forms, 2);
        assert_eq!(last_page.total_changed_slots, 4);
        assert!(last_page.is_dirty);
        let active_name = last_page.active_plugin.as_ref().unwrap();
        assert_eq!(active_name.as_str(), "mod.esp");

        for (item, raw) in rows.iter().zip(&raw_changes) {
            assert_eq!(item.source_handle, raw.form);
            assert_eq!(item.source_version, raw.version);
            assert_eq!(item.slot_index, raw.index);
            assert_eq!(item.file_offset, raw.file_offset);
            assert_eq!(item.before.raw, raw.before.raw);
            assert_eq!(item.after.raw, raw.after.raw);
            assert_eq!(item.before.version, raw.before.target.physical());
            assert_eq!(item.after.version, raw.after.target.physical());
            assert!(item.source_namespace.ptr_eq(active_name));
            assert_eq!(item.source_namespace_class, FormNamespaceClass::Regular);
            assert_eq!(
                item.source_form_type,
                FormTypeSummary::Uniform(FourCc(*b"FLST"))
            );
            assert_eq!(item.source_scope, Scope::PartialFormList);
            assert_eq!(
                item.source_editor_id,
                ProvenEditorIdStatus::UnavailableNotInSchema
            );
        }

        let r0 = &rows[0];
        assert_eq!((r0.source_handle, r0.slot_index), (flst_a, 0));
        assert_eq!(r0.before.origin, SlotTargetOrigin::Physical);
        assert_eq!(r0.before.handle, Some(base_k1));
        assert_eq!(r0.before.namespace, "base.esm");
        assert_eq!(r0.before.namespace_class, FormNamespaceClass::Regular);
        assert_eq!(r0.before.local_id, 0x00000801);
        assert_eq!(r0.before.record_type, FourCc(*b"KYWD"));
        assert_eq!(
            r0.before.scope,
            Some(Scope::NativeOnly {
                kind: FourCc(*b"KYWD"),
                version: 131
            })
        );
        assert_eq!(r0.before.usage, Some(UsageEvidenceStatus::NotSupplied));
        assert_eq!(
            r0.before.editor_id,
            ProvenEditorIdStatus::UnavailableOpaqueRecord
        );
        assert_eq!(r0.after.origin, SlotTargetOrigin::Physical);
        assert_eq!(r0.after.handle, Some(light_k1));
        assert_eq!(r0.after.namespace, "light.esl");
        assert_eq!(r0.after.namespace_class, FormNamespaceClass::Light);
        assert_eq!(r0.after.local_id, 0x00000801);
        assert_eq!(r0.after.record_type, FourCc(*b"KYWD"));
        assert_eq!(
            r0.after.scope,
            Some(Scope::NativeOnly {
                kind: FourCc(*b"KYWD"),
                version: 131
            })
        );
        assert_eq!(r0.after.usage, Some(UsageEvidenceStatus::NotSupplied));
        assert_eq!(
            r0.after.editor_id,
            ProvenEditorIdStatus::UnavailableOpaqueRecord
        );

        let r1 = &rows[1];
        assert_eq!((r1.source_handle, r1.slot_index), (flst_a, 2));
        assert_eq!(r1.before.handle, Some(light_k1));
        assert_eq!(r1.after.handle, Some(base_g1));
        assert_eq!(r1.after.record_type, FourCc(*b"GLOB"));

        let r2 = &rows[2];
        assert_eq!((r2.source_handle, r2.slot_index), (flst_b, 0));
        assert_eq!(r2.before.handle, Some(base_f1));
        assert_eq!(r2.before.record_type, FourCc(*b"FLST"));
        assert_eq!(r2.before.scope, Some(Scope::PartialFormList));
        assert_eq!(
            r2.before.editor_id,
            ProvenEditorIdStatus::UnavailableNotInSchema
        );
        assert_eq!(r2.after.handle, Some(base_k1));

        let r3 = &rows[3];
        assert_eq!((r3.source_handle, r3.slot_index), (flst_b, 1));
        assert_eq!(r3.before.handle, Some(base_k1));
        assert_eq!(r3.after.handle, Some(base_f1));
        assert_eq!(r3.after.scope, Some(Scope::PartialFormList));
    }

    for form in [flst_a, flst_b] {
        let projected = slot_raws(&mut doc, form);
        let inspected = doc.inspect_form(&rev4, form, SlotRange::default()).unwrap();
        let InspectorProjection::PartialFormList(flst_page) = inspected.projection else {
            panic!("expected PartialFormList");
        };
        let (rows, _, _) = collect_all_pending_changes(&doc, &PendingChangesQuery::default());
        for slot in &flst_page.slots {
            assert_eq!(slot.effective_raw, projected[slot.index]);
            let matching = rows
                .iter()
                .find(|c| c.source_handle == form && c.slot_index == slot.index);
            assert_eq!(matching.is_some(), slot.is_modified);
            if let Some(c) = matching {
                assert_eq!(c.before.raw, slot.original_raw);
                assert_eq!(c.after.raw, slot.effective_raw);
                assert_eq!(c.after.handle, slot.target_handle);
                assert_eq!(c.after.namespace, slot.target_namespace);
                assert_eq!(c.after.local_id, slot.target_local_id);
                assert_eq!(c.after.record_type, slot.target_type);
                assert_eq!(c.after.editor_id, slot.target_editor_id);
            }
        }
    }
}

#[test]
fn duplicate_slot_edits_coalesced_and_reverted_original_returns_clean() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", multi_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &opened.revision, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_a, 0, 2);
    assert_eq!(doc.undo_depth(), 2);

    let p2 = doc
        .pending_changes(&rev2, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(p2.is_dirty);
    assert_eq!(p2.total_changed_forms, 1);
    assert_eq!(p2.total_changed_slots, 1);
    assert_eq!(p2.changes.len(), 1);
    assert_eq!(p2.changes[0].slot_index, 0);
    assert_eq!(p2.changes[0].before.raw, 0x00000801);
    assert_eq!(p2.changes[0].after.raw, 0x00000802);

    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst_a, 1, 2);
    let p3 = doc
        .pending_changes(&rev3, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(p3.total_changed_forms, 1);
    assert_eq!(p3.total_changed_slots, 2);
    assert_eq!(
        p3.changes
            .iter()
            .map(|c| (c.slot_index, c.before.raw, c.after.raw))
            .collect::<Vec<_>>(),
        vec![(0, 0x801, 0x802), (1, 0x810, 0x802)]
    );

    let (rev4, _, _) = exec_replace(&mut doc, &rev3, flst_a, 0, 0);
    let p4 = doc
        .pending_changes(&rev4, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(p4.is_dirty);
    assert_eq!(p4.total_changed_forms, 1);
    assert_eq!(p4.total_changed_slots, 1);
    assert_eq!(p4.changes.len(), 1);
    assert_eq!(p4.changes[0].slot_index, 1);

    let (rev5, _, _) = exec_replace(&mut doc, &rev4, flst_a, 1, 1);
    let p5 = doc
        .pending_changes(&rev5, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(!p5.is_dirty);
    assert_eq!(p5.total_changed_forms, 0);
    assert_eq!(p5.total_changed_slots, 0);
    assert!(p5.changes.is_empty());
    assert!(p5.exhausted);
    assert!(p5.next_cursor.is_none());
    assert_eq!(doc.undo_depth(), 5);
}

#[test]
fn pagination_default_100_max_256_last_page_bounds_and_result_budget() {
    let mut cfg = DocumentConfig::default();
    cfg.history_limit = 260;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Bulk.esp", many_forms_esp_bytes(26, 11), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let forms: Vec<FormHandle> = (0..26u32)
        .map(|i| doc.find_form("bulk.esp", 0x00000801 + i).unwrap())
        .collect();

    let mut rev = opened.revision;
    let mut applied = 0usize;
    for &form in &forms {
        for slot in 0..10usize {
            if applied == 257 {
                break;
            }
            let (next_rev, _, _) = exec_replace(&mut doc, &rev, form, slot, 10);
            rev = next_rev;
            applied += 1;
        }
    }
    assert_eq!(applied, 257);
    assert_eq!(doc.changes().len(), 257);

    let bad_queries = [
        PendingChangesQuery::new().with_page_size(0),
        PendingChangesQuery::new().with_page_size(MAX_PENDING_CHANGES_PAGE_SIZE + 1),
        PendingChangesQuery::new().with_namespace(""),
        PendingChangesQuery::new().with_namespace("a".repeat(MAX_FILTER_INPUT_LEN + 1)),
        PendingChangesQuery::new().with_namespace("bad\0.esp"),
        PendingChangesQuery::new().with_namespace("bad\n.esp"),
    ];
    for q in &bad_queries {
        assert!(
            matches!(
                doc.pending_changes(&rev, q, None),
                Err(Error::InvalidQuery(_))
            ),
            "expected InvalidQuery for {q:?}"
        );
    }

    let default_q = PendingChangesQuery::default();
    assert_eq!(default_q.page_size, DEFAULT_PENDING_CHANGES_PAGE_SIZE);
    let p1 = doc.pending_changes(&rev, &default_q, None).unwrap();
    assert_eq!(p1.changes.len(), 100);
    assert_eq!(p1.total_changed_forms, 26);
    assert_eq!(p1.total_changed_slots, 257);
    assert_eq!(p1.start_index, 0);
    assert_eq!(p1.next_index, 100);
    assert_eq!(p1.cumulative_returned, 100);
    assert!(!p1.exhausted);
    let c1 = p1.next_cursor.as_ref().unwrap();

    let p2 = doc.pending_changes(&rev, &default_q, Some(c1)).unwrap();
    assert_eq!(p2.changes.len(), 100);
    assert_eq!(p2.start_index, 100);
    assert_eq!(p2.next_index, 200);
    assert_eq!(p2.cumulative_returned, 200);
    assert!(!p2.exhausted);
    let c2 = p2.next_cursor.as_ref().unwrap();

    let p3 = doc.pending_changes(&rev, &default_q, Some(c2)).unwrap();
    assert_eq!(p3.changes.len(), 57);
    assert_eq!(p3.start_index, 200);
    assert_eq!(p3.next_index, 257);
    assert_eq!(p3.cumulative_returned, 257);
    assert!(p3.exhausted);
    assert!(p3.next_cursor.is_none());

    let (all_default, default_pages, _) = collect_all_pending_changes(&doc, &default_q);
    assert_eq!(default_pages, 3);
    assert_eq!(all_default.len(), 257);
    for (item, raw) in all_default.iter().zip(doc.changes()) {
        assert_eq!((item.source_handle, item.slot_index), (raw.form, raw.index));
    }

    let max_q = PendingChangesQuery::new().with_page_size(MAX_PENDING_CHANGES_PAGE_SIZE);
    let m1 = doc.pending_changes(&rev, &max_q, None).unwrap();
    assert_eq!(m1.changes.len(), 256);
    assert!(!m1.exhausted);
    let m2 = doc
        .pending_changes(&rev, &max_q, m1.next_cursor.as_ref())
        .unwrap();
    assert_eq!(m2.changes.len(), 1);
    assert!(m2.exhausted);
    assert!(m2.next_cursor.is_none());
    assert_eq!(m2.cumulative_returned, 257);

    let (rev_256, _, _) = exec_undo(&mut doc, &rev);
    let exact_single = doc.pending_changes(&rev_256, &max_q, None).unwrap();
    assert_eq!(exact_single.changes.len(), 256);
    assert_eq!(exact_single.total_changed_forms, 26);
    assert_eq!(exact_single.total_changed_slots, 256);
    assert!(exact_single.exhausted);
    assert!(exact_single.next_cursor.is_none());

    let half_q = PendingChangesQuery::new().with_page_size(128);
    let h1 = doc.pending_changes(&rev_256, &half_q, None).unwrap();
    assert_eq!(h1.changes.len(), 128);
    assert!(!h1.exhausted);
    let h2 = doc
        .pending_changes(&rev_256, &half_q, h1.next_cursor.as_ref())
        .unwrap();
    assert_eq!(h2.changes.len(), 128);
    assert!(h2.exhausted);
    assert!(h2.next_cursor.is_none());
    assert_eq!(h2.cumulative_returned, 256);

    assert!(matches!(
        doc.pending_changes_with_budget(&rev_256, &default_q, None, 64),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: 64,
            ..
        })
    ));
    let tiny_row_budget = size_of::<PendingChangesPage>() + 1;
    let Err(Error::ResultBudgetExceeded { budget_bytes, .. }) =
        doc.pending_changes_with_budget(&rev_256, &default_q, None, tiny_row_budget)
    else {
        panic!("expected ResultBudgetExceeded");
    };
    assert_eq!(budget_bytes, tiny_row_budget);
}
