mod common;

use ck_fields::{
    run_prep_fields, ExtractLimits, FieldErrorKind, FieldStreamEvent, PrepFieldsError,
    RecordFormIdFact, SchemaRegistry, TrustedPlanSnapshot, FALLOUT4_INTERNAL_VERSION,
};
use ck_format::{FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_keys::{
    KeyError, KeyProfile, LocalFormNumber, RawResolution, SessionGeneration, StableFormKey,
};
use ck_prep::Config;
use ck_store::{
    build_registry_from_prep, FormRegistry, FormRegistryBuilder, PrepRegistryError,
    RegistryErrorKind, RegistryLimits, StandaloneWinnerPolicy, WinnerPolicy,
};

use common::{build_bundle, default_hedr, group, record, tes4_record, TestBundle, FOURCC_MISC};

fn plugin(flags: u32, masters: &[(&[u8], Option<u64>)], ids: &[u32]) -> Vec<u8> {
    let mut bytes = tes4_record(flags, default_hedr(ids.len() as u32, 0x900), masters, &[]);
    let records: Vec<u8> = ids
        .iter()
        .flat_map(|&id| record(FOURCC_MISC, 0, id, FALLOUT4_INTERNAL_VERSION, &[]))
        .collect();
    bytes.extend_from_slice(&group(FOURCC_MISC.0, 0, &records));
    bytes
}

fn fixture() -> TestBundle {
    let base = plugin(FILE_FLAG_ESM, &[], &[0x801, 0, 0x030008ff]);
    let light = plugin(
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        &[(b"BASE.ESM\0", Some(0))],
        &[0x801, 0x01000801],
    );
    let patch = plugin(
        0,
        &[(b"Base.esm\0", Some(0)), (b"LIGHT.ESL\0", Some(0))],
        &[0x801, 0x01000801, 0x02000801],
    );
    build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Light.esl", 2, &light, false),
            ("Patch.esp", 3, &patch, true),
        ],
        SessionGeneration::new(901),
        KeyProfile::fallout4_candidate_conservative(),
    )
}

fn direct_registry(bundle: &TestBundle, schema: &SchemaRegistry) -> FormRegistry {
    let bindings = bundle.bindings();
    let mut builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    for binding in bindings {
        let ctx = binding.context();
        builder.begin_plugin(ctx).unwrap();
        run_prep_fields(Config::default(), schema, &[binding], |event| {
            match event {
                FieldStreamEvent::BeginGroup { frame, .. } => {
                    builder.push_begin_group(ctx, frame).unwrap();
                }
                FieldStreamEvent::Record {
                    facts, position, ..
                } => {
                    builder
                        .push_record_view(ctx, &facts, position.event)
                        .unwrap();
                }
                FieldStreamEvent::EndGroup { event, .. } => {
                    builder.push_end_group(ctx, event).unwrap();
                }
            }
            Ok(true)
        })
        .unwrap();
        builder.finish_plugin(ctx).unwrap();
    }
    builder.build().unwrap()
}

