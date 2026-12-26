mod common;

use ck_fields::{
    materialize_record, run_prep_fields, Cardinality, ExtractLimits, FieldKind, FieldRule,
    FieldStreamEvent, MaterializeBudget, OpaqueRetention, OrderConstraint, RecordSchema,
    SchemaCoverage, SchemaRegistry, SchemaRegistryBuilder, VersionSpec, FALLOUT4_INTERNAL_VERSION,
    FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{KeyProfile, LocalFormNumber, SessionGeneration, StableFormKey};
use ck_prep::Config as PrepConfig;
use ck_store::{
    build_registry_from_prep, FieldRetentionPolicy, FormRegistryBuilder, PrepRegistryError,
    RegistryErrorKind, RegistryLimits,
};

use common::{build_bundle, default_hedr, group, record, subrecord, tes4_record};

#[test]
fn edid_interior_nul_and_edge_cases_match_module_08_on_view_and_owned() {
    let cases: &[(&[u8], &[u8], bool, bool)] = &[
        (b"", b"", false, false),
        (b"\0", b"", true, false),
        (b"NoTerminator", b"NoTerminator", false, false),
        (b"Inner\0Nul\0", b"Inner\0Nul", true, true),
        (b"NormalEdid\0", b"NormalEdid", true, false),
    ];

    let mut base = tes4_record(
        FILE_FLAG_ESM,
        default_hedr(cases.len() as u32, 0x900),
        &[],
        &[],
    );
    let mut recs_bytes = Vec::new();
    for (idx, &(raw, _, _, _)) in cases.iter().enumerate() {
        let rec = record(
            FOURCC_LCTN,
            0,
            0x0000_0801 + idx as u32,
            FALLOUT4_INTERNAL_VERSION,
            &subrecord(FOURCC_EDID, raw),
        );
        recs_bytes.extend_from_slice(&rec);
    }
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &recs_bytes));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(600),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();

    let reg_view = bundle.build_registry_default(&schema);

    let bindings = bundle.bindings();
    let ctx = bindings[0].context();
    let mut owned_builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    owned_builder.begin_plugin(ctx).unwrap();
    let mut mat = MaterializeBudget::new(64 * 1024);
    run_prep_fields(PrepConfig::default(), &schema, &bindings, |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                owned_builder.push_begin_group(ctx, frame).unwrap();
            }
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                let owned = materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat)
                    .unwrap();
                owned_builder
                    .push_record_owned(ctx, owned, position.event)
                    .unwrap();
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => {
                owned_builder.push_end_group(ctx, eg).unwrap();
            }
        }
        Ok(true)
    })
    .unwrap();
    owned_builder.finish_plugin(ctx).unwrap();
    let reg_owned = owned_builder.build().unwrap();

    for reg in [&reg_view, &reg_owned] {
        assert_eq!(reg.stats().form_count, cases.len());
        assert_eq!(reg.empty_edid_versions().len(), 2);

        for (idx, &(raw, expected_text, expected_nul, expected_interior)) in
            cases.iter().enumerate()
        {
            let key = StableFormKey::new(
                bundle.keys[0].clone(),
                LocalFormNumber::from_regular_24(0x801 + idx as u32).unwrap(),
            );
            let form = reg.form_by_stable_key(&key).unwrap();
            let ver = reg.version(form.versions[0]).unwrap();
            let edid = ver.editor_id().expect("proven EDID");
            assert_eq!(edid.raw_bytes(), raw);
            assert_eq!(edid.text_bytes(), expected_text);
            assert_eq!(edid.text_len(), expected_text.len());
            assert_eq!(edid.nul_terminated(), expected_nul);
            assert_eq!(edid.has_interior_nul(), expected_interior);
        }

        let inner_exact = reg.lookup_edid_exact(b"Inner\0Nul");
        assert_eq!(inner_exact.versions.len(), 1);
        assert_eq!(inner_exact.match_count, 1);
        assert!(!inner_exact.is_ambiguous);

        let inner_ci = reg.lookup_edid_ascii_ci(b"INNER\0NUL");
        assert_eq!(inner_ci.versions, inner_exact.versions);

        let truncated_miss = reg.lookup_edid_exact(b"Inner");
        assert!(truncated_miss.versions.is_empty());

        let normal_exact = reg.lookup_edid_exact(b"NormalEdid");
        assert_eq!(normal_exact.versions.len(), 1);
        assert_eq!(
            reg.lookup_edid_ascii_ci(b"normaledid").versions,
            normal_exact.versions
        );

        let empty_exact = reg.lookup_edid_exact(b"");
        assert_eq!(empty_exact.versions.len(), 2);
        assert!(empty_exact.is_ambiguous);
    }
}

