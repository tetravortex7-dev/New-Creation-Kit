use crate::catalog_tests::{
    base_esm_rich, group, light_esl_bytes, patch_esp_bytes, record, sub, tes4,
};
use crate::{
    AmbiguityReason, CancelControl, Command, CommandOutput, Document, DocumentConfig, Error,
    FormHandle, FourCc, IncomingCursor, IncomingQuery, IncomingReference,
    IncomingReferenceCoverage, IncomingScanStatus, OpenRequest, Phase, PluginInput,
    UsageEvidenceStatus, WinnerOutcome, DEFAULT_INCOMING_FORM_CANDIDATES,
    DEFAULT_INCOMING_PAGE_SIZE, DEFAULT_INCOMING_SLOTS_SCANNED, MAX_FILTER_INPUT_LEN,
    MAX_INCOMING_FORM_CANDIDATES_PER_CALL, MAX_INCOMING_PAGE_SIZE, MAX_INCOMING_SLOTS_PER_CALL,
    MAX_RESULT_ALLOCATION_BYTES,
};
use ck_validate::Scope;

pub(crate) fn collect_all_incoming(
    doc: &Document,
    target: FormHandle,
    query: &IncomingQuery,
) -> (Vec<IncomingReference>, usize, usize) {
    let rev = doc.revision();
    let mut all = Vec::new();
    let mut cursor: Option<IncomingCursor> = None;
    let mut pages = 0usize;
    let mut empty_continuations = 0usize;
    let mut total_forms_scanned = 0usize;
    let mut total_slots_scanned = 0usize;
    loop {
        let page = doc
            .incoming_references(&rev, target, query, cursor.as_ref())
            .unwrap();
        pages += 1;
        assert_eq!(
            page.coverage,
            IncomingReferenceCoverage::PartialPhysicalFlst
        );
        assert!(page.references.len() <= query.page_size);
        assert!(page.forms_scanned <= query.max_form_candidates);
        assert!(page.slots_scanned <= query.max_slots_scanned);
        assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
        assert_eq!(page.target.handle, target);
        total_forms_scanned += page.forms_scanned;
        total_slots_scanned += page.slots_scanned;
        if page.references.is_empty() && page.next_cursor.is_some() {
            empty_continuations += 1;
        }
        all.extend(page.references);
        assert_eq!(page.cumulative_returned, all.len());
        assert_eq!(page.cumulative_forms_scanned, total_forms_scanned);
        assert_eq!(page.cumulative_slots_scanned, total_slots_scanned);
        if page.exhausted {
            assert_eq!(page.scan_status, IncomingScanStatus::Complete);
            assert!(page.next_cursor.is_none());
            break;
        }
        assert_eq!(page.scan_status, IncomingScanStatus::Incomplete);
        let next = page.next_cursor.as_ref().unwrap();
        assert_eq!(next.target_handle(), target);
        assert_eq!(next.next_row(), page.next_row);
        assert_eq!(next.next_slot_index(), page.next_slot_index);
        assert_eq!(next.cumulative_returned(), page.cumulative_returned);
        assert_eq!(
            next.cumulative_forms_scanned(),
            page.cumulative_forms_scanned
        );
        assert_eq!(
            next.cumulative_slots_scanned(),
            page.cumulative_slots_scanned
        );
        cursor = page.next_cursor;
    }
    for pair in all.windows(2) {
        let a = (pair[0].source_canonical_row, pair[0].slot_index);
        let b = (pair[1].source_canonical_row, pair[1].slot_index);
        assert!(a < b, "non-monotonic incoming refs: {a:?} vs {b:?}");
    }
    (all, pages, empty_continuations)
}

fn sparse_rows_plugin(kywd_count: u32) -> Vec<u8> {
    let mut kywds = Vec::with_capacity(kywd_count as usize);
    for i in 0..kywd_count {
        kywds.push(record(b"KYWD", 0x00000801 + i, 0, &[]));
    }
    let flst = record(
        b"FLST",
        0x00000801 + kywd_count,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0x1, kywd_count + 1, &[]),
        group(b"KYWD", &kywds),
        group(b"FLST", &[flst]),
    ]
    .concat()
}

