mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, reconstruct_body_from_view, Cardinality, FieldErrorKind, FieldKind,
    FieldPath, FieldRule, OrderConstraint, RecordExtractContext, RecordSchema, RemapSafety,
    SchemaCoverage, SchemaRegistry, VersionSpec, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID,
    FOURCC_LCTN,
};
use ck_format::{
    walk_plugin, FourCc, Limits, SubrecordPolicy, WalkEvent, FILE_FLAG_ESL, FILE_FLAG_ESM,
};
use ck_keys::{
    FormNamespaceClass, KeyError, KeyProfile, LocalFormNumber, NamespaceRelation, ProvenanceKind,
    RawFormRole, SessionGeneration, StableFormKey, UnconfirmedRuleKind, UnresolvedStatus,
};

const FOURCC_PNAM: FourCc = FourCc(*b"PNAM");
const FOURCC_KWDA: FourCc = FourCc(*b"KWDA");

fn form_ref_test_schema() -> SchemaRegistry {
    SchemaRegistry::builder()
        .with_fallout4_proven()
        .with_schema(RecordSchema::new(
            FourCc(*b"TST1"),
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![
                FieldRule::root(
                    FOURCC_EDID,
                    FieldKind::EditorId,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    FOURCC_PNAM,
                    FieldKind::FormIdRef,
                    Cardinality::ZeroOrMore,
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
        .build()
}

#[test]
fn form_id_resolution_distinguishes_raw_stable_session_and_handles_esl_rules() {
    let base_esm = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x801), &[], &[]);
    let light_esl_body = [
        common::subrecord(FOURCC_EDID, b"EslOverride\0"),
        common::subrecord(FOURCC_PNAM, &0x0012_3456u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0x0100_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0x0000_0000u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0xFF00_0001u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0xFE00_0801u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0x0500_0001u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0x0100_0000u32.to_le_bytes()),
        common::subrecord(FOURCC_PNAM, &0x0100_07FFu32.to_le_bytes()),
    ]
    .concat();

    let mut light_esl = common::tes4_record(
        FILE_FLAG_ESL,
        common::default_hedr(2, 0x802),
        &[(b"Fallout4.esm\0", Some(0))],
        &[],
    );
    light_esl.extend_from_slice(&common::record(
        FourCc(*b"TST1"),
        0,
        0x0012_3456,
        FALLOUT4_INTERNAL_VERSION,
        &light_esl_body,
    ));
    light_esl.extend_from_slice(&common::record(
        FourCc(*b"TST1"),
        0,
        0x0100_0802,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"OwnLightForm\0"),
    ));

    let (session, keys) = common::build_session(
        &[
            ("Fallout4.esm", 10, &base_esm),
            ("Patch.esl", 20, &light_esl),
        ],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let resolver = session.plugin_resolver(&keys[1]).unwrap();
    let source = common::memory_source(light_esl.clone(), 20);
    let registry = form_ref_test_schema();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &light_esl,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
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

                if rec.seq == 1 {
                    let def = facts.form_id.as_form().unwrap();
                    assert_eq!(def.raw_u32(), 0x0012_3456);
                    assert_eq!(def.raw.context().role, RawFormRole::RecordDefinition);
                    assert_eq!(def.source_slot, session.plugin_slot(&keys[1]).unwrap());
                    assert_eq!(def.source_slot.class(), FormNamespaceClass::Light);

                    let resolved_def = def.resolution.as_resolved().unwrap();
                    assert_eq!(
                        resolved_def.stable_key,
                        StableFormKey::new(
                            keys[0].clone(),
                            LocalFormNumber::from_regular_24(0x12_3456).unwrap()
                        )
                    );
                    assert_eq!(resolved_def.target_class, FormNamespaceClass::Regular);
                    assert_eq!(
                        resolved_def.relation,
                        NamespaceRelation::Master { mast_index: 0 }
                    );
                    assert_eq!(
                        resolved_def.provenance.kind,
                        ProvenanceKind::TargetPresenceUnverified
                    );
                    let def_session = def.session_key().unwrap();
                    assert_eq!(def_session.class(), FormNamespaceClass::Regular);
                    assert_eq!(def_session.slot_index(), 0);
                    assert_eq!(def_session.local().raw(), 0x12_3456);

                    let refs: Vec<_> = facts.form_references().collect();
                    assert_eq!(refs.len(), 8);

                    assert_eq!(refs[0].0, FieldPath::root(FOURCC_PNAM, 0));
                    assert_eq!(
                        refs[0].1.stable_key().unwrap(),
                        &StableFormKey::new(
                            keys[0].clone(),
                            LocalFormNumber::from_regular_24(0x12_3456).unwrap()
                        )
                    );

                    assert_eq!(refs[1].0, FieldPath::root(FOURCC_PNAM, 1));
                    assert_eq!(
                        refs[1].1.stable_key().unwrap(),
                        &StableFormKey::new(
                            keys[1].clone(),
                            LocalFormNumber::from_light_12(0x801).unwrap()
                        )
                    );
                    assert_eq!(
                        refs[1].1.session_key().unwrap().class(),
                        FormNamespaceClass::Light
                    );
                    assert_eq!(
                        refs[1].1.resolution.as_resolved().unwrap().provenance.kind,
                        ProvenanceKind::TargetPresenceUnverified
                    );

                    assert!(refs[2].1.resolution.is_null());
                    assert_eq!(refs[2].1.session_key(), None);

                    assert_eq!(
                        refs[3].1.resolution.unresolved_status(),
                        Some(&UnresolvedStatus::DynamicOrTemporaryRange { high_byte: 0xFF })
                    );
                    assert_eq!(refs[3].1.session_key(), None);

                    assert_eq!(
                        refs[4].1.resolution.unresolved_status(),
                        Some(&UnresolvedStatus::ReservedLightRuntimePrefix {
                            high_byte: 0xFE,
                            master_count: 1
                        })
                    );

                    assert_eq!(
                        refs[5].1.resolution.unresolved_status(),
                        Some(&UnresolvedStatus::MasterIndexOutOfRange {
                            raw_index: 5,
                            master_count: 1
                        })
                    );

                    assert_eq!(
                        refs[6].1.resolution.unresolved_status(),
                        Some(&UnresolvedStatus::ZeroLocalInNonNullFormId {
                            target_plugin: keys[1].clone(),
                            raw_index: 1
                        })
                    );

                    assert!(matches!(
                        refs[7].1.resolution.unresolved_status(),
                        Some(UnresolvedStatus::UnconfirmedRule {
                            reason: UnconfirmedRuleKind::LightLowerBound {
                                local_value: 0x7FF,
                                threshold: 0x800,
                                ..
                            }
                        })
                    ));
                    assert_eq!(refs[7].1.session_key(), None);
                    assert_eq!(reconstruct_body_from_view(&facts), light_esl_body);
                }

                if rec.seq == 2 {
                    let def = facts.form_id.as_form().unwrap();
                    let resolved = def.resolution.as_resolved().unwrap();
                    assert_eq!(resolved.relation, NamespaceRelation::SelfPlugin);
                    assert_eq!(resolved.provenance.kind, ProvenanceKind::OwnDefinition);
                    assert_eq!(resolved.provenance.defining_plugin, Some(keys[1].clone()));
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn light_plugin_upper_bits_rejected_before_masking() {
    let base_esm = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let mut bad_esl = common::tes4_record(
        FILE_FLAG_ESL,
        common::default_hedr(1, 0x801),
        &[(b"Fallout4.esm\0", Some(0))],
        &[],
    );
    bad_esl.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0100_1801,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"BadLightBits\0"),
    ));

    let (session, keys) = common::build_session(
        &[("Fallout4.esm", 1, &base_esm), ("Bad.esl", 2, &bad_esl)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let resolver = session.plugin_resolver(&keys[1]).unwrap();
    let source = common::memory_source(bad_esl.clone(), 2);
    let registry = SchemaRegistry::fallout4_proven();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    walk_plugin(
        &bad_esl,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&source, &env, None)
                        .unwrap();
                    let err = extract_record_view(
                        &registry,
                        &session,
                        resolver,
                        &view,
                        RecordExtractContext::new(false, &[]),
                    )
                    .unwrap_err();
                    assert!(matches!(
                        err.kind,
                        FieldErrorKind::Key(KeyError::LocalIdExceedsNamespaceWidth {
                            target_class: FormNamespaceClass::Light,
                            local_value: 0x00_1801,
                            upper_nonzero_bits: 0x00_1000,
                            ..
                        })
                    ));
                }
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn permuting_independent_plugins_preserves_stable_key_and_changes_session_slot() {
    let base_esm = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let mod_a = common::tes4_record(
        0,
        common::default_hedr(1, 0x801),
        &[(b"Fallout4.esm\0", Some(0))],
        &[],
    );
    let mut mod_b = common::tes4_record(
        0,
        common::default_hedr(1, 0x801),
        &[(b"Fallout4.esm\0", Some(0))],
        &[],
    );
    mod_b.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0100_0805,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"PermutedLoc\0"),
    ));

    let (s1, k1) = common::build_session(
        &[
            ("Fallout4.esm", 1, &base_esm),
            ("ModA.esp", 2, &mod_a),
            ("ModB.esp", 3, &mod_b),
        ],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let (s2, k2) = common::build_session(
        &[
            ("Fallout4.esm", 1, &base_esm),
            ("ModB.esp", 3, &mod_b),
            ("ModA.esp", 2, &mod_a),
        ],
        SessionGeneration::new(2),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let registry = SchemaRegistry::fallout4_proven();
    let source = common::memory_source(mod_b.clone(), 3);
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    let mut form_s1 = None;
    let mut form_s2 = None;
    walk_plugin(
        &mod_b,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env = VerifiedRecordEnvelope::from_memory_source(&source, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&source, &env, None)
                        .unwrap();
                    let f1 = extract_record_view(
                        &registry,
                        &s1,
                        s1.plugin_resolver(&k1[2]).unwrap(),
                        &view,
                        RecordExtractContext::new(false, &[]),
                    )
                    .unwrap();
                    let f2 = extract_record_view(
                        &registry,
                        &s2,
                        s2.plugin_resolver(&k2[1]).unwrap(),
                        &view,
                        RecordExtractContext::new(false, &[]),
                    )
                    .unwrap();
                    form_s1 = Some(f1.form_id.as_form().unwrap().clone());
                    form_s2 = Some(f2.form_id.as_form().unwrap().clone());
                }
            }
            Ok(())
        },
    )
    .unwrap();

    let a = form_s1.unwrap();
    let b = form_s2.unwrap();
    assert_eq!(a.stable_key(), b.stable_key());
    assert_ne!(a.session_key(), b.session_key());
    assert_eq!(a.session_key().unwrap().slot_index(), 2);
    assert_eq!(b.session_key().unwrap().slot_index(), 1);
    assert_eq!(
        a.session_key().unwrap().generation(),
        SessionGeneration::new(1)
    );
    assert_eq!(
        b.session_key().unwrap().generation(),
        SessionGeneration::new(2)
    );
}

