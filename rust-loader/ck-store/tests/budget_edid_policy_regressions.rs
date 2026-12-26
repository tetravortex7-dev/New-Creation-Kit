mod common;

use ck_fields::{
    materialize_record, run_prep_fields, Cardinality, EditorIdOwned, FieldEntryOwned,
    FieldErrorKind, FieldKind, FieldRule, FieldStreamEvent, FieldValueOwned, MaterializeBudget,
    OpaqueRetention, OrderConstraint, RecordBodyOwned, RecordSchema, SchemaCoverage,
    SchemaRegistry, SchemaRegistryBuilder, VersionSpec, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID,
    FOURCC_LCTN,
};
use ck_format::{FourCc, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, LocalFormNumber, SessionGeneration, StableFormKey};
use ck_prep::Config as PrepConfig;
use ck_store::{
    AmbiguityReason, DeletedVersionPolicy, DuplicateInPluginPolicy, FieldRetentionPolicy,
    FormRegistryBuilder, IgnoredVersionPolicy, InjectionPolicy, RegistryErrorKind, RegistryLimits,
    StandaloneWinnerPolicy, WinnerOutcome, WinnerPolicy, WinnerPolicyAuthority,
    RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED,
};

use common::{build_bundle, default_hedr, group, record, subrecord, tes4_record, FOURCC_MISC};

#[test]
fn defect5_and_6_owned_retention_respects_materialize_budget_opaque_policy_and_build_budget() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let opaque_body = subrecord(FourCc(*b"FULL"), &[0xAB; 64]);
    let rec = record(
        FOURCC_MISC,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &opaque_body,
    );
    base.extend_from_slice(&group(FOURCC_MISC.0, 0, &rec));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(530),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven();
    let bindings = bundle.bindings();
    let ctx = bindings[0].context();

    let mut mat = MaterializeBudget::new(64 * 1024);
    let mut frame = None;
    let mut recs = Vec::new();
    let mut end_ev = None;
    run_prep_fields(PrepConfig::default(), &schema, &bindings, |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame: f, .. } => frame = Some(f.clone()),
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                recs.push((
                    position.event,
                    materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat)
                        .unwrap(),
                ));
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => end_ev = Some(eg),
        }
        Ok(true)
    })
    .unwrap();
    let frame = frame.unwrap();
    let end_ev = end_ev.unwrap();

    let tiny_copied_limits = RegistryLimits {
        field_retention: FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::CopyWithinBudget,
            materialize_budget: MaterializeBudget::new(8),
        },
        ..RegistryLimits::default()
    };
    let mut b_copied = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        tiny_copied_limits,
    )
    .unwrap();
    b_copied.begin_plugin(ctx).unwrap();
    b_copied
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_copied.push_begin_group(ctx, &frame).unwrap();
    let err = b_copied
        .push_record_owned(ctx, recs[1].1.clone(), recs[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::Field(fe) if matches!(fe.kind, FieldErrorKind::MaterializeBudgetExceeded { .. })
    ));

    let mut bloated_owned = recs[1].1.clone();
    if let RecordBodyOwned::OpaqueRecord {
        raw_body: Some(ref mut v),
        ..
    } = bloated_owned.body
    {
        v.reserve(16_384);
    }
    let tight_structural_limits = RegistryLimits {
        field_retention: FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::CopyWithinBudget,
            materialize_budget: MaterializeBudget::with_limits(4096, 4096),
        },
        ..RegistryLimits::default()
    };
    let mut b_struct = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        tight_structural_limits,
    )
    .unwrap();
    b_struct.begin_plugin(ctx).unwrap();
    b_struct
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_struct.push_begin_group(ctx, &frame).unwrap();
    let err = b_struct
        .push_record_owned(ctx, bloated_owned, recs[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::Field(fe) if matches!(fe.kind, FieldErrorKind::StructuralBudgetExceeded { .. })
    ));

    let span_only_limits = RegistryLimits {
        field_retention: FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::SpanOnly,
            materialize_budget: MaterializeBudget::new(64 * 1024),
        },
        ..RegistryLimits::default()
    };
    let mut b_span = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        span_only_limits,
    )
    .unwrap();
    b_span.begin_plugin(ctx).unwrap();
    b_span
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_span.push_begin_group(ctx, &frame).unwrap();
    b_span
        .push_record_owned(ctx, recs[1].1.clone(), recs[1].0)
        .unwrap();
    b_span.push_end_group(ctx, end_ev).unwrap();
    b_span.finish_plugin(ctx).unwrap();
    let reg_span = b_span.build().unwrap();
    let vh = reg_span.versions_in_load_order()[0];
    let retained = reg_span.version(vh).unwrap().retained_fields().unwrap();
    assert!(matches!(
        retained.body,
        RecordBodyOwned::OpaqueRecord { raw_body: None, .. }
    ));

    let mut b_probe = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_probe.begin_plugin(ctx).unwrap();
    b_probe
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_probe.push_begin_group(ctx, &frame).unwrap();
    b_probe
        .push_record_owned(ctx, recs[1].1.clone(), recs[1].0)
        .unwrap();
    b_probe.push_end_group(ctx, end_ev).unwrap();
    b_probe.finish_plugin(ctx).unwrap();
    let pre_build_used = b_probe.memory().used_total_bytes();
    let finalized = b_probe.build().unwrap();
    assert!(finalized.memory().used_total_bytes() > pre_build_used);

    let mut b_tight_build = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits {
            max_total_memory_bytes: pre_build_used,
            ..RegistryLimits::default()
        },
    )
    .unwrap();
    b_tight_build.begin_plugin(ctx).unwrap();
    b_tight_build
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_tight_build.push_begin_group(ctx, &frame).unwrap();
    b_tight_build
        .push_record_owned(ctx, recs[1].1.clone(), recs[1].0)
        .unwrap();
    b_tight_build.push_end_group(ctx, end_ev).unwrap();
    b_tight_build.finish_plugin(ctx).unwrap();
    let build_err = b_tight_build.build().unwrap_err();
    assert!(matches!(
        build_err.kind,
        RegistryErrorKind::MemoryBudgetExceeded { .. }
    ));
}

