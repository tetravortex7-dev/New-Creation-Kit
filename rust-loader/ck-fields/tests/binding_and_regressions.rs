mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, inspect_plugin_source, materialize_record, run_prep_fields_with_session,
    Cardinality, ExtractLimits, FieldError, FieldErrorKind, FieldKind, FieldRule, FieldStreamEvent,
    GroupFrame, MaterializeBudget, OpaqueRetention, OrderConstraint, PrepFieldsError, RecordSchema,
    SchemaCoverage, SchemaRegistry, TrustedPlanSnapshot, VersionSpec, FALLOUT4_INTERNAL_VERSION,
    FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::{
    walk_plugin, ByteSpan, FourCc, GroupHeader, GroupLabelKind, Limits, SubrecordPolicy, WalkEvent,
    FILE_FLAG_ESL, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED,
};
use ck_io::{ByteSource, SourceGeneration};
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_masters::{
    parse_plugin_key, resolve_standalone, MastNulPolicy, MasterPolicy, NamePolicyVersion,
    PluginCatalog, PluginSelection, SelectionEntry, SourceRevision,
};
use ck_prep::{Config, Session as PrepSession};

#[test]
fn swapped_source_with_identical_hedr_and_mast_is_rejected_without_false_resolution() {
    let base = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let mut mod_orig = common::tes4_record(
        0,
        common::default_hedr(1, 0x801),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );
    mod_orig.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0100_0800,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"Orig\0"),
    ));

    let mut mod_impostor = common::tes4_record(
        0,
        common::default_hedr(1, 0x801),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );
    mod_impostor.extend_from_slice(&common::record(
        FOURCC_LCTN,
        0,
        0x0100_0800,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"Evil\0"),
    ));

    let bundle = common::build_bundle(
        &[("Base.esm", 11, &base), ("Mod.esp", 22, &mod_orig)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let impostor_src = common::memory_source(
        mod_impostor.clone(),
        bundle.sources[1].identity().generation().raw(),
    );
    assert_eq!(
        impostor_src.identity().generation(),
        bundle.sources[1].identity().generation()
    );
    assert_ne!(
        impostor_src.identity().instance_id(),
        bundle.sources[1].identity().instance_id()
    );

    let err_bind = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[1], &impostor_src)
        .err()
        .expect("impostor source with identical HEDR/MAST must be rejected");
    assert_eq!(
        err_bind.kind,
        FieldErrorKind::SourceIdentityMismatch {
            plugin: bundle.keys[1].clone()
        }
    );

    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[1])
        .unwrap();
    let registry = SchemaRegistry::fallout4_proven();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut saw_rejection = false;
    walk_plugin(
        &mod_impostor,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env =
                        VerifiedRecordEnvelope::from_memory_source(&impostor_src, &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&impostor_src, &env, None)
                        .unwrap();
                    let err = extract_record_view(&registry, ctx, &view, &[]).unwrap_err();
                    assert_eq!(
                        err.kind,
                        FieldErrorKind::SourceIdentityMismatch {
                            plugin: bundle.keys[1].clone()
                        }
                    );
                    saw_rejection = true;
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(saw_rejection);
}

