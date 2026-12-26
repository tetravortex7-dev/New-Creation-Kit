mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, reconstruct_body_from_view, Cardinality, FieldEntryView, FieldErrorKind,
    FieldKind, FieldPath, FieldPathSegment, FieldRule, FieldValueView, LocalizedStringView,
    LocalizedTableKind, OrderConstraint, RecordSchema, RemapSafety, SchemaCoverage, SchemaRegistry,
    VersionSpec, FALLOUT4_INTERNAL_VERSION,
};
use ck_format::{
    walk_plugin, FourCc, Limits, SubrecordPolicy, WalkEvent, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED,
};
use ck_keys::{KeyProfile, SessionGeneration};

const FOURCC_FULL: FourCc = FourCc(*b"FULL");
const FOURCC_DESC: FourCc = FourCc(*b"DESC");
const FOURCC_RNAM: FourCc = FourCc(*b"RNAM");
const FOURCC_PRNT: FourCc = FourCc(*b"PRNT");
const FOURCC_CHLD: FourCc = FourCc(*b"CHLD");

fn localized_test_schema() -> SchemaRegistry {
    SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FourCc(*b"LOC1"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![
                FieldRule::root(
                    FOURCC_FULL,
                    FieldKind::LocalizedString {
                        table: LocalizedTableKind::Strings,
                    },
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    FOURCC_DESC,
                    FieldKind::LocalizedString {
                        table: LocalizedTableKind::DlStrings,
                    },
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    FOURCC_RNAM,
                    FieldKind::LocalizedString {
                        table: LocalizedTableKind::IlStrings,
                    },
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
            ],
        ))
        .unwrap()
        .build()
}