#[test]
fn defect7_and_8_multi_edid_preserved_and_corrupt_editor_id_owned_poisons_without_panic() {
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
    let body_two_distinct = [
        subrecord(FOURCC_EDID, b"FirstAlias\0"),
        subrecord(FOURCC_EDID, b"SecondAlias\0"),
    ]
    .concat();
    let body_two_identical = [
        subrecord(FOURCC_EDID, b"TwinAlias\0"),
        subrecord(FOURCC_EDID, b"TwinAlias\0"),
    ]
    .concat();
    let r1 = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &body_two_distinct,
    );
    let r2 = record(
        FOURCC_LCTN,
        0,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &body_two_identical,
    );
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[r1.as_slice(), r2.as_slice()].concat(),
    ));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(540),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&multi_edid_schema);

    let key1 = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    let f1 = reg.form_by_stable_key(&key1).unwrap();
    let v1 = reg.version(f1.versions[0]).unwrap();
    assert!(v1.has_multiple_editor_ids());
    assert_eq!(v1.editor_ids().len(), 2);
    assert_eq!(v1.editor_ids()[0].text_bytes(), b"FirstAlias");
    assert_eq!(v1.editor_ids()[1].text_bytes(), b"SecondAlias");
    assert_eq!(reg.form_all_editor_ids(f1.handle).unwrap()[0].1.len(), 2);
    assert_eq!(
        reg.lookup_edid_exact(b"FirstAlias").versions,
        vec![v1.handle]
    );
    assert_eq!(
        reg.lookup_edid_exact(b"SecondAlias").versions,
        vec![v1.handle]
    );
    assert_eq!(
        reg.lookup_edid_ascii_ci(b"SECONDALIAS").versions,
        vec![v1.handle]
    );

    let twin = reg.lookup_edid_exact(b"TwinAlias");
    assert_eq!(twin.match_count, 2);
    assert_eq!(twin.versions.len(), 1);
    assert_eq!(twin.forms.len(), 1);
    assert!(twin.is_ambiguous);

    let bindings = bundle.bindings();
    let ctx = bindings[0].context();
    let mut mat = MaterializeBudget::new(64 * 1024);
    let mut frame = None;
    let mut recs = Vec::new();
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
                    recs.push((
                        position.event,
                        materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat)
                            .unwrap(),
                    ));
                }
                FieldStreamEvent::EndGroup { .. } => {}
            }
            Ok(true)
        },
    )
    .unwrap();
    let frame = frame.unwrap();

    let mut corrupt_oob = recs[1].1.clone();
    if let RecordBodyOwned::Parsed {
        ref mut entries, ..
    } = corrupt_oob.body
    {
        if let FieldEntryOwned::Known {
            value: FieldValueOwned::EditorId(ref mut edid),
            ..
        } = entries[0]
        {
            *edid = EditorIdOwned {
                raw_bytes: vec![b'A', 0],
                text_len: 99,
                nul_terminated: true,
                has_interior_nul: false,
            };
        }
    }
    let mut b_oob = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_oob.begin_plugin(ctx).unwrap();
    b_oob
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_oob.push_begin_group(ctx, &frame).unwrap();
    let err = b_oob
        .push_record_owned(ctx, corrupt_oob, recs[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::InvalidEditorId { .. }
    ));
    assert!(b_oob.is_poisoned());

    let mut corrupt_nul = recs[1].1.clone();
    if let RecordBodyOwned::Parsed {
        ref mut entries, ..
    } = corrupt_nul.body
    {
        if let FieldEntryOwned::Known {
            value: FieldValueOwned::EditorId(ref mut edid),
            ..
        } = entries[0]
        {
            *edid = EditorIdOwned {
                raw_bytes: vec![b'A', 0, b'B', 0],
                text_len: 3,
                nul_terminated: true,
                has_interior_nul: false,
            };
        }
    }
    let mut b_nul = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_nul.begin_plugin(ctx).unwrap();
    b_nul
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_nul.push_begin_group(ctx, &frame).unwrap();
    let err = b_nul
        .push_record_owned(ctx, corrupt_nul, recs[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::InvalidEditorId { .. }
    ));
    assert!(b_nul.is_poisoned());
}

