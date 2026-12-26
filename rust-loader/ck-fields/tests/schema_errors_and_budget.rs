mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, extract_record_view_with_limits, materialize_record,
    reconstruct_body_from_owned, Cardinality, ExtractLimits, FieldError, FieldErrorKind, FieldKind,
    FieldPath, FieldRule, MaterializeBudget, OpaqueBlockReason, OpaqueRetention, OrderConstraint,
    RecordSchema, RemapSafety, SchemaCoverage, SchemaRegistry, SpanSpace, VersionSpec,
    FALLOUT4_INTERNAL_VERSION, FOURCC_DATA, FOURCC_EDID, FOURCC_LCTN, FOURCC_MAST,
};
use ck_format::{walk_plugin, FourCc, Limits, SubrecordPolicy, WalkEvent, FILE_FLAG_ESM};
use ck_io::CancelToken;
use ck_keys::{KeyProfile, SessionGeneration};

const FOURCC_KWDA: FourCc = FourCc(*b"KWDA");
const FOURCC_PNAM: FourCc = FourCc(*b"PNAM");
const FOURCC_FIXD: FourCc = FourCc(*b"FIXD");
const FOURCC_U32F: FourCc = FourCc(*b"U32F");

fn extract_rec1_result(
    registry: &SchemaRegistry,
    record_type: FourCc,
    form_id: u32,
    body: &[u8],
    compressed: bool,
    limits: ExtractLimits,
    cancel: Option<&CancelToken>,
) -> Result<ck_fields::RecordFactsOwned, FieldError> {
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x805), &[], &[]);
    if compressed {
        plugin.extend_from_slice(&common::compressed_record(
            record_type,
            0,
            form_id,
            FALLOUT4_INTERNAL_VERSION,
            body,
        ));
    } else {
        plugin.extend_from_slice(&common::record(
            record_type,
            0,
            form_id,
            FALLOUT4_INTERNAL_VERSION,
            body,
        ));
    }
    let bundle = common::build_bundle(
        &[("Fallout4.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let source = &bundle.sources[0];
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut budget = MaterializeBudget::new(4 * 1024 * 1024);
    let mut out = None;

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(source, &env, None)
                        .unwrap();
                    let res =
                        extract_record_view_with_limits(registry, ctx, &view, &[], limits, cancel)
                            .and_then(|facts| {
                                materialize_record(
                                    &facts,
                                    OpaqueRetention::CopyWithinBudget,
                                    &mut budget,
                                )
                            });
                    out = Some(res);
                }
            }
            Ok(())
        },
    )
    .unwrap();

    out.expect("record 1 visited")
}

