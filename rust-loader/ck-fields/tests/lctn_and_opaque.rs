mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, materialize_record, reconstruct_body_from_owned,
    reconstruct_body_from_view, Cardinality, FieldEntryView, FieldErrorKind, FieldKind, FieldPath,
    FieldPathSegment, FieldRule, FieldValueView, MaterializeBudget, OpaqueBlockReason,
    OpaqueRetention, OrderConstraint, RecordBodyView, RecordFormIdFact, RecordSchema, RemapSafety,
    SchemaCoverage, SchemaMatch, SchemaRegistry, SchemaRegistryBuilder, SpanSpace, VersionSpec,
    FALLOUT4_INTERNAL_VERSION, FOURCC_DATA, FOURCC_EDID, FOURCC_HEDR, FOURCC_LCTN, FOURCC_MAST,
    FOURCC_TES4,
};
use ck_format::{
    walk_plugin, FourCc, Limits, SubrecordPolicy, WalkEvent, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED,
};
use ck_keys::{KeyProfile, SessionGeneration};

const FOURCC_CNAM: FourCc = FourCc(*b"CNAM");
const FOURCC_FULL: FourCc = FourCc(*b"FULL");
const FOURCC_PNAM: FourCc = FourCc(*b"PNAM");
const FOURCC_MNAM: FourCc = FourCc(*b"MNAM");
const FOURCC_MISC: FourCc = FourCc(*b"MISC");

fn extract_all_direct(
    plugin_name: &str,
    bytes: &[u8],
    registry: &SchemaRegistry,
    decode_limits: DecodeLimits,
) -> Vec<(Vec<u8>, ck_fields::RecordFactsOwned)> {
    let bundle = common::build_bundle(
        &[(plugin_name, 1, bytes)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let source = &bundle.sources[0];
    let mut decoder = RecordDecoder::new(decode_limits).unwrap();
    let mut budget = MaterializeBudget::new(1024 * 1024);
    let mut out = Vec::new();

    walk_plugin(
        bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |event| {
            if let WalkEvent::Record(rec) = event {
                let env = VerifiedRecordEnvelope::from_memory_source(source, &rec).unwrap();
                let view = decoder
                    .decode_from_memory_source(source, &env, None)
                    .unwrap();
                let facts = extract_record_view(registry, ctx, &view, &[]).unwrap();
                assert_eq!(reconstruct_body_from_view(&facts), view.body());
                let owned =
                    materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut budget)
                        .unwrap();
                assert_eq!(reconstruct_body_from_owned(&owned).unwrap(), view.body());
                out.push((view.body().to_vec(), owned));
            }
            Ok(())
        },
    )
    .unwrap();

    out
}

#[test]
fn default_proven_registry_claims_only_tes4_and_keeps_lctn_opaque_while_experimental_is_explicit() {
    let proven = SchemaRegistry::fallout4_proven();
    assert_eq!(proven.schema_count(), 1);

    assert!(matches!(
        proven.lookup(FOURCC_TES4, 131),
        SchemaMatch::Known(s) if s.coverage == SchemaCoverage::Partial
    ));
    assert!(matches!(
        proven.lookup(FOURCC_TES4, 0),
        SchemaMatch::Known(_)
    ));
    assert_eq!(
        proven.lookup(FOURCC_LCTN, FALLOUT4_INTERNAL_VERSION),
        SchemaMatch::UnknownRecordType
    );
    assert_eq!(
        proven.lookup(FOURCC_MISC, 131),
        SchemaMatch::UnknownRecordType
    );

    let experimental = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    assert_eq!(experimental.schema_count(), 2);
    assert!(matches!(
        experimental.lookup(FOURCC_LCTN, FALLOUT4_INTERNAL_VERSION),
        SchemaMatch::Known(s) if s.coverage == SchemaCoverage::Partial && s.rules.len() == 1
    ));
    assert_eq!(
        experimental.lookup(FOURCC_LCTN, 130),
        SchemaMatch::UnknownRecordVersion {
            internal_version: 130
        }
    );
    assert_eq!(
        experimental.lookup(FOURCC_LCTN, 132),
        SchemaMatch::UnknownRecordVersion {
            internal_version: 132
        }
    );

    let merged = SchemaRegistry::builder()
        .with_schema(RecordSchema::new(
            FOURCC_MISC,
            VersionSpec::Exact(131),
            SchemaCoverage::Partial,
            vec![],
        ))
        .unwrap()
        .with_fallout4_proven()
        .unwrap()
        .build();
    assert_eq!(merged.schema_count(), 2);
    assert!(matches!(
        merged.lookup(FOURCC_MISC, 131),
        SchemaMatch::Known(_)
    ));
    assert!(matches!(
        merged.lookup(FOURCC_TES4, 131),
        SchemaMatch::Known(_)
    ));

    let dup_proven = SchemaRegistryBuilder::from_fallout4_proven()
        .with_fallout4_proven()
        .unwrap_err();
    assert!(matches!(
        dup_proven.kind,
        FieldErrorKind::InvalidSchema { .. }
    ));
}

#[test]
fn default_proven_registry_preserves_lctn_v131_physically_opaque_without_claiming_edid_cardinality()
{
    let body = [
        common::subrecord(FOURCC_EDID, b"First\0"),
        common::subrecord(FOURCC_EDID, b"Second\0"),
        common::subrecord(FOURCC_PNAM, &0x0100_1801u32.to_le_bytes()),
    ]
    .concat();
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let records = extract_all_direct(
        "Fallout4.esm",
        &plugin,
        &SchemaRegistry::fallout4_proven(),
        DecodeLimits::strict_subrecords(),
    );
    assert_eq!(records.len(), 2);
    let (_, lctn) = &records[1];
    assert_eq!(lctn.editor_id(), None);
    assert_eq!(lctn.entries().len(), 0);
    assert_eq!(lctn.form_references().count(), 0);
    assert_eq!(
        lctn.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnknownRecordType)
    );
    assert_eq!(
        lctn.form_id
            .as_form()
            .unwrap()
            .stable_key()
            .unwrap()
            .local()
            .raw(),
        0x800
    );
    assert_eq!(reconstruct_body_from_owned(lctn).unwrap(), body);
}

