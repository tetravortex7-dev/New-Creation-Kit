mod common;

use ck_fields::{
    run_prep_fields, FieldStreamEvent, SchemaRegistry, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID,
    FOURCC_LCTN,
};
use ck_format::{FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_keys::{
    FormNamespaceClass, KeyProfile, LocalFormNumber, NamespaceRelation, ProvenanceKind,
    SessionGeneration, StableFormKey,
};
use ck_prep::Config as PrepConfig;
use ck_store::{
    AmbiguityReason, ConfirmedRuleTable, ConfirmedTypeRule, ContributionKind, DeletedVersionPolicy,
    DuplicateInPluginPolicy, FormRegistryBuilder, FormTypeState, IgnoredVersionPolicy,
    InjectionPolicy, LayerOrderRule, PluginIdx, RegistryLimits, StandaloneWinnerPolicy,
    TypeConflictPolicy, UnconfirmedWinnerReason, WinnerOutcome, WinnerPolicy,
    WinnerPolicyAuthority, RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED,
    RECORD_FLAG_INITIALLY_DISABLED, RECORD_FLAG_QUEST_OR_PERSISTENT,
};

use common::{
    build_bundle, default_hedr, experimental_lctn_and_misc_schema, group, record, subrecord,
    tes4_record, FOURCC_MISC,
};

#[test]
fn three_layers_overrides_injections_and_explicit_winner_policies() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(2, 0x900), &[], &[]);
    let base_lctn = record(
        FOURCC_LCTN,
        RECORD_FLAG_QUEST_OR_PERSISTENT,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"BaseLoc\0"),
    );
    let base_deleted_later = record(
        FOURCC_LCTN,
        0,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"ToBeDeleted\0"),
    );
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[base_lctn.as_slice(), base_deleted_later.as_slice()].concat(),
    ));

    let mut mid = tes4_record(
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        default_hedr(3, 0x900),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );
    let mid_override = record(
        FOURCC_LCTN,
        RECORD_FLAG_INITIALLY_DISABLED,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"MidLoc\0"),
    );
    let mid_injected = record(
        FOURCC_LCTN,
        0,
        0x0000_0850,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"InjectedByMid\0"),
    );
    let mid_own_esl = record(
        FOURCC_LCTN,
        0,
        0x0100_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"MidOwnEsl\0"),
    );
    mid.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[
            mid_override.as_slice(),
            mid_injected.as_slice(),
            mid_own_esl.as_slice(),
        ]
        .concat(),
    ));

    let mut top = tes4_record(
        0,
        default_hedr(3, 0x900),
        &[(b"Base.esm\0", Some(0)), (b"Mid.esl\0", Some(0))],
        &[],
    );
    let top_ignored_override = record(
        FOURCC_LCTN,
        RECORD_FLAG_IGNORED,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TopIgnoredLoc\0"),
    );
    let top_delete = record(
        FOURCC_LCTN,
        RECORD_FLAG_DELETED,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &[],
    );
    let top_override_injected = record(
        FOURCC_LCTN,
        0,
        0x0000_0850,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TopOverrideInjected\0"),
    );
    top.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[
            top_ignored_override.as_slice(),
            top_delete.as_slice(),
            top_override_injected.as_slice(),
        ]
        .concat(),
    ));

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Mid.esl", 2, &mid, false),
            ("Top.esp", 3, &top, true),
        ],
        SessionGeneration::new(10),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let reg = bundle.build_registry_default(&schema);

    assert_eq!(reg.plugins().len(), 3);
    assert_eq!(reg.active_plugin_idx(), Some(PluginIdx(2)));
    assert_eq!(reg.stats().form_count, 4);
    assert_eq!(reg.stats().version_count, 8);
    for &handle in reg.forms_in_canonical_key_order() {
        let entry = reg.form(handle).unwrap();
        assert_eq!(
            reg.form_handle_by_stable_key(&entry.stable_key),
            Some(handle)
        );
        assert_eq!(
            reg.form_handle_by_session_key(entry.session_key).unwrap(),
            Some(handle)
        );
        let name = entry.stable_key.namespace().raw_name().to_ascii_uppercase();
        let alias = ck_masters::parse_plugin_key(
            name.as_bytes(),
            ck_masters::NamePolicyVersion::AsciiCaseInsensitiveV1,
        )
        .unwrap();
        let stable_alias = StableFormKey::new(alias, entry.stable_key.local());
        assert_eq!(reg.form_handle_by_stable_key(&stable_alias), Some(handle));
        let wrong_policy = ck_masters::parse_plugin_key(
            name.as_bytes(),
            ck_masters::NamePolicyVersion::ExactAsciiV1,
        )
        .unwrap();
        assert!(reg
            .form_by_stable_key(&StableFormKey::new(wrong_policy, entry.stable_key.local()))
            .is_none());
    }
    let absent = ck_masters::parse_plugin_key(
        b"Absent.esp",
        ck_masters::NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    assert!(reg
        .form_by_stable_key(&StableFormKey::new(
            absent,
            LocalFormNumber::from_regular_24(0x801).unwrap()
        ))
        .is_none());

    let key_801 = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    let form_801 = reg.form_by_stable_key(&key_801).expect("form 0x801");
    assert_eq!(form_801.versions.len(), 3);
    assert_eq!(form_801.namespace_idx, PluginIdx(0));
    assert_eq!(form_801.defining_plugin_idx, Some(PluginIdx(0)));
    assert_eq!(form_801.target_class, FormNamespaceClass::Regular);

    let v0 = reg.version(form_801.versions[0]).unwrap();
    let v1 = reg.version(form_801.versions[1]).unwrap();
    let v2 = reg.version(form_801.versions[2]).unwrap();
    assert_eq!(v0.contribution_kind, ContributionKind::InitialOwnDefinition);
    assert_eq!(
        v1.contribution_kind,
        ContributionKind::OverrideOfOwnDefinition
    );
    assert_eq!(
        v2.contribution_kind,
        ContributionKind::OverrideOfOwnDefinition
    );
    assert!(v0.raw_flags().has_quest_or_persistent_bit());
    assert!(v1.raw_flags().is_initially_disabled());
    assert!(v2.raw_flags().is_ignored());

    let summary_801 = reg.form_layer_summary(form_801.handle).unwrap();
    assert!(summary_801.has_own_definition);
    assert!(summary_801.has_override);
    assert!(summary_801.has_ignored_version);
    assert!(!summary_801.has_deleted_version);
    assert_eq!(summary_801.active_plugin_version, Some(v2.handle));

    assert_eq!(
        reg.resolve_winner(form_801.handle, &WinnerPolicy::default())
            .unwrap(),
        WinnerOutcome::UnconfirmedPolicy {
            reason: UnconfirmedWinnerReason::NoConfirmedTypeRule {
                record_type: FOURCC_LCTN
            },
            contribution_count: 3,
        }
    );

    let strict = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible());
    assert_eq!(
        reg.resolve_winner(form_801.handle, &strict).unwrap(),
        WinnerOutcome::ActiveWinner {
            version: v1.handle,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let fail_ignored = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        ignored_policy: IgnoredVersionPolicy::FailOnIgnored,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(form_801.handle, &fail_ignored).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::IgnoredVersionPresent,
            contribution_count: 3,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let include_ignored = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        ignored_policy: IgnoredVersionPolicy::IncludeIgnored,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(form_801.handle, &include_ignored)
            .unwrap(),
        WinnerOutcome::ActiveWinner {
            version: v2.handle,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let key_802 = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x802).unwrap(),
    );
    let form_802 = reg.form_by_stable_key(&key_802).unwrap();
    let tombstone = form_802.versions[1];
    assert_eq!(
        reg.resolve_winner(form_802.handle, &strict).unwrap(),
        WinnerOutcome::Deleted {
            tombstone,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
    let fail_deleted = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        deleted_policy: DeletedVersionPolicy::FailOnDeleted,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(form_802.handle, &fail_deleted).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::DeletedVersionPresent,
            contribution_count: 2,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let key_inj = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x850).unwrap(),
    );
    let form_inj = reg.form_by_stable_key(&key_inj).unwrap();
    assert_eq!(form_inj.namespace_idx, PluginIdx(0));
    assert_eq!(form_inj.defining_plugin_idx, Some(PluginIdx(1)));
    let inj_v0 = reg.version(form_inj.versions[0]).unwrap();
    let inj_v1 = reg.version(form_inj.versions[1]).unwrap();
    assert_eq!(
        inj_v0.contribution_kind,
        ContributionKind::InjectedDefinition
    );
    assert_eq!(
        inj_v1.contribution_kind,
        ContributionKind::OverrideOfInjected {
            injector: PluginIdx(1)
        }
    );
    let prov_inj = reg.version_provenance(inj_v1.handle).unwrap();
    assert_eq!(prov_inj.id_namespace, bundle.keys[0]);
    assert_eq!(prov_inj.defining_plugin.as_ref(), Some(&bundle.keys[1]));
    assert_eq!(prov_inj.layer_plugin, bundle.keys[2]);
    assert_eq!(prov_inj.kind, ProvenanceKind::ConfirmedInjection);

    assert_eq!(
        reg.resolve_winner(form_inj.handle, &strict).unwrap(),
        WinnerOutcome::ActiveWinner {
            version: inj_v1.handle,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
    let reject_inj = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        injection_policy: InjectionPolicy::RejectAllInjections,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(form_inj.handle, &reject_inj).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::InjectionDisallowed,
            contribution_count: 2,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let key_esl_own = StableFormKey::new(
        bundle.keys[1].clone(),
        LocalFormNumber::from_light_12(0x801).unwrap(),
    );
    let form_esl = reg.form_by_stable_key(&key_esl_own).unwrap();
    assert_ne!(form_esl.handle, form_801.handle);
    assert_eq!(form_esl.target_class, FormNamespaceClass::Light);
    assert_eq!(form_esl.session_key.slot_index(), 0);
    assert_eq!(form_801.session_key.slot_index(), 0);
    assert_ne!(form_esl.session_key, form_801.session_key);
    assert_eq!(
        reg.form_handle_by_session_key(form_esl.session_key)
            .unwrap(),
        Some(form_esl.handle)
    );

    let mut confirmed = ConfirmedRuleTable::empty();
    confirmed.insert(ConfirmedTypeRule {
        rule_id: "test-confirmed-lctn-v1",
        record_type: FOURCC_LCTN,
        evaluation: StandaloneWinnerPolicy::strict_last_eligible(),
    });
    let confirmed_policy = WinnerPolicy::RequireConfirmedTypeRule(confirmed);
    assert_eq!(
        reg.resolve_winner(form_801.handle, &confirmed_policy)
            .unwrap(),
        WinnerOutcome::ActiveWinner {
            version: v1.handle,
            authority: WinnerPolicyAuthority::ConfirmedTypeRule {
                rule_id: "test-confirmed-lctn-v1"
            },
        }
    );
}

#[test]
fn same_plugin_duplicates_all_ignored_and_type_collisions() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(4, 0x900), &[], &[]);
    let dup1 = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"DupFirst\0"),
    );
    let dup2 = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"DupSecond\0"),
    );
    let only_ignored = record(
        FOURCC_LCTN,
        RECORD_FLAG_IGNORED,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"OnlyIgnored\0"),
    );
    let base_type_a = record(
        FOURCC_LCTN,
        0,
        0x0000_0803,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TypeBase\0"),
    );
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[
            dup1.as_slice(),
            dup2.as_slice(),
            only_ignored.as_slice(),
            base_type_a.as_slice(),
        ]
        .concat(),
    ));

    let mut patch = tes4_record(0, default_hedr(1, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let patch_type_b = record(
        FOURCC_MISC,
        0,
        0x0000_0803,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TypeConflict\0"),
    );
    patch.extend_from_slice(&group(FOURCC_MISC.0, 0, &patch_type_b));

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(20),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&experimental_lctn_and_misc_schema());

    let dup_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    let dup_form = reg.form_by_stable_key(&dup_key).unwrap();
    assert_eq!(dup_form.versions.len(), 2);
    let dv0 = reg.version(dup_form.versions[0]).unwrap();
    let dv1 = reg.version(dup_form.versions[1]).unwrap();
    assert_eq!(
        dv0.contribution_kind,
        ContributionKind::InitialOwnDefinition
    );
    assert_eq!(
        dv1.contribution_kind,
        ContributionKind::DuplicateInSamePlugin {
            prior_in_plugin_count: 1,
            first_in_plugin: dv0.handle,
            base_relation: NamespaceRelation::SelfPlugin,
        }
    );

    let strict = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible());
    assert_eq!(
        reg.resolve_winner(dup_form.handle, &strict).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::DuplicateInSamePlugin,
            contribution_count: 2,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
    let prefer_first = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        duplicate_in_plugin: DuplicateInPluginPolicy::PreferFirstInPlugin,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    let prefer_last = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        duplicate_in_plugin: DuplicateInPluginPolicy::PreferLastInPlugin,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(dup_form.handle, &prefer_first)
            .unwrap()
            .active_version(),
        Some(dv0.handle)
    );
    assert_eq!(
        reg.resolve_winner(dup_form.handle, &prefer_last)
            .unwrap()
            .active_version(),
        Some(dv1.handle)
    );

    let ign_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x802).unwrap(),
    );
    let ign_form = reg.form_by_stable_key(&ign_key).unwrap();
    assert_eq!(
        reg.resolve_winner(ign_form.handle, &strict).unwrap(),
        WinnerOutcome::AllVersionsIgnored {
            contribution_count: 1,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let conflict_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x803).unwrap(),
    );
    let conflict_form = reg.form_by_stable_key(&conflict_key).unwrap();
    assert_eq!(
        conflict_form.type_state,
        FormTypeState::Conflicting {
            first_type: FOURCC_LCTN,
            distinct_types: vec![FOURCC_LCTN, FOURCC_MISC],
        }
    );
    assert!(reg
        .forms_by_type(FOURCC_LCTN)
        .contains(&conflict_form.handle));
    assert!(reg
        .forms_by_type(FOURCC_MISC)
        .contains(&conflict_form.handle));
    assert_eq!(
        reg.resolve_winner(conflict_form.handle, &strict).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::ConflictingRecordTypes,
            contribution_count: 2,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );
    assert_eq!(
        reg.resolve_winner(conflict_form.handle, &WinnerPolicy::default())
            .unwrap(),
        WinnerOutcome::UnconfirmedPolicy {
            reason: UnconfirmedWinnerReason::ConflictingRecordTypes,
            contribution_count: 2,
        }
    );
}