#[test]
fn duplicate_missing_order_length_and_compressed_error_span_space() {
    let exp = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let dup_edid_body = [
        common::subrecord(FOURCC_EDID, b"First\0"),
        common::subrecord(FOURCC_EDID, b"Second\0"),
    ]
    .concat();
    let err = extract_rec1_result(
        &exp,
        FOURCC_LCTN,
        0x0000_0800,
        &dup_edid_body,
        false,
        ExtractLimits::default(),
        None,
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        FieldErrorKind::DuplicateFieldNotAllowed { max_occurrences: 1 }
    );
    assert_eq!(err.field_path, Some(FieldPath::root(FOURCC_EDID, 1)));
    assert!(matches!(err.span_space, Some(SpanSpace::SourceFile { .. })));

    let err_compressed = extract_rec1_result(
        &exp,
        FOURCC_LCTN,
        0x0000_0800,
        &dup_edid_body,
        true,
        ExtractLimits::default(),
        None,
    )
    .unwrap_err();
    assert_eq!(
        err_compressed.kind,
        FieldErrorKind::DuplicateFieldNotAllowed { max_occurrences: 1 }
    );
    assert_eq!(err_compressed.offset, Some(12));
    assert!(matches!(
        err_compressed.span_space,
        Some(SpanSpace::DecodedBody { record_seq: 1, .. })
    ));

    let custom = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![
                FieldRule::root(
                    FOURCC_EDID,
                    FieldKind::EditorId,
                    Cardinality::ExactlyOne,
                    OrderConstraint::MustBeFirst,
                ),
                FieldRule::root(
                    FOURCC_U32F,
                    FieldKind::U32,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::ImmediatelyAfter(FOURCC_EDID),
                ),
                FieldRule::root(
                    FOURCC_PNAM,
                    FieldKind::FormIdRef,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    FOURCC_FIXD,
                    FieldKind::FixedBytes { exact_len: 6 },
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    FOURCC_KWDA,
                    FieldKind::FormIdArray,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
            ],
        ))
        .unwrap()
        .build();

    let ok_body = [
        common::subrecord(FOURCC_EDID, b"CompleteLoc\0"),
        common::subrecord(FOURCC_U32F, &42u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0x0000_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_FIXD, &[1, 2, 3, 4, 5, 6]),
        common::subrecord(FOURCC_KWDA, &0x0000_0802u32.to_le_bytes()),
    ]
    .concat();
    let ok = extract_rec1_result(
        &custom,
        FOURCC_LCTN,
        0x0000_0800,
        &ok_body,
        false,
        ExtractLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(ok.remap_safety, RemapSafety::SchemaCovered);
    assert!(ok.remap_safety.allows_remap());
    assert_eq!(reconstruct_body_from_owned(&ok).unwrap(), ok_body);

    let null_pnam_body = [
        common::subrecord(FOURCC_EDID, b"NullRefLoc\0"),
        common::subrecord(FOURCC_PNAM, &0x0000_0000u32.to_le_bytes()),
    ]
    .concat();
    let ok_null = extract_rec1_result(
        &custom,
        FOURCC_LCTN,
        0x0000_0800,
        &null_pnam_body,
        false,
        ExtractLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(ok_null.remap_safety, RemapSafety::SchemaCovered);
    assert!(ok_null.remap_safety.allows_remap());

    let unresolved_ref_body = [
        common::subrecord(FOURCC_EDID, b"UnresolvedRef\0"),
        common::subrecord(FOURCC_PNAM, &0x0500_0801u32.to_le_bytes()),
    ]
    .concat();
    let unresolved_rec = extract_rec1_result(
        &custom,
        FOURCC_LCTN,
        0x0000_0800,
        &unresolved_ref_body,
        false,
        ExtractLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(
        unresolved_rec.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnresolvedFormIdPresent)
    );
    assert!(!unresolved_rec.remap_safety.allows_remap());

    let unresolved_hdr = extract_rec1_result(
        &custom,
        FOURCC_LCTN,
        0xFF00_0001,
        &common::subrecord(FOURCC_EDID, b"DynamicHdr\0"),
        false,
        ExtractLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(
        unresolved_hdr.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnresolvedFormIdPresent)
    );

    let err_missing = extract_rec1_result(
        &custom,
        FOURCC_LCTN,
        0x0000_0800,
        &common::subrecord(FOURCC_KWDA, &0x0000_0801u32.to_le_bytes()),
        false,
        ExtractLimits::default(),
        None,
    )
    .unwrap_err();
    assert_eq!(
        err_missing.kind,
        FieldErrorKind::MissingRequiredField { tag: FOURCC_EDID }
    );

    let not_first = [
        common::subrecord(FOURCC_KWDA, &0x0000_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_EDID, b"Late\0"),
    ]
    .concat();
    assert!(matches!(
        extract_rec1_result(
            &custom,
            FOURCC_LCTN,
            0x0000_0800,
            &not_first,
            false,
            ExtractLimits::default(),
            None
        )
        .unwrap_err()
        .kind,
        FieldErrorKind::FieldOrderViolation { .. }
    ));

    let bad_after = [
        common::subrecord(FOURCC_EDID, b"Ok\0"),
        common::subrecord(FOURCC_PNAM, &0x0000_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_U32F, &1u32.to_le_bytes()),
    ]
    .concat();
    assert!(matches!(
        extract_rec1_result(
            &custom,
            FOURCC_LCTN,
            0x0000_0800,
            &bad_after,
            false,
            ExtractLimits::default(),
            None
        )
        .unwrap_err()
        .kind,
        FieldErrorKind::FieldOrderViolation { .. }
    ));

    for (bad_body, expected_kind) in [
        (
            [
                common::subrecord(FOURCC_EDID, b"Ok\0"),
                common::subrecord(FOURCC_U32F, &[1, 2]),
            ]
            .concat(),
            FieldErrorKind::FieldLengthMismatch {
                expected: 4,
                actual: 2,
            },
        ),
        (
            [
                common::subrecord(FOURCC_EDID, b"Ok\0"),
                common::subrecord(FOURCC_PNAM, &[1, 2, 3]),
            ]
            .concat(),
            FieldErrorKind::FieldLengthMismatch {
                expected: 4,
                actual: 3,
            },
        ),
        (
            [
                common::subrecord(FOURCC_EDID, b"Ok\0"),
                common::subrecord(FOURCC_FIXD, &[1, 2, 3, 4]),
            ]
            .concat(),
            FieldErrorKind::FieldLengthMismatch {
                expected: 6,
                actual: 4,
            },
        ),
        (
            [
                common::subrecord(FOURCC_EDID, b"Ok\0"),
                common::subrecord(FOURCC_KWDA, &[1, 2, 3, 4, 5]),
            ]
            .concat(),
            FieldErrorKind::FieldAlignmentMismatch {
                element_size: 4,
                actual: 5,
            },
        ),
    ] {
        assert_eq!(
            extract_rec1_result(
                &custom,
                FOURCC_LCTN,
                0x0000_0800,
                &bad_body,
                false,
                ExtractLimits::default(),
                None
            )
            .unwrap_err()
            .kind,
            expected_kind
        );
    }
}

#[test]
fn registry_builder_rejects_invalid_and_overlapping_schemas() {
    let overlap = SchemaRegistry::builder()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Range { min: 130, max: 132 },
            SchemaCoverage::Partial,
            vec![],
        ))
        .unwrap()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Exact(131),
            SchemaCoverage::Partial,
            vec![],
        ))
        .unwrap_err();
    assert!(matches!(overlap.kind, FieldErrorKind::InvalidSchema { .. }));

    let bad_range = SchemaRegistry::builder()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Range { min: 135, max: 130 },
            SchemaCoverage::Partial,
            vec![],
        ))
        .unwrap_err();
    assert!(matches!(
        bad_range.kind,
        FieldErrorKind::InvalidSchema { .. }
    ));

    let missing_parent = SchemaRegistry::builder()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Exact(131),
            SchemaCoverage::Partial,
            vec![FieldRule::child(
                FOURCC_MAST,
                FOURCC_DATA,
                FieldKind::U32,
                Cardinality::ZeroOrOne,
                OrderConstraint::Any,
            )],
        ))
        .unwrap_err();
    assert!(matches!(
        missing_parent.kind,
        FieldErrorKind::InvalidSchema { .. }
    ));

    let dup_rule = SchemaRegistry::builder()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Exact(131),
            SchemaCoverage::Partial,
            vec![
                FieldRule::root(
                    FOURCC_EDID,
                    FieldKind::EditorId,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    FOURCC_EDID,
                    FieldKind::EditorId,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
            ],
        ))
        .unwrap_err();
    assert!(matches!(
        dup_rule.kind,
        FieldErrorKind::InvalidSchema { .. }
    ));
}