fn huge_single_flst_esp(slot_count: usize, match_positions: &[usize], rare_pos: usize) -> Vec<u8> {
    let mut body = Vec::with_capacity(slot_count * 10);
    for idx in 0..slot_count {
        let raw = if idx == rare_pos {
            0x00001000u32
        } else if match_positions.contains(&idx) {
            0x00000801u32
        } else {
            0x00000810u32
        };
        body.extend(sub(b"LNAM", &raw.to_le_bytes()));
    }
    let flst = record(b"FLST", 0x01000801, 0, &body);
    [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst])].concat()
}

fn assert_all_forms_match_oracle(doc: &mut Document) {
    let handles: Vec<FormHandle> = doc.forms().into_iter().map(|f| f.handle).collect();
    for handle in handles {
        let expected = doc.projected_incoming(handle).unwrap();
        for page_size in [1usize, 2, 3, 100] {
            for max_forms in [1usize, 2, 5, 8_192] {
                for max_slots in [1usize, 2, 5, 8_192] {
                    let query = IncomingQuery::new()
                        .with_page_size(page_size)
                        .with_max_form_candidates(max_forms)
                        .with_max_slots_scanned(max_slots);
                    let (refs, _, _) = collect_all_incoming(doc, handle, &query);
                    let actual: Vec<(FormHandle, usize)> = refs
                        .iter()
                        .map(|r| (r.source_handle, r.slot_index))
                        .collect();
                    assert_eq!(actual, expected, "mismatch for {handle:?} {query:?}");
                }
            }
        }
    }
}

#[test]
fn oracle_equivalence_across_all_forms_bounds_duplicates_edits_and_undo() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();

    assert_all_forms_match_oracle(&mut doc);

    let k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let g1 = doc.find_form("base.esm", 0x00000810).unwrap();
    let own_flst = doc.find_form("patch.esp", 0x00000801).unwrap();

    let (k1_before, _, _) = collect_all_incoming(&doc, k1, &IncomingQuery::default());
    assert_eq!(k1_before.len(), 4);
    assert!(k1_before.iter().all(|r| !r.is_modified));
    assert_eq!(
        k1_before
            .iter()
            .map(|r| (r.source_namespace.as_str(), r.source_local_id, r.slot_index))
            .collect::<Vec<_>>(),
        vec![
            ("base.esm", 0x00000820, 0),
            ("patch.esp", 0x00000801, 0),
            ("patch.esp", 0x00000801, 2),
            ("patch.esp", 0x00000806, 0),
        ]
    );

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: opened.revision,
            form: own_flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    assert_all_forms_match_oracle(&mut doc);

    let (k1_after1, _, _) = collect_all_incoming(&doc, k1, &IncomingQuery::default());
    assert_eq!(k1_after1.len(), 3);
    assert_eq!(
        k1_after1
            .iter()
            .map(|r| (r.source_namespace.as_str(), r.source_local_id, r.slot_index))
            .collect::<Vec<_>>(),
        vec![
            ("base.esm", 0x00000820, 0),
            ("patch.esp", 0x00000801, 2),
            ("patch.esp", 0x00000806, 0),
        ]
    );

    let (g1_after1, _, _) = collect_all_incoming(&doc, g1, &IncomingQuery::default());
    assert_eq!(g1_after1.len(), 3);
    let mod_ref = g1_after1
        .iter()
        .find(|r| r.source_handle == own_flst && r.slot_index == 0)
        .unwrap();
    assert!(mod_ref.is_modified);
    assert_eq!(mod_ref.original_raw, 0x00000801);
    assert_eq!(mod_ref.effective_raw, 0x00000810);

    let CommandOutput::Edited { revision: rev2, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev1,
            form: own_flst,
            index: 2,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    assert_all_forms_match_oracle(&mut doc);

    let CommandOutput::Edited { revision: rev3, .. } =
        doc.execute(Command::Undo { revision: rev2 }).unwrap()
    else {
        panic!("expected undo");
    };
    assert_all_forms_match_oracle(&mut doc);

    let CommandOutput::Edited { .. } = doc.execute(Command::Undo { revision: rev3 }).unwrap()
    else {
        panic!("expected undo");
    };
    assert_all_forms_match_oracle(&mut doc);

    let (g1_undone, _, _) = collect_all_incoming(&doc, g1, &IncomingQuery::default());
    assert_eq!(g1_undone.len(), 2);
    assert!(g1_undone.iter().all(|r| !r.is_modified));
}