#[test]
fn source_generation_is_independent_from_source_revision() {
    let base = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let src = common::memory_source(base.clone(), 999_999);
    let snap = inspect_plugin_source(
        &src,
        b"Base.esm",
        Some(SourceRevision(7)),
        Limits::load_lab_default(),
    )
    .unwrap();
    assert_eq!(
        snap.source_identity().generation(),
        SourceGeneration::new(999_999)
    );
    assert_eq!(snap.revision(), Some(SourceRevision(7)));

    let catalog = PluginCatalog::build(
        vec![snap.to_catalog_candidate()],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let selection = PluginSelection::new(vec![SelectionEntry::selected(b"Base.esm")]);
    let plan = resolve_standalone(&catalog, &selection, &MasterPolicy::default()).unwrap();
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let trusted = TrustedPlanSnapshot::build(
        &plan,
        &session,
        MastNulPolicy::RequireSingleTrailingNul,
        &[snap],
    )
    .unwrap();

    let key = parse_plugin_key(b"Base.esm", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let binding = trusted.bind_source(&session, &key, &src).unwrap();
    let summary = run_prep_fields_with_session(
        &PrepSession::new(Config::default()),
        &SchemaRegistry::fallout4_proven(),
        &[binding],
        ExtractLimits::default(),
        |_| Ok(true),
    )
    .unwrap();
    assert_eq!(summary.stats.records, 1);

    let wrong_rev_snap = inspect_plugin_source(
        &src,
        b"Base.esm",
        Some(SourceRevision(8)),
        Limits::load_lab_default(),
    )
    .unwrap();
    let err = TrustedPlanSnapshot::build(
        &plan,
        &session,
        MastNulPolicy::RequireSingleTrailingNul,
        &[wrong_rev_snap],
    )
    .unwrap_err();
    assert!(matches!(
        err.kind,
        FieldErrorKind::PluginBindingMismatch { .. }
    ));
}

#[test]
fn trusted_plan_rejects_mismatched_esl_localized_flags_raw_mast_data_and_nul_policy() {
    let base = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let mod_normal = common::tes4_record(
        0,
        common::default_hedr(0, 0x800),
        &[(b"Base.esm\0", Some(1234))],
        &[],
    );
    let mod_esl = common::tes4_record(
        FILE_FLAG_ESL,
        common::default_hedr(0, 0x800),
        &[(b"Base.esm\0", Some(1234))],
        &[],
    );
    let mod_localized = common::tes4_record(
        FILE_FLAG_LOCALIZED,
        common::default_hedr(0, 0x800),
        &[(b"Base.esm\0", Some(1234))],
        &[],
    );
    let mod_wrong_data = common::tes4_record(
        0,
        common::default_hedr(0, 0x800),
        &[(b"Base.esm\0", Some(9999))],
        &[],
    );
    let mod_wrong_case = common::tes4_record(
        0,
        common::default_hedr(0, 0x800),
        &[(b"BASE.ESM\0", Some(1234))],
        &[],
    );
    let mod_no_nul = common::tes4_record(
        0,
        common::default_hedr(0, 0x800),
        &[(b"Base.esm", Some(1234))],
        &[],
    );

    let bundle = common::build_bundle(
        &[("Base.esm", 1, &base), ("Mod.esp", 2, &mod_normal)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );

    for bad_bytes in [&mod_esl, &mod_localized, &mod_wrong_data, &mod_wrong_case] {
        let bad_src = common::memory_source(bad_bytes.clone(), 50);
        let bad_snap = inspect_plugin_source(
            &bad_src,
            b"Mod.esp",
            Some(SourceRevision(2)),
            Limits::load_lab_default(),
        )
        .unwrap();
        let err = TrustedPlanSnapshot::build(
            &bundle.plan,
            &bundle.session,
            MastNulPolicy::RequireSingleTrailingNul,
            &[bundle.snapshots[0].clone(), bad_snap],
        )
        .unwrap_err();
        assert!(matches!(
            err.kind,
            FieldErrorKind::PluginBindingMismatch { .. }
        ));
    }

    let relaxed = common::build_bundle_with_policy(
        &[("Base.esm", 1, &base), ("Mod.esp", 2, &mod_no_nul)],
        SessionGeneration::new(2),
        KeyProfile::fallout4_candidate_conservative(),
        MastNulPolicy::AllowOptionalTrailingNul,
    );
    let strict_err = TrustedPlanSnapshot::build(
        &relaxed.plan,
        &relaxed.session,
        MastNulPolicy::RequireSingleTrailingNul,
        &relaxed.snapshots,
    )
    .unwrap_err();
    assert!(matches!(
        strict_err.kind,
        FieldErrorKind::PluginBindingMismatch { .. }
    ));
}

#[test]
fn cross_session_and_cross_source_group_context_mixing_are_rejected() {
    let base = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let rec = common::record(
        FOURCC_LCTN,
        0,
        0x0100_0800,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"Grouped\0"),
    );
    let grp = common::group(FOURCC_LCTN.0, 0, &rec);
    let mut mod_bytes = common::tes4_record(
        0,
        common::default_hedr(2, 0x801),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );
    mod_bytes.extend_from_slice(&grp);

    let b1 = common::build_bundle(
        &[("Base.esm", 1, &base), ("Mod.esp", 2, &mod_bytes)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let b2 = common::build_bundle(
        &[("Base.esm", 1, &base), ("Mod.esp", 2, &mod_bytes)],
        SessionGeneration::new(2),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let err_sess = b1
        .trusted
        .plugin_context(&b2.session, &b2.keys[1])
        .err()
        .expect("session generation mismatch must fail");
    assert_eq!(
        err_sess.kind,
        FieldErrorKind::SessionGenerationMismatch {
            expected: SessionGeneration::new(1),
            actual: SessionGeneration::new(2)
        }
    );

    let ctx1 = b1.trusted.plugin_context(&b1.session, &b1.keys[1]).unwrap();
    let registry = SchemaRegistry::fallout4_proven();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    let mut frame_from_s2 = None;
    let bind2 = b2
        .trusted
        .bind_source(&b2.session, &b2.keys[1], &b2.sources[1])
        .unwrap();
    run_prep_fields_with_session(
        &PrepSession::new(Config::default()),
        &registry,
        &[bind2],
        ExtractLimits::default(),
        |ev| {
            if let FieldStreamEvent::BeginGroup { frame, .. } = ev {
                frame_from_s2 = Some(frame.clone());
            }
            Ok(true)
        },
    )
    .unwrap();
    let foreign_frame = frame_from_s2.unwrap();

    let mut checked = false;
    walk_plugin(
        &mod_bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                if rec.seq == 1 {
                    let env =
                        VerifiedRecordEnvelope::from_memory_source(&b1.sources[1], &rec).unwrap();
                    let view = decoder
                        .decode_from_memory_source(&b1.sources[1], &env, None)
                        .unwrap();

                    let err_foreign_src =
                        extract_record_view(&registry, ctx1, &view, &[foreign_frame.clone()])
                            .unwrap_err();
                    assert!(matches!(
                        err_foreign_src.kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let wrong_slot_frame = GroupFrame {
                        group_id: foreign_frame.group_id,
                        parent_group_id: None,
                        depth: 0,
                        header_span: ByteSpan::new(0, 24),
                        total_span: ByteSpan::new(0, 24),
                        header: GroupHeader {
                            size: 24,
                            label: FOURCC_LCTN.0,
                            group_type_raw: 0,
                            tail: [0; 8],
                        },
                        label_kind: GroupLabelKind::RecordType(FOURCC_LCTN),
                        parent_form_id: None,
                        source_generation: view.binding().source_generation,
                        source_instance: view.binding().source_instance,
                        source_slot: b1.session.plugin_slot(&b1.keys[0]).unwrap(),
                    };
                    let err_wrong_slot =
                        extract_record_view(&registry, ctx1, &view, &[wrong_slot_frame])
                            .unwrap_err();
                    assert!(matches!(
                        err_wrong_slot.kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let err_missing_group =
                        extract_record_view(&registry, ctx1, &view, &[]).unwrap_err();
                    assert!(matches!(
                        err_missing_group.kind,
                        FieldErrorKind::GroupNestingMismatch { .. }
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
fn large_form_id_array_under_small_structural_budget_and_prep_extract_limits() {
    let kwda = FourCc(*b"KWDA");
    let rec_tag = FourCc(*b"ARR1");
    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            rec_tag,
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![FieldRule::root(
                kwda,
                FieldKind::FormIdArray,
                Cardinality::ExactlyOne,
                OrderConstraint::Any,
            )],
        ))
        .unwrap()
        .build();

    let count: u32 = 1024;
    let mut ids = Vec::with_capacity((count * 4) as usize);
    for i in 0..count {
        ids.extend_from_slice(&(0x0000_0800 + i).to_le_bytes());
    }
    let body = common::subrecord(kwda, &ids);
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(1, 0x2000), &[], &[]);
    plugin.extend_from_slice(&common::record(
        rec_tag,
        0,
        0x0000_0800,
        FALLOUT4_INTERNAL_VERSION,
        &body,
    ));

    let bundle = common::build_bundle(
        &[("LargeArr.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let binding = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[0], &bundle.sources[0])
        .unwrap();

    let prep_tight = PrepSession::new(Config {
        workers: 2,
        window_bytes: 64,
        decode: DecodeLimits::strict_subrecords(),
        ..Config::default()
    });
    let err_limit = run_prep_fields_with_session(
        &prep_tight,
        &registry,
        &[binding],
        ExtractLimits {
            max_form_refs_per_array: 256,
            ..ExtractLimits::default()
        },
        |_| Ok(true),
    )
    .unwrap_err();
    assert!(matches!(
        err_limit,
        PrepFieldsError::Field(FieldError {
            kind: FieldErrorKind::FormRefLimitExceeded {
                count: 1024,
                limit: 256
            },
            position: Some(ck_prep::Position { file: 0, event: 1 }),
            ..
        })
    ));
    assert_eq!(prep_tight.reserved_bytes(), 0);

    let prep_struct = PrepSession::new(Config {
        workers: 2,
        window_bytes: 64,
        decode: DecodeLimits::strict_subrecords(),
        ..Config::default()
    });
    let mut small_struct_budget = MaterializeBudget::with_limits(1024 * 1024, 512);
    let err_struct = run_prep_fields_with_session(
        &prep_struct,
        &registry,
        &[binding],
        ExtractLimits::default(),
        |ev| {
            if let FieldStreamEvent::Record { facts, .. } = ev {
                if facts.record_seq == 1 {
                    let _ = materialize_record(
                        &facts,
                        OpaqueRetention::SpanOnly,
                        &mut small_struct_budget,
                    )?;
                }
            }
            Ok(true)
        },
    )
    .unwrap_err();
    assert!(matches!(
        err_struct,
        PrepFieldsError::Field(FieldError {
            kind: FieldErrorKind::StructuralBudgetExceeded { limit: 512, .. },
            position: Some(ck_prep::Position { file: 0, event: 1 }),
            ..
        })
    ));
    assert_eq!(small_struct_budget.used_bytes(), 0);
    assert_eq!(small_struct_budget.used_structural_bytes(), 0);
    assert_eq!(prep_struct.reserved_bytes(), 0);
}