#[test]
fn tes4_hedr_mast_data_and_unknown_subrecords_preserve_paths_spans_and_bytes() {
    let master_a = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let master_b = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);

    let extra = common::subrecord(FOURCC_CNAM, b"AuthorName\0");
    let hedr = common::default_hedr(5, 0x900);
    let plugin = common::tes4_record(
        0,
        hedr,
        &[
            (b"Fallout4.esm\0", Some(0x1122_3344_5566_7788)),
            (b"DLCRobot.esm\0", None),
        ],
        &extra,
    );

    let bundle = common::build_bundle(
        &[
            ("Fallout4.esm", 1, &master_a),
            ("DLCRobot.esm", 2, &master_b),
            ("Mod.esp", 3, &plugin),
        ],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[2])
        .unwrap();
    let source = &bundle.sources[2];
    let registry = SchemaRegistry::fallout4_proven();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                let env = VerifiedRecordEnvelope::from_memory_source(source, &rec).unwrap();
                let view = decoder
                    .decode_from_memory_source(source, &env, None)
                    .unwrap();
                let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();

                assert_eq!(facts.form_id, RecordFormIdFact::FileHeader { raw: 0 });
                assert_eq!(facts.hedr(), Some(hedr));
                assert_eq!(
                    facts.remap_safety,
                    RemapSafety::OpaqueBlocked(OpaqueBlockReason::OpaqueFieldPresent)
                );
                assert_eq!(reconstruct_body_from_view(&facts), view.body());

                let entries = facts.entries();
                assert_eq!(entries.len(), 5);
                assert_eq!(entries[0].path(), FieldPath::root(FOURCC_HEDR, 0));
                assert_eq!(entries[1].path(), FieldPath::root(FOURCC_MAST, 0));
                assert_eq!(
                    entries[2].path(),
                    FieldPath::from_parent_and_leaf(
                        FieldPathSegment::new(FOURCC_MAST, 0),
                        FieldPathSegment::new(FOURCC_DATA, 0),
                    )
                );
                assert_eq!(entries[3].path(), FieldPath::root(FOURCC_MAST, 1));
                assert_eq!(entries[4].path(), FieldPath::root(FOURCC_CNAM, 0));
                assert!(entries[4].is_opaque());
                assert!(matches!(
                    entries[2],
                    FieldEntryView::Known {
                        value: FieldValueView::U64(0x1122_3344_5566_7788),
                        ..
                    }
                ));
                assert_eq!(facts.form_references().count(), 0);
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn experimental_lctn_v131_extracts_edid_and_preserves_unverified_fields_opaque_without_false_refs()
{
    let mut lctn_body = Vec::new();
    lctn_body.extend_from_slice(&common::subrecord(FOURCC_EDID, b"Loc\0"));
    lctn_body.extend_from_slice(&common::subrecord(
        FOURCC_FULL,
        &0x0000_1234u32.to_le_bytes(),
    ));
    lctn_body.extend_from_slice(&common::subrecord(
        FOURCC_PNAM,
        &0x0100_1801u32.to_le_bytes(),
    ));
    lctn_body.extend_from_slice(&common::subrecord(
        FOURCC_PNAM,
        &0xFF00_0001u32.to_le_bytes(),
    ));
    lctn_body.extend_from_slice(&common::subrecord_xxxx(
        FOURCC_MNAM,
        0x0042,
        &[0xDE, 0xAD, 0xBE, 0xEF],
    ));

    let mut plugin = common::tes4_record(
        FILE_FLAG_ESM | FILE_FLAG_LOCALIZED,
        common::default_hedr(1, 0x801),
        &[],
        &[],
    );
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &lctn_body,
    ));

    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let records = extract_all_direct(
        "Fallout4.esm",
        &plugin,
        &registry,
        DecodeLimits::strict_subrecords(),
    );
    assert_eq!(records.len(), 2);

    let (raw_body, lctn) = &records[1];
    assert!(lctn.file_localized);
    assert_eq!(raw_body, &lctn_body);

    let edid = lctn.editor_id().expect("EDID must remain inline");
    assert_eq!(edid.raw_bytes, b"Loc\0");
    assert_eq!(edid.text_bytes(), b"Loc");
    assert!(edid.nul_terminated);
    assert!(!edid.has_interior_nul);

    assert_eq!(lctn.entries().len(), 5);
    assert_eq!(lctn.entries()[0].path(), FieldPath::root(FOURCC_EDID, 0));
    assert!(!lctn.entries()[0].is_opaque());
    assert_eq!(lctn.entries()[1].path(), FieldPath::root(FOURCC_FULL, 0));
    assert!(lctn.entries()[1].is_opaque());
    assert_eq!(lctn.entries()[2].path(), FieldPath::root(FOURCC_PNAM, 0));
    assert!(lctn.entries()[2].is_opaque());
    assert_eq!(lctn.entries()[3].path(), FieldPath::root(FOURCC_PNAM, 1));
    assert!(lctn.entries()[3].is_opaque());
    assert_eq!(lctn.entries()[4].path(), FieldPath::root(FOURCC_MNAM, 0));
    assert!(lctn.entries()[4].is_opaque());
    assert!(lctn.entries()[4].framing().has_extended_size());
    assert_eq!(lctn.entries()[4].framing().raw_short_len, 0x0042);

    assert_eq!(lctn.form_references().count(), 0);
    assert_eq!(
        lctn.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::OpaqueFieldPresent)
    );
    assert_eq!(reconstruct_body_from_owned(lctn).unwrap(), lctn_body);
}