#[test]
fn sparse_rare_match_across_more_than_8192_rows_empty_continuation() {
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    cfg.stage_limits.structural_bytes = 64 << 20;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Sparse.esm",
                sparse_rows_plugin(8_500),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let target = doc.find_form("sparse.esm", 0x00000801).unwrap();
    let q = IncomingQuery::default();
    assert_eq!(q.page_size, DEFAULT_INCOMING_PAGE_SIZE);
    assert_eq!(q.max_form_candidates, DEFAULT_INCOMING_FORM_CANDIDATES);
    assert_eq!(q.max_slots_scanned, DEFAULT_INCOMING_SLOTS_SCANNED);

    let p1 = doc.incoming_references(&rev, target, &q, None).unwrap();
    assert_eq!(p1.coverage, IncomingReferenceCoverage::PartialPhysicalFlst);
    assert_eq!(p1.scan_status, IncomingScanStatus::Incomplete);
    assert!(!p1.exhausted);
    assert!(p1.references.is_empty());
    assert_eq!(p1.total_forms_in_document, 8_501);
    assert_eq!(p1.forms_scanned, MAX_INCOMING_FORM_CANDIDATES_PER_CALL);
    assert_eq!(p1.slots_scanned, 0);
    assert_eq!(p1.next_row, MAX_INCOMING_FORM_CANDIDATES_PER_CALL);
    assert_eq!(p1.next_slot_index, 0);
    assert_eq!(p1.cumulative_returned, 0);
    assert_eq!(p1.target.usage, UsageEvidenceStatus::NotSupplied);
    let cursor = p1.next_cursor.as_ref().unwrap();

    let p2 = doc
        .incoming_references(&rev, target, &q, Some(cursor))
        .unwrap();
    assert_eq!(p2.coverage, IncomingReferenceCoverage::PartialPhysicalFlst);
    assert_eq!(p2.scan_status, IncomingScanStatus::Complete);
    assert!(p2.exhausted);
    assert!(p2.next_cursor.is_none());
    assert_eq!(
        p2.forms_scanned,
        8_501 - MAX_INCOMING_FORM_CANDIDATES_PER_CALL
    );
    assert_eq!(p2.slots_scanned, 2);
    assert_eq!(p2.references.len(), 2);
    assert_eq!(p2.references[0].slot_index, 0);
    assert_eq!(p2.references[1].slot_index, 1);
    assert_eq!(p2.references[0].source_local_id, 0x00000801 + 8_500);
    assert_eq!(p2.cumulative_returned, 2);
    assert_eq!(p2.cumulative_forms_scanned, 8_501);
    assert_eq!(p2.cumulative_slots_scanned, 2);
}