#[test]
fn verified_ids_match_independent_public_ingest_on_aliases_overlays_and_unkeyed_records() {
    let bundle = fixture();
    let schema = SchemaRegistry::fallout4_proven();
    let direct = direct_registry(&bundle, &schema);
    for workers in [1, 4] {
        let verified = bundle
            .build_registry(
                &schema,
                Config {
                    workers,
                    batch_size: if workers == 1 { 1 } else { 128 },
                    ..Config::default()
                },
                RegistryLimits::default(),
            )
            .registry;
        assert_eq!(direct.stats(), verified.stats());
        assert_eq!(verified.stats().version_count, 6);
        assert_eq!(verified.unkeyed_records_in_load_order().len(), 2);
        for (&a, &b) in direct
            .versions_in_load_order()
            .iter()
            .zip(verified.versions_in_load_order())
        {
            let a = direct.version(a).unwrap();
            let b = verified.version(b).unwrap();
            let af = direct.form(a.form_handle).unwrap();
            let bf = verified.form(b.form_handle).unwrap();
            assert_eq!(
                (&af.stable_key, af.session_key),
                (&bf.stable_key, bf.session_key)
            );
            assert_eq!(
                (
                    a.raw_header,
                    a.header_span,
                    a.payload_span,
                    a.stream_order,
                    a.record_seq,
                    a.file_event_index
                ),
                (
                    b.raw_header,
                    b.header_span,
                    b.payload_span,
                    b.stream_order,
                    b.record_seq,
                    b.file_event_index
                )
            );
            assert_eq!(
                (
                    a.relation,
                    a.target_class,
                    a.contribution_kind,
                    a.provenance_kind,
                    a.namespace_idx
                ),
                (
                    b.relation,
                    b.target_class,
                    b.contribution_kind,
                    b.provenance_kind,
                    b.namespace_idx
                )
            );
        }
        for (&a, &b) in direct
            .unkeyed_records_in_load_order()
            .iter()
            .zip(verified.unkeyed_records_in_load_order())
        {
            let a = direct.unkeyed_record(a).unwrap();
            let b = verified.unkeyed_record(b).unwrap();
            assert_eq!(a.form_id_fact, b.form_id_fact);
            assert_eq!(
                (a.header_span, a.payload_span, a.stream_order, a.record_seq),
                (b.header_span, b.payload_span, b.stream_order, b.record_seq)
            );
        }
        let policy =
            WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible());
        for &handle in direct.forms_in_canonical_key_order() {
            let f = direct.form(handle).unwrap();
            let other = verified.form_by_stable_key(&f.stable_key).unwrap();
            assert_eq!(f.versions.len(), other.versions.len());
            let wa = direct
                .resolve_winner(handle, &policy)
                .unwrap()
                .active_version()
                .unwrap();
            let wb = verified
                .resolve_winner(other.handle, &policy)
                .unwrap()
                .active_version()
                .unwrap();
            assert_eq!(
                direct.version(wa).unwrap().stream_order,
                verified.version(wb).unwrap().stream_order
            );
        }
    }
}

#[test]
fn public_ingest_still_rejects_forged_consistent_wrong_key() {
    let bundle = fixture();
    let schema = SchemaRegistry::fallout4_proven();
    let binding = bundle.bindings()[0];
    let ctx = binding.context();
    let mut builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    builder.begin_plugin(ctx).unwrap();
    let stopped = run_prep_fields(Config::default(), &schema, &[binding], |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                builder.push_begin_group(ctx, frame).unwrap();
            }
            FieldStreamEvent::Record {
                mut facts,
                position,
                ..
            } if facts.record_seq == 1 => {
                let RecordFormIdFact::Form(fact) = &mut facts.form_id else {
                    panic!("missing fact")
                };
                let RawResolution::Resolved(resolved) = &mut fact.resolution else {
                    panic!("missing resolution")
                };
                let forged = StableFormKey::new(
                    ctx.plugin_key().clone(),
                    LocalFormNumber::from_regular_24(0x802).unwrap(),
                );
                resolved.stable_key = forged.clone();
                fact.session_key = Some(ctx.resolver().stable_to_session(&forged).unwrap());
                assert!(matches!(
                    builder
                        .push_record_view(ctx, &facts, position.event)
                        .unwrap_err()
                        .kind,
                    RegistryErrorKind::FormIdFactMismatch { .. }
                ));
                return Ok(false);
            }
            FieldStreamEvent::Record {
                facts, position, ..
            } => builder
                .push_record_view(ctx, &facts, position.event)
                .unwrap(),
            FieldStreamEvent::EndGroup { .. } => panic!("must stop before group end"),
        }
        Ok(true)
    });
    assert!(stopped.is_err());
    assert!(builder.is_poisoned());
}