#[test]
fn empty_lctn_v131_and_unknown_versions_and_types_preserve_exact_semantics() {
    let lctn_body = common::subrecord(FOURCC_EDID, b"FutureLocation\0");
    let misc_body = common::subrecord(FOURCC_EDID, b"UnknownMisc\0");

    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(3, 0x803), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &[],
    ));
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        132,
        &lctn_body,
    ));
    plugin.extend_from_slice(&common::record(
        FOURCC_MISC,
        0,
        0x0000_0802,
        131,
        &misc_body,
    ));

    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let records = extract_all_direct(
        "Fallout4.esm",
        &plugin,
        &registry,
        DecodeLimits::strict_subrecords(),
    );
    assert_eq!(records.len(), 4);

    let (_, empty_lctn) = &records[1];
    assert_eq!(empty_lctn.editor_id(), None);
    assert_eq!(empty_lctn.entries().len(), 0);
    assert_eq!(
        empty_lctn.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::PartialRecordSchema)
    );
    assert_eq!(reconstruct_body_from_owned(empty_lctn).unwrap(), b"");

    let (_, lctn_v132) = &records[2];
    assert_eq!(lctn_v132.editor_id(), None);
    assert_eq!(lctn_v132.entries().len(), 0);
    assert_eq!(lctn_v132.form_references().count(), 0);
    assert_eq!(
        lctn_v132.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnknownRecordVersion {
            internal_version: 132
        })
    );
    assert_eq!(reconstruct_body_from_owned(lctn_v132).unwrap(), lctn_body);

    let (_, misc) = &records[3];
    assert_eq!(misc.editor_id(), None);
    assert_eq!(misc.entries().len(), 0);
    assert_eq!(misc.form_references().count(), 0);
    assert_eq!(
        misc.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnknownRecordType)
    );
    assert_eq!(reconstruct_body_from_owned(misc).unwrap(), misc_body);
}