#[test]
fn exact_preflight_budget_boundaries_on_view_owned_and_duplicate_edids() {
    let multi_edid_schema = SchemaRegistryBuilder::from_fallout4_proven()
        .with_schema(RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Partial,
            vec![FieldRule::root(
                FOURCC_EDID,
                FieldKind::EditorId,
                Cardinality::ZeroOrMore,
                OrderConstraint::Any,
            )],
        ))
        .unwrap()
        .build();

    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(2, 0x900), &[], &[]);
    let body_twin_same = [
        subrecord(FOURCC_EDID, b"TwinSame\0"),
        subrecord(FOURCC_EDID, b"TwinSame\0"),
    ]
    .concat();
    let body_twin_case = [
        subrecord(FOURCC_EDID, b"CasePair\0"),
        subrecord(FOURCC_EDID, b"CASEPAIR\0"),
    ]
    .concat();
    let r1 = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &body_twin_same,
    );
    let r2 = record(
        FOURCC_LCTN,
        0,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &body_twin_case,
    );
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[r1.as_slice(), r2.as_slice()].concat(),
    ));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(610),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let bindings = bundle.bindings();
    let ctx = bindings[0].context();

    let compact_ref = bundle.build_registry_default(&multi_edid_schema);
    let exact_compact_edid_bytes = compact_ref.memory().used_edid_bytes();
    let exact_compact_total_bytes = compact_ref.memory().used_total_bytes();
    assert_eq!(exact_compact_edid_bytes, (9 * 4) as u64);

    let single_twin_body = subrecord(FOURCC_EDID, b"TwinSame\0");
    let mut single_base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    single_base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &record(
            FOURCC_LCTN,
            0,
            0x0000_0801,
            FALLOUT4_INTERNAL_VERSION,
            &single_twin_body,
        ),
    ));
    let mut double_base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    double_base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &record(
            FOURCC_LCTN,
            0,
            0x0000_0801,
            FALLOUT4_INTERNAL_VERSION,
            &body_twin_same,
        ),
    ));
    let b_single = build_bundle(
        &[("Base.esm", 1, &single_base, false)],
        SessionGeneration::new(611),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let b_double = build_bundle(
        &[("Base.esm", 1, &double_base, false)],
        SessionGeneration::new(612),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg_single = b_single.build_registry_default(&multi_edid_schema);
    let reg_double = b_double.build_registry_default(&multi_edid_schema);
    let expected_dup_delta = (std::mem::size_of::<ck_store::ProvenEditorId>() as u64)
        + 9
        + (std::mem::size_of::<ck_store::VersionHandle>() as u64) * 2;
    assert_eq!(
        reg_double.memory().used_total_bytes() - reg_single.memory().used_total_bytes(),
        expected_dup_delta
    );

    let ok_exact_compact = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bindings,
        &multi_edid_schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            max_edid_bytes_total: exact_compact_edid_bytes,
            max_total_memory_bytes: exact_compact_total_bytes,
            ..RegistryLimits::default()
        },
    )
    .unwrap();
    assert_eq!(ok_exact_compact.registry.stats().form_count, 2);

    let err_edid_minus_1 = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bindings,
        &multi_edid_schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            max_edid_bytes_total: exact_compact_edid_bytes - 1,
            max_total_memory_bytes: exact_compact_total_bytes,
            ..RegistryLimits::default()
        },
    )
    .unwrap_err();
    assert!(matches!(
        err_edid_minus_1,
        PrepRegistryError::Registry(err)
            if matches!(err.kind, RegistryErrorKind::EdidBudgetExceeded { .. })
    ));

    let err_total_minus_1 = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bindings,
        &multi_edid_schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            max_edid_bytes_total: exact_compact_edid_bytes,
            max_total_memory_bytes: exact_compact_total_bytes - 1,
            ..RegistryLimits::default()
        },
    )
    .unwrap_err();
    assert!(matches!(
        err_total_minus_1,
        PrepRegistryError::Registry(err)
            if matches!(err.kind, RegistryErrorKind::MemoryBudgetExceeded { .. })
    ));

    let retained_policy = FieldRetentionPolicy::RetainOwnedFields {
        opaque_retention: OpaqueRetention::CopyWithinBudget,
        materialize_budget: MaterializeBudget::new(64 * 1024),
    };
    let retained_view_ref = bundle
        .build_registry(
            &multi_edid_schema,
            PrepConfig::default(),
            RegistryLimits {
                field_retention: retained_policy,
                ..RegistryLimits::default()
            },
        )
        .registry;
    let exact_retained_view_total = retained_view_ref.memory().used_total_bytes();
    assert!(exact_retained_view_total > exact_compact_total_bytes);

    let view_retained_too_tight = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bindings,
        &multi_edid_schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            field_retention: retained_policy,
            max_total_memory_bytes: exact_compact_total_bytes,
            ..RegistryLimits::default()
        },
    )
    .unwrap_err();
    assert!(matches!(
        view_retained_too_tight,
        PrepRegistryError::Registry(err)
            if matches!(err.kind, RegistryErrorKind::MemoryBudgetExceeded { .. })
    ));

    let mut frame = None;
    let mut owned_recs = Vec::new();
    let mut end_ev = None;
    let mut mat = MaterializeBudget::new(64 * 1024);
    run_prep_fields(
        PrepConfig::default(),
        &multi_edid_schema,
        &bindings,
        |event| {
            match event {
                FieldStreamEvent::BeginGroup { frame: f, .. } => frame = Some(f.clone()),
                FieldStreamEvent::Record {
                    position, facts, ..
                } => {
                    owned_recs.push((
                        position.event,
                        materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat)
                            .unwrap(),
                    ));
                }
                FieldStreamEvent::EndGroup { event: eg, .. } => end_ev = Some(eg),
            }
            Ok(true)
        },
    )
    .unwrap();
    let frame = frame.unwrap();
    let end_ev = end_ev.unwrap();

    let run_owned = |limits: RegistryLimits| {
        let mut b =
            FormRegistryBuilder::new(&bundle.plan, &bundle.session, &bundle.trusted, limits)?;
        b.begin_plugin(ctx)?;
        b.push_record_owned(ctx, owned_recs[0].1.clone(), owned_recs[0].0)?;
        b.push_begin_group(ctx, &frame)?;
        b.push_record_owned(ctx, owned_recs[1].1.clone(), owned_recs[1].0)?;
        b.push_record_owned(ctx, owned_recs[2].1.clone(), owned_recs[2].0)?;
        b.push_end_group(ctx, end_ev)?;
        b.finish_plugin(ctx)?;
        b.build()
    };

    let owned_compact_ok = run_owned(RegistryLimits {
        max_edid_bytes_total: exact_compact_edid_bytes,
        max_total_memory_bytes: exact_compact_total_bytes,
        ..RegistryLimits::default()
    })
    .unwrap();
    assert_eq!(owned_compact_ok.stats().form_count, 2);
    assert_eq!(
        owned_compact_ok.memory().used_total_bytes(),
        exact_compact_total_bytes
    );

    let owned_edid_fail = run_owned(RegistryLimits {
        max_edid_bytes_total: exact_compact_edid_bytes - 1,
        max_total_memory_bytes: exact_compact_total_bytes,
        ..RegistryLimits::default()
    })
    .unwrap_err();
    assert!(matches!(
        owned_edid_fail.kind,
        RegistryErrorKind::EdidBudgetExceeded { .. }
    ));

    let owned_retained_ref = run_owned(RegistryLimits {
        field_retention: retained_policy,
        ..RegistryLimits::default()
    })
    .unwrap();
    let exact_retained_owned_total = owned_retained_ref.memory().used_total_bytes();
    assert!(exact_retained_owned_total >= exact_retained_view_total);

    let owned_retained_ok = run_owned(RegistryLimits {
        field_retention: retained_policy,
        max_total_memory_bytes: exact_retained_owned_total,
        ..RegistryLimits::default()
    })
    .unwrap();
    assert_eq!(owned_retained_ok.stats().form_count, 2);

    let owned_retained_fail = run_owned(RegistryLimits {
        field_retention: retained_policy,
        max_total_memory_bytes: exact_retained_owned_total - 1,
        ..RegistryLimits::default()
    })
    .unwrap_err();
    assert!(matches!(
        owned_retained_fail.kind,
        RegistryErrorKind::MemoryBudgetExceeded { .. }
    ));
}