#[test]
fn independent_plan_snapshot_and_malformed_light_definition_fail_closed() {
    let bundle = fixture();
    let schema = SchemaRegistry::fallout4_proven();
    let other = TrustedPlanSnapshot::build(
        &bundle.plan,
        &bundle.session,
        bundle.trusted.mast_nul_policy(),
        &bundle.snapshots,
    )
    .unwrap();
    let bindings: Vec<_> = bundle
        .keys
        .iter()
        .zip(&bundle.sources)
        .map(|(key, source)| other.bind_source(&bundle.session, key, source).unwrap())
        .collect();
    let err = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bindings,
        &schema,
        Config::default(),
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(
        matches!(err, PrepRegistryError::Registry(e) if matches!(e.kind,
        RegistryErrorKind::PlanSnapshotMismatch { .. }))
    );

    let base = plugin(FILE_FLAG_ESM, &[], &[0x801]);
    let malformed = plugin(
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        &[(b"Base.esm\0", Some(0))],
        &[0x01001801],
    );
    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Bad.esl", 2, &malformed, false),
        ],
        SessionGeneration::new(902),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let err = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bundle.bindings(),
        &schema,
        Config {
            workers: 4,
            batch_size: 128,
            ..Config::default()
        },
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(
        matches!(err, PrepRegistryError::PrepFields(PrepFieldsError::Field(e))
        if matches!(e.kind, FieldErrorKind::Key(KeyError::LocalIdExceedsNamespaceWidth { .. }))
            && e.record_seq == Some(1) && e.position.unwrap().file == 1)
    );
}

#[test]
fn public_ingest_equal_alias_keeps_resolver_canonical_raw_spelling() {
    let bundle = fixture();
    let schema = SchemaRegistry::fallout4_proven();
    let binding = bundle.bindings()[0];
    let ctx = binding.context();
    let mut builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    builder.begin_plugin(ctx).unwrap();
    let alias = ck_masters::parse_plugin_key(
        b"BASE.ESM",
        ck_masters::NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    assert_eq!(&alias, ctx.plugin_key());
    assert_ne!(alias.raw_name(), ctx.plugin_key().raw_name());
    run_prep_fields(Config::default(), &schema, &[binding], |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                builder.push_begin_group(ctx, frame).unwrap();
            }
            FieldStreamEvent::Record {
                mut facts,
                position,
                ..
            } => {
                if facts.record_seq == 1 {
                    let RecordFormIdFact::Form(fact) = &mut facts.form_id else {
                        panic!("missing fact")
                    };
                    let RawResolution::Resolved(resolved) = &mut fact.resolution else {
                        panic!("missing resolution")
                    };
                    resolved.stable_key =
                        StableFormKey::new(alias.clone(), resolved.stable_key.local());
                }
                builder
                    .push_record_view(ctx, &facts, position.event)
                    .unwrap();
            }
            FieldStreamEvent::EndGroup { event, .. } => {
                builder.push_end_group(ctx, event).unwrap();
            }
        }
        Ok(true)
    })
    .unwrap();
    builder.finish_plugin(ctx).unwrap();
    let registry = builder.build().unwrap();
    let key = StableFormKey::new(
        ctx.plugin_key().clone(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    assert_eq!(
        registry
            .form_by_stable_key(&key)
            .unwrap()
            .stable_key
            .namespace()
            .raw_name(),
        ctx.plugin_key().raw_name()
    );
}

#[test]
fn self_namespace_boundary_after_last_master_matches_public_ingest() {
    let base = plugin(FILE_FLAG_ESM, &[], &[0x801]);
    let patch = plugin(
        0,
        &[(b"bASE.eSm\0", Some(0))],
        &[0x01000801, 0x801, 0x02000801],
    );
    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, true),
        ],
        SessionGeneration::new(936),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven();
    let direct = direct_registry(&bundle, &schema);
    let verified = bundle
        .build_registry(&schema, Config::default(), RegistryLimits::default())
        .registry;
    for registry in [&direct, &verified] {
        assert_eq!(registry.unkeyed_records_in_load_order().len(), 1);
        let namespaces: Vec<_> = registry
            .versions_in_load_order()
            .iter()
            .map(|&handle| {
                let version = registry.version(handle).unwrap();
                registry
                    .plugin(version.namespace_idx)
                    .unwrap()
                    .key
                    .raw_name()
            })
            .collect();
        assert_eq!(
            namespaces,
            [
                bundle.keys[0].raw_name(),
                bundle.keys[1].raw_name(),
                bundle.keys[0].raw_name()
            ]
        );
    }
    assert_eq!(direct.stats(), verified.stats());
}