#[test]
fn materialize_budget_enforces_copied_and_structural_limits_atomically() {
    let mut lctn_body = Vec::new();
    lctn_body.extend_from_slice(&common::subrecord(FOURCC_EDID, b"BudgetTest\0"));
    lctn_body.extend_from_slice(&common::subrecord(FOURCC_PNAM, &[0xAB; 64]));
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &lctn_body,
    ));

    let bundle = common::build_bundle(
        &[("Fallout4.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let source = &bundle.sources[0];
    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(source, &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();

                    let mut tight_copied = MaterializeBudget::new(20);
                    let err = materialize_record(
                        &facts,
                        OpaqueRetention::CopyWithinBudget,
                        &mut tight_copied,
                    )
                    .unwrap_err();
                    assert_eq!(
                        err.kind,
                        FieldErrorKind::MaterializeBudgetExceeded {
                            requested: 75,
                            limit: 20
                        }
                    );
                    assert_eq!(tight_copied.used_bytes(), 0);
                    assert_eq!(tight_copied.used_structural_bytes(), 0);

                    let mut tight_struct = MaterializeBudget::with_limits(1024, 64);
                    let err_struct =
                        materialize_record(&facts, OpaqueRetention::SpanOnly, &mut tight_struct)
                            .unwrap_err();
                    assert!(matches!(
                        err_struct.kind,
                        FieldErrorKind::StructuralBudgetExceeded { limit: 64, .. }
                    ));
                    assert_eq!(tight_struct.used_bytes(), 0);
                    assert_eq!(tight_struct.used_structural_bytes(), 0);

                    let span_only =
                        materialize_record(&facts, OpaqueRetention::SpanOnly, &mut tight_copied)
                            .unwrap();
                    assert_eq!(tight_copied.used_bytes(), 11);
                    assert!(tight_copied.used_structural_bytes() > 0);
                    assert_eq!(reconstruct_body_from_owned(&span_only), None);
                    assert_eq!(span_only.entries()[1].framing().data_span.len, 64);
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn extract_limits_and_cancel_reject_large_fields_and_arrays_before_useless_work() {
    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FourCc(*b"LIM1"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![FieldRule::root(
                FOURCC_KWDA,
                FieldKind::FormIdArray,
                Cardinality::ZeroOrMore,
                OrderConstraint::Any,
            )],
        ))
        .unwrap()
        .build();

    let mut many_subs = Vec::new();
    for i in 0u32..50 {
        many_subs.extend_from_slice(&common::subrecord(
            FOURCC_KWDA,
            &(0x0000_0800 + i).to_le_bytes(),
        ));
    }
    let err_fields = extract_rec1_result(
        &registry,
        FourCc(*b"LIM1"),
        0x0000_0800,
        &many_subs,
        false,
        ExtractLimits {
            max_fields_per_record: 10,
            ..ExtractLimits::default()
        },
        None,
    )
    .unwrap_err();
    assert_eq!(
        err_fields.kind,
        FieldErrorKind::FieldCountLimitExceeded {
            count: 50,
            limit: 10
        }
    );

    let mut big_arr = Vec::with_capacity(400 * 4);
    for i in 0u32..400 {
        big_arr.extend_from_slice(&(0x0000_0800 + i).to_le_bytes());
    }
    let big_body = common::subrecord(FOURCC_KWDA, &big_arr);

    let err_arr = extract_rec1_result(
        &registry,
        FourCc(*b"LIM1"),
        0x0000_0800,
        &big_body,
        false,
        ExtractLimits {
            max_form_refs_per_array: 100,
            ..ExtractLimits::default()
        },
        None,
    )
    .unwrap_err();
    assert_eq!(
        err_arr.kind,
        FieldErrorKind::FormRefLimitExceeded {
            count: 400,
            limit: 100
        }
    );

    let err_total = extract_rec1_result(
        &registry,
        FourCc(*b"LIM1"),
        0x0000_0800,
        &many_subs,
        false,
        ExtractLimits {
            max_form_refs_per_record: 20,
            ..ExtractLimits::default()
        },
        None,
    )
    .unwrap_err();
    assert_eq!(
        err_total.kind,
        FieldErrorKind::FormRefLimitExceeded {
            count: 21,
            limit: 20
        }
    );

    let cancel = CancelToken::new();
    cancel.cancel();
    let err_cancel = extract_rec1_result(
        &registry,
        FourCc(*b"LIM1"),
        0x0000_0800,
        &big_body,
        false,
        ExtractLimits::default(),
        Some(&cancel),
    )
    .unwrap_err();
    assert_eq!(err_cancel.kind, FieldErrorKind::Cancelled);
}

#[test]
fn compressed_record_materialize_budget_errors_report_source_file_span_space() {
    let body = [
        common::subrecord(FOURCC_EDID, b"CompressedBudget\0"),
        common::subrecord(FOURCC_PNAM, &[0xCC; 64]),
    ]
    .concat();
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    plugin.extend_from_slice(&common::compressed_record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let bundle = common::build_bundle(
        &[("CompressedBudget.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let source = &bundle.sources[0];
    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut checked = false;

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(source, &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();
                    assert!(matches!(
                        facts.span_space,
                        SpanSpace::DecodedBody { record_seq: 1, .. }
                    ));
                    let expected_space = SpanSpace::SourceFile {
                        source_generation: view.binding().source_generation,
                        source_instance: view.binding().source_instance,
                    };

                    let mut tight_copied = MaterializeBudget::new(20);
                    let err_copied = materialize_record(
                        &facts,
                        OpaqueRetention::CopyWithinBudget,
                        &mut tight_copied,
                    )
                    .unwrap_err();
                    assert!(matches!(
                        err_copied.kind,
                        FieldErrorKind::MaterializeBudgetExceeded { limit: 20, .. }
                    ));
                    assert_eq!(err_copied.offset, Some(facts.payload_span.offset));
                    assert_eq!(err_copied.span_space, Some(expected_space));
                    assert_eq!(tight_copied.used_bytes(), 0);
                    assert_eq!(tight_copied.used_structural_bytes(), 0);

                    let mut tight_struct = MaterializeBudget::with_limits(1024, 64);
                    let err_struct =
                        materialize_record(&facts, OpaqueRetention::SpanOnly, &mut tight_struct)
                            .unwrap_err();
                    assert!(matches!(
                        err_struct.kind,
                        FieldErrorKind::StructuralBudgetExceeded { limit: 64, .. }
                    ));
                    assert_eq!(err_struct.offset, Some(facts.payload_span.offset));
                    assert_eq!(err_struct.span_space, Some(expected_space));
                    assert_eq!(tight_struct.used_bytes(), 0);
                    assert_eq!(tight_struct.used_structural_bytes(), 0);
                    checked = true;
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(checked);
}