#[test]
fn xxxx_form_id_array_exceeding_64kib_resolves_offsets_and_roundtrips() {
    let count: usize = 16_385;
    let mut raw_ids = Vec::with_capacity(count * 4);
    for i in 0..count {
        let raw = 0x0000_0800u32 + (i as u32);
        raw_ids.extend_from_slice(&raw.to_le_bytes());
    }
    let body = common::subrecord_xxxx(FOURCC_KWDA, 0, &raw_ids);
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x5000), &[], &[]);
    let rec_offset = plugin.len() as u64;
    plugin.extend_from_slice(&common::record(
        FourCc(*b"TST1"),
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let (session, keys) = common::build_session(
        &[("Fallout4.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let resolver = session.plugin_resolver(&keys[0]).unwrap();
    let source = common::memory_source(plugin.clone(), 1);
    let registry = form_ref_test_schema();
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
                    assert_eq!(facts.remap_safety, RemapSafety::SchemaCovered);
                    assert_eq!(facts.entries().len(), 1);
                    assert!(facts.entries()[0].framing().has_extended_size());
                    let data_start = rec_offset + 24 + 10 + 6;
                    assert_eq!(facts.entries()[0].framing().data_span.offset, data_start);
                    assert_eq!(
                        facts.entries()[0].framing().data_span.len,
                        (count * 4) as u64
                    );

                    let refs: Vec<_> = facts.form_references().collect();
                    assert_eq!(refs.len(), count);
                    assert_eq!(refs[0].1.raw.context().field_offset, Some(data_start));
                    assert_eq!(
                        refs[count - 1].1.raw.context().field_offset,
                        Some(data_start + ((count - 1) * 4) as u64)
                    );
                    assert_eq!(
                        refs[count - 1].1.stable_key().unwrap().local().raw(),
                        0x0800 + (count - 1) as u32
                    );
                    assert_eq!(reconstruct_body_from_view(&facts), body);
                }
            }
            Ok(())
        },
    )
    .unwrap();
}
