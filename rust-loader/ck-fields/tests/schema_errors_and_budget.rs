mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, materialize_record, reconstruct_body_from_owned, Cardinality, FieldError,
    FieldErrorKind, FieldKind, FieldPath, FieldRule, MaterializeBudget, OpaqueRetention,
    OrderConstraint, RecordExtractContext, RecordSchema, RemapSafety, SchemaCoverage,
    SchemaRegistry, VersionSpec, FALLOUT4_INTERNAL_VERSION, FOURCC_DATA, FOURCC_EDID, FOURCC_LCTN,
    FOURCC_MAST,
};
use ck_format::{walk_plugin, FourCc, Limits, SubrecordPolicy, WalkEvent, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, SessionGeneration};

const FOURCC_KWDA: FourCc = FourCc(*b"KWDA");
const FOURCC_PNAM: FourCc = FourCc(*b"PNAM");
const FOURCC_FIXD: FourCc = FourCc(*b"FIXD");
const FOURCC_U32F: FourCc = FourCc(*b"U32F");

fn extract_rec1_result(
    registry: &SchemaRegistry,
    record_type: FourCc,
    body: &[u8],
) -> Result<ck_fields::RecordFactsOwned, FieldError> {
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x805), &[], &[]);
    plugin.extend_from_slice(&common::record(
        record_type,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        body,
    ));
    let (session, keys) = common::build_session(
        &[("Fallout4.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let resolver = session.plugin_resolver(&keys[0]).unwrap();
    let source = common::memory_source(plugin.clone(), 1);
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut budget = MaterializeBudget::new(1024 * 1024);
    let mut out = None;

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&source, &env, None)
                        .unwrap();
                    let res = extract_record_view(
                        registry,
                        &session,
                        resolver,
                        &view,
                        RecordExtractContext::new(false, &[]),
                    )
                    .and_then(|facts| {
                        materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut budget)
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
fn duplicate_missing_order_and_length_errors_report_exact_field_context() {
    let proven = SchemaRegistry::fallout4_proven();
    let dup_edid_body = [
        common::subrecord(FOURCC_EDID, b"First\0"),
        common::subrecord(FOURCC_EDID, b"Second\0"),
    ]
    .concat();
    let err = extract_rec1_result(&proven, FOURCC_LCTN, &dup_edid_body).unwrap_err();
    assert_eq!(
        err.kind,
        FieldErrorKind::DuplicateFieldNotAllowed { max_occurrences: 1 }
    );
    assert_eq!(err.field_path, Some(FieldPath::root(FOURCC_EDID, 1)));

    let custom = SchemaRegistry::builder()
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
    let ok = extract_rec1_result(&custom, FOURCC_LCTN, &ok_body).unwrap();
    assert_eq!(ok.remap_safety, RemapSafety::SchemaCovered);
    assert!(ok.remap_safety.allows_remap());
    assert_eq!(reconstruct_body_from_owned(&ok).unwrap(), ok_body);

    let err_missing = extract_rec1_result(
        &custom,
        FOURCC_LCTN,
        &common::subrecord(FOURCC_KWDA, &0x0000_0801u32.to_le_bytes()),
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
    let err_first = extract_rec1_result(&custom, FOURCC_LCTN, &not_first).unwrap_err();
    assert!(matches!(
        err_first.kind,
        FieldErrorKind::FieldOrderViolation { .. }
    ));

    let bad_after = [
        common::subrecord(FOURCC_EDID, b"Ok\0"),
        common::subrecord(FOURCC_PNAM, &0x0000_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_U32F, &1u32.to_le_bytes()),
    ]
    .concat();
    let err_after = extract_rec1_result(&custom, FOURCC_LCTN, &bad_after).unwrap_err();
    assert!(matches!(
        err_after.kind,
        FieldErrorKind::FieldOrderViolation { .. }
    ));

    let bad_u32 = [
        common::subrecord(FOURCC_EDID, b"Ok\0"),
        common::subrecord(FOURCC_U32F, &[1, 2]),
    ]
    .concat();
    assert_eq!(
        extract_rec1_result(&custom, FOURCC_LCTN, &bad_u32)
            .unwrap_err()
            .kind,
        FieldErrorKind::FieldLengthMismatch {
            expected: 4,
            actual: 2
        }
    );

    let bad_ref = [
        common::subrecord(FOURCC_EDID, b"Ok\0"),
        common::subrecord(FOURCC_PNAM, &[1, 2, 3]),
    ]
    .concat();
    assert_eq!(
        extract_rec1_result(&custom, FOURCC_LCTN, &bad_ref)
            .unwrap_err()
            .kind,
        FieldErrorKind::FieldLengthMismatch {
            expected: 4,
            actual: 3
        }
    );

    let bad_fixed = [
        common::subrecord(FOURCC_EDID, b"Ok\0"),
        common::subrecord(FOURCC_FIXD, &[1, 2, 3, 4]),
    ]
    .concat();
    assert_eq!(
        extract_rec1_result(&custom, FOURCC_LCTN, &bad_fixed)
            .unwrap_err()
            .kind,
        FieldErrorKind::FieldLengthMismatch {
            expected: 6,
            actual: 4
        }
    );

    let bad_align = [
        common::subrecord(FOURCC_EDID, b"Ok\0"),
        common::subrecord(FOURCC_KWDA, &[1, 2, 3, 4, 5]),
    ]
    .concat();
    assert_eq!(
        extract_rec1_result(&custom, FOURCC_LCTN, &bad_align)
            .unwrap_err()
            .kind,
        FieldErrorKind::FieldAlignmentMismatch {
            element_size: 4,
            actual: 5
        }
    );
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
fn materialize_budget_enforces_limit_and_rolls_back_on_error() {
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

    let (session, keys) = common::build_session(
        &[("Fallout4.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let resolver = session.plugin_resolver(&keys[0]).unwrap();
    let source = common::memory_source(plugin.clone(), 1);
    let registry = SchemaRegistry::fallout4_proven();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&source, &env, None)
                        .unwrap();
                    let facts = extract_record_view(
                        &registry,
                        &session,
                        resolver,
                        &view,
                        RecordExtractContext::new(false, &[]),
                    )
                    .unwrap();

                    let mut tight_budget = MaterializeBudget::new(20);
                    let err = materialize_record(
                        &facts,
                        OpaqueRetention::CopyWithinBudget,
                        &mut tight_budget,
                    )
                    .unwrap_err();
                    assert_eq!(
                        err.kind,
                        FieldErrorKind::MaterializeBudgetExceeded {
                            requested: 75,
                            limit: 20
                        }
                    );
                    assert_eq!(tight_budget.used_bytes(), 0);

                    let span_only =
                        materialize_record(&facts, OpaqueRetention::SpanOnly, &mut tight_budget)
                            .unwrap();
                    assert_eq!(tight_budget.used_bytes(), 11);
                    assert_eq!(reconstruct_body_from_owned(&span_only), None);
                    assert_eq!(span_only.entries()[1].framing().data_span.len, 64);
                }
            }
            Ok(())
        },
    )
    .unwrap();
}