#[test]
fn explicit_localized_schema_distinguishes_inline_and_declared_string_id_tables() {
    let registry = localized_test_schema();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    let inline_body = [
        common::subrecord(FOURCC_FULL, b"Diamond City\0"),
        common::subrecord(FOURCC_DESC, b"Great Green Jewel\0"),
    ]
    .concat();
    let mut inline_plugin =
        common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    inline_plugin.extend_from_slice(&common::record(
        FourCc(*b"LOC1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &inline_body,
    ));

    let b_in = common::build_bundle(
        &[("Inline.esm", 11, &inline_plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx_in = b_in
        .trusted
        .plugin_context(&b_in.session, &b_in.keys[0])
        .unwrap();
    walk_plugin(
        &inline_plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env =
                        VerifiedRecordEnvelope::from_memory_source(&b_in.sources[0], &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&b_in.sources[0], &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx_in, &view, &[]).unwrap();
                    assert!(matches!(
                        facts.entries()[0],
                        FieldEntryView::Known {
                            value: FieldValueView::LocalizedString(LocalizedStringView::Inline {
                                raw_bytes: b"Diamond City\0"
                            }),
                            ..
                        }
                    ));
                    assert_eq!(reconstruct_body_from_view(&facts), inline_body);
                }
            }
            Ok(())
        },
    )
    .unwrap();

    let loc_body = [
        common::subrecord(FOURCC_FULL, &0x0000_0042u32.to_le_bytes()),
        common::subrecord(FOURCC_DESC, &0x0000_0099u32.to_le_bytes()),
        common::subrecord(FOURCC_RNAM, &0x0000_0123u32.to_le_bytes()),
    ]
    .concat();
    let mut loc_plugin = common::tes4_record(
        FILE_FLAG_ESM | FILE_FLAG_LOCALIZED,
        common::default_hedr(1, 0x801),
        &[],
        &[],
    );
    loc_plugin.extend_from_slice(&common::record(
        FourCc(*b"LOC1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &loc_body,
    ));

    let b_loc = common::build_bundle(
        &[("Localized.esm", 22, &loc_plugin)],
        SessionGeneration::new(2),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx_loc = b_loc
        .trusted
        .plugin_context(&b_loc.session, &b_loc.keys[0])
        .unwrap();
    walk_plugin(
        &loc_plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&b_loc.sources[0], &rec)
                        .unwrap();
                    let view = decoder
                        .decode_from_memory_source(&b_loc.sources[0], &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx_loc, &view, &[]).unwrap();
                    assert!(matches!(
                        &facts.entries()[0],
                        FieldEntryView::Known {
                            value: FieldValueView::LocalizedString(LocalizedStringView::StringId {
                                id: 0x42,
                                table: LocalizedTableKind::Strings,
                                source_revision: Some(ck_masters::SourceRevision(22)),
                                ..
                            }),
                            ..
                        }
                    ));
                    assert!(matches!(
                        &facts.entries()[1],
                        FieldEntryView::Known {
                            value: FieldValueView::LocalizedString(LocalizedStringView::StringId {
                                id: 0x99,
                                table: LocalizedTableKind::DlStrings,
                                ..
                            }),
                            ..
                        }
                    ));
                    assert!(matches!(
                        &facts.entries()[2],
                        FieldEntryView::Known {
                            value: FieldValueView::LocalizedString(LocalizedStringView::StringId {
                                id: 0x123,
                                table: LocalizedTableKind::IlStrings,
                                ..
                            }),
                            ..
                        }
                    ));
                    assert_eq!(reconstruct_body_from_view(&facts), loc_body);
                }
            }
            Ok(())
        },
    )
    .unwrap();

    let bad_loc_body = common::subrecord(FOURCC_FULL, b"Not4Bytes\0");
    let mut bad_loc = common::tes4_record(
        FILE_FLAG_ESM | FILE_FLAG_LOCALIZED,
        common::default_hedr(1, 0x801),
        &[],
        &[],
    );
    bad_loc.extend_from_slice(&common::record(
        FourCc(*b"LOC1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &bad_loc_body,
    ));
    let b_bad = common::build_bundle(
        &[("BadLoc.esm", 33, &bad_loc)],
        SessionGeneration::new(3),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx_bad = b_bad
        .trusted
        .plugin_context(&b_bad.session, &b_bad.keys[0])
        .unwrap();
    walk_plugin(
        &bad_loc,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&b_bad.sources[0], &rec)
                        .unwrap();
                    let view = decoder
                        .decode_from_memory_source(&b_bad.sources[0], &env, None)
                        .unwrap();
                    let err = extract_record_view(&registry, ctx_bad, &view, &[]).unwrap_err();
                    assert_eq!(
                        err.kind,
                        FieldErrorKind::FieldLengthMismatch {
                            expected: 4,
                            actual: 10
                        }
                    );
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn repeating_parent_child_subrecord_paths_and_missing_required_child() {
    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FourCc(*b"GRP1"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![
                FieldRule::root(
                    FOURCC_PRNT,
                    FieldKind::U32,
                    Cardinality::OneOrMore,
                    OrderConstraint::Any,
                ),
                FieldRule::child(
                    FOURCC_PRNT,
                    FOURCC_CHLD,
                    FieldKind::FormIdRef,
                    Cardinality::OneOrMore,
                    OrderConstraint::Any,
                ),
            ],
        ))
        .unwrap()
        .build();

    let ok_body = [
        common::subrecord(FOURCC_PRNT, &1u32.to_le_bytes()),
        common::subrecord(FOURCC_CHLD, &0x0000_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_CHLD, &0x0000_0802u32.to_le_bytes()),
        common::subrecord(FOURCC_PRNT, &2u32.to_le_bytes()),
        common::subrecord(FOURCC_CHLD, &0x0000_0803u32.to_le_bytes()),
    ]
    .concat();
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x810), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FourCc(*b"GRP1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &ok_body,
    ));

    let bundle = common::build_bundle(
        &[("GroupTest.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&bundle.sources[0], &rec)
                        .unwrap();
                    let view = decoder
                        .decode_from_memory_source(&bundle.sources[0], &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();
                    let paths: Vec<FieldPath> = facts.entries().iter().map(|e| e.path()).collect();
                    assert_eq!(
                        paths,
                        vec![
                            FieldPath::root(FOURCC_PRNT, 0),
                            FieldPath::from_parent_and_leaf(
                                FieldPathSegment::new(FOURCC_PRNT, 0),
                                FieldPathSegment::new(FOURCC_CHLD, 0),
                            ),
                            FieldPath::from_parent_and_leaf(
                                FieldPathSegment::new(FOURCC_PRNT, 0),
                                FieldPathSegment::new(FOURCC_CHLD, 1),
                            ),
                            FieldPath::root(FOURCC_PRNT, 1),
                            FieldPath::from_parent_and_leaf(
                                FieldPathSegment::new(FOURCC_PRNT, 1),
                                FieldPathSegment::new(FOURCC_CHLD, 0),
                            ),
                        ]
                    );
                    assert_eq!(reconstruct_body_from_view(&facts), ok_body);
                }
            }
            Ok(())
        },
    )
    .unwrap();

    let missing_child_body = [
        common::subrecord(FOURCC_PRNT, &1u32.to_le_bytes()),
        common::subrecord(FOURCC_PRNT, &2u32.to_le_bytes()),
        common::subrecord(FOURCC_CHLD, &0x0000_0803u32.to_le_bytes()),
    ]
    .concat();
    let mut bad_plugin =
        common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x810), &[], &[]);
    bad_plugin.extend_from_slice(&common::record(
        FourCc(*b"GRP1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &missing_child_body,
    ));
    let b2 = common::build_bundle(
        &[("GroupBad.esm", 2, &bad_plugin)],
        SessionGeneration::new(2),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx2 = b2.trusted.plugin_context(&b2.session, &b2.keys[0]).unwrap();
    walk_plugin(
        &bad_plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env =
                        VerifiedRecordEnvelope::from_memory_source(&b2.sources[0], &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&b2.sources[0], &env, None)
                        .unwrap();
                    let err = extract_record_view(&registry, ctx2, &view, &[]).unwrap_err();
                    assert_eq!(
                        err.kind,
                        FieldErrorKind::MissingRequiredField { tag: FOURCC_CHLD }
                    );
                    assert_eq!(
                        err.field_path,
                        Some(FieldPath::from_parent_and_leaf(
                            FieldPathSegment::new(FOURCC_PRNT, 0),
                            FieldPathSegment::new(FOURCC_CHLD, 0),
                        ))
                    );
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn heavy_distinct_tags_spill_to_hash_map_preserving_exact_entry_order_and_occurrences() {
    let distinct: usize = 512;
    let mut rules = Vec::new();
    let mut body = Vec::new();
    let mut expected_paths = Vec::with_capacity(distinct * 2);

    for i in 0..20u8 {
        let tag = FourCc([b'K', b'0' + (i / 10), b'0' + (i % 10), b'R']);
        rules.push(FieldRule::root(
            tag,
            FieldKind::U32,
            Cardinality::ZeroOrMore,
            OrderConstraint::Any,
        ));
    }

    for pass in 0u32..2 {
        for i in 0..distinct {
            let tag = if i < 20 {
                FourCc([b'K', b'0' + (i as u8 / 10), b'0' + (i as u8 % 10), b'R'])
            } else {
                let lo = (i & 0xFF) as u8;
                let hi = ((i >> 8) & 0xFF) as u8;
                FourCc([b'U', b'T', hi, lo])
            };
            body.extend_from_slice(&common::subrecord(tag, &(i as u32).to_le_bytes()));
            expected_paths.push(FieldPath::root(tag, pass));
        }
    }

    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FourCc(*b"BIG1"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Partial,
            rules,
        ))
        .unwrap()
        .build();

    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x810), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FourCc(*b"BIG1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let bundle = common::build_bundle(
        &[("BigSchema.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&bundle.sources[0], &rec)
                        .unwrap();
                    let view = decoder
                        .decode_from_memory_source(&bundle.sources[0], &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();
                    assert_eq!(facts.entries().len(), distinct * 2);
                    let actual_paths: Vec<FieldPath> =
                        facts.entries().iter().map(|e| e.path()).collect();
                    assert_eq!(actual_paths, expected_paths);
                    assert_eq!(reconstruct_body_from_view(&facts), body);
                    assert!(!facts.remap_safety.allows_remap());
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn large_schema_exceeding_inline_counts_spills_cleanly_to_heap() {
    let mut rules = Vec::new();
    let mut body = Vec::new();
    for i in 0u8..20 {
        let tag = FourCc([b'F', b'0' + (i / 10), b'0' + (i % 10), b'X']);
        rules.push(FieldRule::root(
            tag,
            FieldKind::U32,
            Cardinality::ZeroOrMore,
            OrderConstraint::Any,
        ));
        body.extend_from_slice(&common::subrecord(tag, &(i as u32).to_le_bytes()));
    }
    let last_tag = FourCc(*b"F19X");
    body.extend_from_slice(&common::subrecord(last_tag, &99u32.to_le_bytes()));

    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            FourCc(*b"BIG1"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            rules,
        ))
        .unwrap()
        .build();

    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x810), &[], &[]);
    plugin.extend_from_slice(&common::record(
        FourCc(*b"BIG1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let bundle = common::build_bundle(
        &[("BigComplete.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&bundle.sources[0], &rec)
                        .unwrap();
                    let view = decoder
                        .decode_from_memory_source(&bundle.sources[0], &env, None)
                        .unwrap();
                    let facts = extract_record_view(&registry, ctx, &view, &[]).unwrap();
                    assert_eq!(facts.remap_safety, RemapSafety::SchemaCovered);
                    assert_eq!(facts.entries().len(), 21);
                    assert_eq!(facts.entries()[19].path(), FieldPath::root(last_tag, 0));
                    assert_eq!(facts.entries()[20].path(), FieldPath::root(last_tag, 1));
                    assert_eq!(reconstruct_body_from_view(&facts), body);
                }
            }
            Ok(())
        },
    )
    .unwrap();
}