#[test]
fn unverified_foreign_contribution_never_guesses_injection_without_master_ingest() {
    let base = tes4_record(FILE_FLAG_ESM, default_hedr(0, 0x900), &[], &[]);
    let mut patch = tes4_record(0, default_hedr(1, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let foreign = record(
        FOURCC_LCTN,
        0,
        0x0000_0810,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"ForeignWithoutMaster\0"),
    );
    patch.extend_from_slice(&group(FOURCC_LCTN.0, 0, &foreign));

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(30),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let patch_binding = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[1], &bundle.sources[1])
        .unwrap();
    let patch_ctx = patch_binding.context();

    let mut builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    builder.begin_plugin(patch_ctx).unwrap();
    run_prep_fields(PrepConfig::default(), &schema, &[patch_binding], |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                builder.push_begin_group(patch_ctx, frame).unwrap();
            }
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                builder
                    .push_record_view(patch_ctx, &facts, position.event)
                    .unwrap();
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => {
                builder.push_end_group(patch_ctx, eg).unwrap();
            }
        }
        Ok(true)
    })
    .unwrap();
    builder.finish_plugin(patch_ctx).unwrap();
    let reg = builder.build().unwrap();

    let key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x810).unwrap(),
    );
    let form = reg.form_by_stable_key(&key).unwrap();
    let ver = reg.version(form.versions[0]).unwrap();
    assert_eq!(
        ver.contribution_kind,
        ContributionKind::UnverifiedForeignContribution
    );
    assert_eq!(ver.defining_plugin_idx, None);
    assert_eq!(
        ver.provenance_kind,
        ProvenanceKind::TargetPresenceUnverified
    );

    let strict = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible());
    assert_eq!(
        reg.resolve_winner(form.handle, &strict).unwrap(),
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::UnverifiedForeignContribution,
            contribution_count: 1,
            authority: WinnerPolicyAuthority::StandaloneExplicitNonCk,
        }
    );

    let allow_unverified = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy {
        order_rule: LayerOrderRule::LastEligibleInLoadOrder,
        injection_policy: InjectionPolicy::AllowConfirmedAndUnverified,
        type_conflict_policy: TypeConflictPolicy::RejectAsConflict,
        ..StandaloneWinnerPolicy::strict_last_eligible()
    });
    assert_eq!(
        reg.resolve_winner(form.handle, &allow_unverified)
            .unwrap()
            .active_version(),
        Some(ver.handle)
    );
}