#[test]
fn huge_single_flst_more_than_8192_slots_bounded_and_oracle_equivalent() {
    let match_positions = [0usize, 8_191, 8_192, 16_383, 16_384, 16_999];
    let rare_pos = 16_500usize;
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    cfg.stage_limits.structural_bytes = 64 << 20;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory(
                    "Huge.esp",
                    huge_single_flst_esp(17_000, &match_positions, rare_pos),
                    true,
                ),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let h_801 = doc.find_form("base.esm", 0x00000801).unwrap();
    let h_1000 = doc.find_form("base.esm", 0x00001000).unwrap();
    let huge_flst = doc.find_form("huge.esp", 0x00000801).unwrap();

    let expected_801 = doc.projected_incoming(h_801).unwrap();
    assert_eq!(expected_801.len(), 1 + match_positions.len());
    for (page_size, max_forms, max_slots) in [
        (100usize, 8_192usize, 8_192usize),
        (1, 8_192, 8_192),
        (2, 1, 1_024),
        (256, 8_192, 8_192),
    ] {
        let q = IncomingQuery::new()
            .with_page_size(page_size)
            .with_max_form_candidates(max_forms)
            .with_max_slots_scanned(max_slots);
        let (refs, _, _) = collect_all_incoming(&doc, h_801, &q);
        let actual: Vec<(FormHandle, usize)> = refs
            .iter()
            .map(|r| (r.source_handle, r.slot_index))
            .collect();
        assert_eq!(actual, expected_801, "mismatch for {q:?}");
    }

    let q_default = IncomingQuery::default();
    let p1 = doc
        .incoming_references(&rev, h_1000, &q_default, None)
        .unwrap();
    assert!(p1.references.is_empty());
    assert_eq!(p1.scan_status, IncomingScanStatus::Incomplete);
    assert!(!p1.exhausted);
    assert_eq!(p1.slots_scanned, MAX_INCOMING_SLOTS_PER_CALL);
    assert_eq!(p1.next_slot_index, MAX_INCOMING_SLOTS_PER_CALL - 2);
    let c1 = p1.next_cursor.as_ref().unwrap();

    let p2 = doc
        .incoming_references(&rev, h_1000, &q_default, Some(c1))
        .unwrap();
    assert!(p2.references.is_empty());
    assert_eq!(p2.scan_status, IncomingScanStatus::Incomplete);
    assert!(!p2.exhausted);
    assert_eq!(p2.slots_scanned, MAX_INCOMING_SLOTS_PER_CALL);
    assert_eq!(p2.next_slot_index, 2 * MAX_INCOMING_SLOTS_PER_CALL - 2);
    let c2 = p2.next_cursor.as_ref().unwrap();

    let p3 = doc
        .incoming_references(&rev, h_1000, &q_default, Some(c2))
        .unwrap();
    assert_eq!(p3.scan_status, IncomingScanStatus::Complete);
    assert!(p3.exhausted);
    assert!(p3.next_cursor.is_none());
    assert_eq!(p3.references.len(), 1);
    assert_eq!(p3.references[0].source_handle, huge_flst);
    assert_eq!(p3.references[0].slot_index, rare_pos);
    assert_eq!(p3.cumulative_slots_scanned, 17_002);
    assert_eq!(
        doc.projected_incoming(h_1000).unwrap(),
        vec![(huge_flst, rare_pos)]
    );
}

#[test]
fn empty_flst_zero_matches_and_invalid_query_bounds_refused() {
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
    let empty_flst = doc.find_form("patch.esp", 0x00000807).unwrap();

    let page = doc
        .incoming_references(&rev, empty_flst, &IncomingQuery::default(), None)
        .unwrap();
    assert_eq!(
        page.coverage,
        IncomingReferenceCoverage::PartialPhysicalFlst
    );
    assert_eq!(page.scan_status, IncomingScanStatus::Complete);
    assert!(page.exhausted);
    assert!(page.references.is_empty());
    assert!(page.next_cursor.is_none());
    assert_eq!(page.target.scope, Scope::PartialFormList);
    assert_eq!(page.target.usage, UsageEvidenceStatus::NotSupplied);
    assert_eq!(page.forms_scanned, page.total_forms_in_document);
    assert_eq!(page.slots_scanned, 6);

    let bad_queries = [
        IncomingQuery::new().with_page_size(0),
        IncomingQuery::new().with_page_size(MAX_INCOMING_PAGE_SIZE + 1),
        IncomingQuery::new().with_max_form_candidates(0),
        IncomingQuery::new().with_max_form_candidates(MAX_INCOMING_FORM_CANDIDATES_PER_CALL + 1),
        IncomingQuery::new().with_max_slots_scanned(0),
        IncomingQuery::new().with_max_slots_scanned(MAX_INCOMING_SLOTS_PER_CALL + 1),
        IncomingQuery::new().with_source_namespace(""),
        IncomingQuery::new().with_source_namespace("a".repeat(MAX_FILTER_INPUT_LEN + 1)),
        IncomingQuery::new().with_source_namespace("bad\0.esp"),
    ];
    for q in &bad_queries {
        assert!(
            matches!(
                doc.incoming_references(&rev, empty_flst, q, None),
                Err(Error::InvalidQuery(_))
            ),
            "expected InvalidQuery for {q:?}"
        );
    }
}