#[test]
fn edid_edge_cases_preserve_exact_raw_bytes_and_flags() {
    let cases: &[(&[u8], &[u8], bool, bool)] = &[
        (b"", b"", false, false),
        (b"\0", b"", true, false),
        (b"NoTerminator", b"NoTerminator", false, false),
        (b"Inner\0Nul\0", b"Inner\0Nul", true, true),
        (b"NormalEdid\0", b"NormalEdid", true, false),
    ];

    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    for (idx, &(raw, expected_text, expected_nul, expected_interior)) in cases.iter().enumerate() {
        let body = common::subrecord(FOURCC_EDID, raw);
        let mut plugin =
            common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
        plugin.extend_from_slice(&common::record(
            FOURCC_LCTN,
            0,
            0x0000_0800 + idx as u32,
            FALLOUT4_INTERNAL_VERSION,
            &body,
        ));
        let records = extract_all_direct(
            "Fallout4.esm",
            &plugin,
            &registry,
            DecodeLimits::strict_subrecords(),
        );
        let edid = records[1].1.editor_id().expect("edid present");
        assert_eq!(edid.raw_bytes, raw);
        assert_eq!(edid.text_bytes(), expected_text);
        assert_eq!(edid.nul_terminated, expected_nul);
        assert_eq!(edid.has_interior_nul, expected_interior);
        assert_eq!(reconstruct_body_from_owned(&records[1].1).unwrap(), body);
    }
}

#[test]
fn compressed_record_uses_decoded_body_span_space_and_preserves_original() {
    let body = common::subrecord(FOURCC_EDID, b"CompressedLoc\0");
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    let rec_offset = plugin.len() as u64;
    let rec_bytes = common::compressed_record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    );
    plugin.extend_from_slice(&rec_bytes);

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
                    assert!(facts.is_compressed);
                    assert_eq!(facts.header_span.offset, rec_offset);
                    assert!(matches!(
                        facts.span_space,
                        SpanSpace::DecodedBody { record_seq: 1, .. }
                    ));
                    let framing = facts.entries()[0].framing();
                    assert_eq!(framing.header_span.offset, 0);
                    assert_eq!(framing.data_span.offset, 6);
                    assert_eq!(reconstruct_body_from_view(&facts), body);
                    assert_eq!(
                        view.reconstruct_held_original(rec_bytes.len() as u64)
                            .unwrap(),
                        rec_bytes
                    );
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn opaque_reason_priority_prefers_non_subrecord_body_over_unknown_type_and_version() {
    let opaque_payload = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01];
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(3, 0x803), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &opaque_payload,
    ));
    plugin.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        999,
        &opaque_payload,
    ));
    plugin.extend_from_slice(&common::record(
        FOURCC_MISC,
        0,
        0x0000_0802,
        131,
        &opaque_payload,
    ));

    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let records = extract_all_direct(
        "Fallout4.esm",
        &plugin,
        &registry,
        DecodeLimits::load_lab_default(),
    );
    assert_eq!(records.len(), 4);
    for (_, rec) in &records[1..] {
        assert_eq!(
            rec.remap_safety,
            RemapSafety::OpaqueBlocked(OpaqueBlockReason::OpaqueNonSubrecordBody)
        );
        assert_eq!(reconstruct_body_from_owned(rec).unwrap(), opaque_payload);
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
    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();
    let mut checked = false;
    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |e| {
            if let WalkEvent::Record(r) = e {
                if r.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(source, &r).unwrap();
                    let view = decoder
                        .decode_from_memory_source(source, &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();
                    assert!(matches!(
                        facts.body,
                        RecordBodyView::OpaqueRecord {
                            reason: OpaqueBlockReason::OpaqueNonSubrecordBody,
                            ..
                        }
                    ));
                    checked = true;
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(checked);
}

#[test]
fn opaque_field_takes_precedence_over_partial_schema_and_unresolved_form_id() {
    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FourCc(*b"PRIO"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Partial,
            vec![FieldRule::root(
                FOURCC_PNAM,
                FieldKind::FormIdRef,
                Cardinality::ZeroOrOne,
                OrderConstraint::Any,
            )],
        ))
        .unwrap()
        .build();

    let body = [
        common::subrecord(FOURCC_PNAM, &0xFF00_0001u32.to_le_bytes()),
        common::subrecord(FOURCC_MNAM, &[1, 2, 3, 4]),
    ]
    .concat();
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FourCc(*b"PRIO"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let records = extract_all_direct(
        "Fallout4.esm",
        &plugin,
        &registry,
        DecodeLimits::strict_subrecords(),
    );
    assert_eq!(
        records[1].1.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::OpaqueFieldPresent)
    );
}