#[test]
fn max_versions_per_form_zero_rejects_first_version_of_new_form_but_allows_tes4_only_plugin() {
    let tes4_only = tes4_record(FILE_FLAG_ESM, default_hedr(0, 0x900), &[], &[]);
    let bundle_empty = build_bundle(
        &[("Empty.esm", 1, &tes4_only, false)],
        SessionGeneration::new(620),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let empty_bindings = bundle_empty.bindings();
    let ok_empty = build_registry_from_prep(
        &bundle_empty.plan,
        &bundle_empty.session,
        &bundle_empty.trusted,
        &empty_bindings,
        &SchemaRegistry::fallout4_proven(),
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            max_versions_per_form: 0,
            ..RegistryLimits::default()
        },
    )
    .unwrap();
    assert_eq!(ok_empty.registry.stats().form_count, 0);
    assert_eq!(ok_empty.registry.stats().version_count, 0);

    let mut with_one = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let rec = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"SingleForm\0"),
    );
    with_one.extend_from_slice(&group(FOURCC_LCTN.0, 0, &rec));

    let bundle_one = build_bundle(
        &[("One.esm", 1, &with_one, false)],
        SessionGeneration::new(621),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let one_bindings = bundle_one.bindings();
    let err = build_registry_from_prep(
        &bundle_one.plan,
        &bundle_one.session,
        &bundle_one.trusted,
        &one_bindings,
        &SchemaRegistry::fallout4_proven_with_experimental_lctn(),
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            max_versions_per_form: 0,
            ..RegistryLimits::default()
        },
    )
    .unwrap_err();
    assert!(matches!(
        err,
        PrepRegistryError::Registry(r)
            if matches!(
                r.kind,
                RegistryErrorKind::VersionsPerFormLimitExceeded { count: 1, limit: 0 }
            )
    ));
}