#[test]
fn explicit_target_scopes_and_strict_missing_builtin_refusal() {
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
    let q = IncomingQuery::default();

    let native_page = doc
        .incoming_references_by_key(&rev, "base.esm", 0x00000801, &q, None)
        .unwrap();
    assert_eq!(
        native_page.coverage,
        IncomingReferenceCoverage::PartialPhysicalFlst
    );
    assert_eq!(native_page.scan_status, IncomingScanStatus::Complete);
    assert_eq!(
        native_page.target.scope,
        Scope::NativeOnly {
            kind: FourCc(*b"KYWD"),
            version: 131
        }
    );
    assert_eq!(native_page.target.usage, UsageEvidenceStatus::NotSupplied);
    assert_eq!(native_page.references.len(), 4);

    let deleted_page = doc
        .incoming_references_by_key(&rev, "base.esm", 0x00000802, &q, None)
        .unwrap();
    assert_eq!(deleted_page.target.scope, Scope::Inactive);
    assert!(matches!(
        deleted_page.target.winner,
        WinnerOutcome::Deleted { .. }
    ));
    assert!(deleted_page.references.is_empty());
    assert_eq!(deleted_page.target.usage, UsageEvidenceStatus::NotSupplied);

    let conflict_page = doc
        .incoming_references_by_key(&rev, "base.esm", 0x00000803, &q, None)
        .unwrap();
    assert_eq!(conflict_page.target.scope, Scope::Inactive);
    assert!(matches!(
        conflict_page.target.winner,
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::ConflictingRecordTypes,
            ..
        }
    ));
    assert!(conflict_page.references.is_empty());

    let ignored_page = doc
        .incoming_references_by_key(&rev, "base.esm", 0x00000804, &q, None)
        .unwrap();
    assert_eq!(ignored_page.target.scope, Scope::Inactive);
    assert!(matches!(
        ignored_page.target.winner,
        WinnerOutcome::AllVersionsIgnored { .. }
    ));
    assert!(ignored_page.references.is_empty());

    let dup_page = doc
        .incoming_references_by_key(&rev, "patch.esp", 0x00000805, &q, None)
        .unwrap();
    assert_eq!(dup_page.target.scope, Scope::Inactive);
    assert!(matches!(
        dup_page.target.winner,
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::DuplicateInSamePlugin,
            ..
        }
    ));
    assert!(dup_page.references.is_empty());

    assert!(matches!(
        doc.incoming_references_by_key(&rev, "base.esm", 0x00000310, &q, None),
        Err(Error::FormNotFound)
    ));

    let builtin_like_flst = record(
        b"FLST",
        0x01000801,
        0,
        &sub(b"LNAM", &0x00000310u32.to_le_bytes()),
    );
    let builtin_like_esp = [
        tes4(0, 1, &[b"Base.esm\0"]),
        group(b"FLST", &[builtin_like_flst]),
    ]
    .concat();
    let err = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("BuiltinRef.esp", builtin_like_esp, false),
            ]),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::OpenFailed {
            phase: Phase::Validate,
            ..
        }
    ));
}