#[test]
fn winner_policy_precedence_for_ignored_duplicates_injection_and_deleted() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(3, 0x900), &[], &[]);
    let dup_active = record(FOURCC_LCTN, 0, 0x0000_0801, FALLOUT4_INTERNAL_VERSION, &[]);
    let dup_ignored = record(
        FOURCC_LCTN,
        RECORD_FLAG_IGNORED,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &[],
    );
    let del_in_base = record(
        FOURCC_LCTN,
        RECORD_FLAG_DELETED,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &[],
    );
    let active_in_base = record(FOURCC_LCTN, 0, 0x0000_0803, FALLOUT4_INTERNAL_VERSION, &[]);
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[
            dup_active.as_slice(),
            dup_ignored.as_slice(),
            del_in_base.as_slice(),
            active_in_base.as_slice(),
        ]
        .concat(),
    ));

    let mut patch = tes4_record(0, default_hedr(2, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let resurrected = record(FOURCC_LCTN, 0, 0x0000_0802, FALLOUT4_INTERNAL_VERSION, &[]);
    let del_and_ignored = record(
        FOURCC_LCTN,
        RECORD_FLAG_DELETED | RECORD_FLAG_IGNORED,
        0x0000_0803,
        FALLOUT4_INTERNAL_VERSION,
        &[],
    );
    let inj_and_ignored = record(
        FOURCC_LCTN,
        RECORD_FLAG_IGNORED,
        0x0000_0899,
        FALLOUT4_INTERNAL_VERSION,
        &[],
    );
    patch.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[
            resurrected.as_slice(),
            del_and_ignored.as_slice(),
            inj_and_ignored.as_slice(),
        ]
        .concat(),
    ));

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(550),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&SchemaRegistry::fallout4_proven());

    let strict = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible());

    let f801 = reg
        .form_by_stable_key(&StableFormKey::new(
            bundle.keys[0].clone(),
            LocalFormNumber::from_regular_24(0x801).unwrap(),
        ))
        .unwrap();
    assert_eq!(
        reg.resolve_winner(f801.handle, &strict).unwrap(),
        WinnerOutcome::ActiveWinner {
            version: f801.versions[0],
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
    let include_ignored = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        ignored_policy: IgnoredVersionPolicy::IncludeIgnored,
        duplicate_in_plugin: DuplicateInPluginPolicy::RejectAsAmbiguous,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(f801.handle, &include_ignored).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::DuplicateInSamePlugin,
            contribution_count: 2,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let f802 = reg
        .form_by_stable_key(&StableFormKey::new(
            bundle.keys[0].clone(),
            LocalFormNumber::from_regular_24(0x802).unwrap(),
        ))
        .unwrap();
    assert_eq!(
        reg.resolve_winner(f802.handle, &strict).unwrap(),
        WinnerOutcome::ActiveWinner {
            version: f802.versions[1],
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let f803 = reg
        .form_by_stable_key(&StableFormKey::new(
            bundle.keys[0].clone(),
            LocalFormNumber::from_regular_24(0x803).unwrap(),
        ))
        .unwrap();
    assert_eq!(
        reg.resolve_winner(f803.handle, &strict).unwrap(),
        WinnerOutcome::ActiveWinner {
            version: f803.versions[0],
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
    let include_ignored_tombstone = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        ignored_policy: IgnoredVersionPolicy::IncludeIgnored,
        deleted_policy: DeletedVersionPolicy::TombstoneIfWinning,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(f803.handle, &include_ignored_tombstone)
            .unwrap(),
        WinnerOutcome::Deleted {
            tombstone: f803.versions[1],
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let f899 = reg
        .form_by_stable_key(&StableFormKey::new(
            bundle.keys[0].clone(),
            LocalFormNumber::from_regular_24(0x899).unwrap(),
        ))
        .unwrap();
    let reject_inj = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        injection_policy: InjectionPolicy::RejectAllInjections,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(f899.handle, &reject_inj).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::InjectionDisallowed,
            contribution_count: 1,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
}
