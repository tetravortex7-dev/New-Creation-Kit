mod common;

use ck_format::{FourCc, FILE_FLAG_ESL};
use ck_keys::{
    evaluate_namespace_capacity, DeletedIdReusePolicy, FormNamespaceClass, KeyError, KeyProfile,
    LightLowerBoundPolicy, LocalFormNumber, NamespaceAllocationInput, NamespaceRelation,
    ProvenanceKind, RawFormContext, RawResolution, StableFormKey, UnconfirmedRuleKind,
    UnresolvedStatus, ZeroLocalPolicy,
};
use ck_masters::MasterPolicy;

use common::{
    build_session, build_standalone_plan, candidate, esl, esm, esp, hedr_v095, hybrid_esm_esl,
    make_key,
};

#[test]
fn ordinary_master_self_and_out_of_range_resolution() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Fallout4.esm", &[], 10),
            esm("DLCRobot.esm", &["Fallout4.esm"], 20),
            esp("MyMod.esp", &["Fallout4.esm", "DLCRobot.esm"], 30),
        ],
        &["MyMod.esp"],
        &policy,
    );
    let session = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let mod_key = make_key("MyMod.esp");
    let resolver = session.plugin_resolver(&mod_key).expect("resolver");

    let def_ctx = RawFormContext::record_definition(Some(FourCc(*b"WEAP")), Some(1));
    let ref_ctx = RawFormContext::field_reference(
        Some(FourCc(*b"WEAP")),
        Some(FourCc(*b"KYWD")),
        Some(1),
        Some(64),
    );

    let res_m0 = resolver.resolve_u32(0x0001_2345, def_ctx).expect("m0");
    let resolved_m0 = res_m0.as_resolved().expect("resolved m0");
    assert_eq!(
        resolved_m0.stable_key.namespace(),
        &make_key("Fallout4.esm")
    );
    assert_eq!(resolved_m0.stable_key.local().raw(), 0x0001_2345);
    assert_eq!(resolved_m0.target_class, FormNamespaceClass::Regular);
    assert_eq!(
        resolved_m0.relation,
        NamespaceRelation::Master { mast_index: 0 }
    );
    assert_eq!(
        resolved_m0.provenance.kind,
        ProvenanceKind::TargetPresenceUnverified
    );
    assert_eq!(resolved_m0.provenance.defining_plugin, None);
    assert_eq!(resolved_m0.provenance.layer_plugin, mod_key);

    let res_m1 = resolver.resolve_u32(0x0100_0800, ref_ctx).expect("m1");
    let resolved_m1 = res_m1.as_resolved().expect("resolved m1");
    assert_eq!(
        resolved_m1.stable_key.namespace(),
        &make_key("DLCRobot.esm")
    );
    assert_eq!(resolved_m1.stable_key.local().raw(), 0x0000_0800);
    assert_eq!(
        resolved_m1.relation,
        NamespaceRelation::Master { mast_index: 1 }
    );

    let res_self = resolver.resolve_u32(0x0200_0801, def_ctx).expect("self");
    let resolved_self = res_self.as_resolved().expect("resolved self");
    assert_eq!(resolved_self.stable_key.namespace(), &mod_key);
    assert_eq!(resolved_self.stable_key.local().raw(), 0x0000_0801);
    assert_eq!(resolved_self.relation, NamespaceRelation::SelfPlugin);
    assert_eq!(resolved_self.provenance.kind, ProvenanceKind::OwnDefinition);
    assert_eq!(
        resolved_self.provenance.defining_plugin,
        Some(mod_key.clone())
    );

    let res_oor = resolver.resolve_u32(0x0300_0801, def_ctx).expect("i > M");
    assert_eq!(
        res_oor.unresolved_status(),
        Some(&UnresolvedStatus::MasterIndexOutOfRange {
            raw_index: 3,
            master_count: 2,
        })
    );
    assert_eq!(res_oor.raw().raw(), 0x0300_0801);
    assert!(res_oor.stable_key().is_none());

    let res_high = resolver
        .resolve_u32(0xFD00_0001, ref_ctx)
        .expect("high > M");
    assert_eq!(
        res_high.unresolved_status(),
        Some(&UnresolvedStatus::MasterIndexOutOfRange {
            raw_index: 0xFD,
            master_count: 2,
        })
    );
}

#[test]
fn preserves_null_special_ambiguous_dynamic_fe_and_flagged_injection() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            esp("Test.esp", &["Fallout4.esm"], 2),
        ],
        &["Test.esp"],
        &policy,
    );
    let session = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let resolver = session
        .plugin_resolver(&make_key("Test.esp"))
        .expect("resolver");

    let null_res = resolver
        .resolve_u32(
            0x0000_0000,
            RawFormContext::field_reference(
                Some(FourCc(*b"REFR")),
                Some(FourCc(*b"NAME")),
                Some(5),
                Some(100),
            ),
        )
        .expect("null");
    assert!(null_res.is_null());
    assert_eq!(null_res.raw().raw(), 0);
    assert!(null_res.stable_key().is_none());

    let special_res = resolver
        .resolve_u32(
            0x0000_0014,
            RawFormContext::special(
                Some(FourCc(*b"QUST")),
                Some(FourCc(*b"ALFR")),
                Some(6),
                Some(120),
            ),
        )
        .expect("special");
    assert_eq!(
        special_res.unresolved_status(),
        Some(&UnresolvedStatus::SpecialContext)
    );
    assert_eq!(special_res.raw().raw(), 0x0000_0014);

    let ambig_res = resolver
        .resolve_u32(
            0x0100_0800,
            RawFormContext::ambiguous(Some(FourCc(*b"MISC")), None, Some(7), Some(140)),
        )
        .expect("ambiguous");
    assert_eq!(
        ambig_res.unresolved_status(),
        Some(&UnresolvedStatus::AmbiguousContext)
    );
    assert_eq!(ambig_res.raw().raw(), 0x0100_0800);

    let inj_res = resolver
        .resolve_u32(
            0x0000_0999,
            RawFormContext::flagged_atypical_injection(Some(FourCc(*b"NPC_")), Some(8)),
        )
        .expect("flagged injection");
    assert_eq!(
        inj_res.unresolved_status(),
        Some(&UnresolvedStatus::UnconfirmedInjection {
            raw_index: 0,
            master_count: 1,
        })
    );
    assert_eq!(inj_res.raw().raw(), 0x0000_0999);

    let dyn_res = resolver
        .resolve_u32(
            0xFF00_0123,
            RawFormContext::field_reference(None, None, Some(9), None),
        )
        .expect("dynamic");
    assert_eq!(
        dyn_res.unresolved_status(),
        Some(&UnresolvedStatus::DynamicOrTemporaryRange { high_byte: 0xFF })
    );
    assert_eq!(dyn_res.raw().raw(), 0xFF00_0123);

    let fe_res = resolver
        .resolve_u32(
            0xFE00_1800,
            RawFormContext::field_reference(None, None, Some(10), None),
        )
        .expect("fe raw");
    assert_eq!(
        fe_res.unresolved_status(),
        Some(&UnresolvedStatus::ReservedLightRuntimePrefix {
            high_byte: 0xFE,
            master_count: 1,
        })
    );
    assert_eq!(fe_res.raw().raw(), 0xFE00_1800);
}

#[test]
fn light_overrides_regular_and_rejects_own_12bit_overflow_before_masking() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            esl("LightPatch.esl", &["Fallout4.esm"], 2),
        ],
        &["LightPatch.esl"],
        &policy,
    );
    let session = build_session(&plan, 1, KeyProfile::fallout4_confirmed_external(0x001));
    let resolver = session
        .plugin_resolver(&make_key("LightPatch.esl"))
        .expect("resolver");
    let def_ctx = RawFormContext::record_definition(Some(FourCc(*b"ARMO")), Some(1));

    let override_regular = resolver
        .resolve_u32(0x0012_3456, def_ctx)
        .expect("override");
    let resolved_override = override_regular.as_resolved().expect("resolved override");
    assert_eq!(
        resolved_override.stable_key.namespace(),
        &make_key("Fallout4.esm")
    );
    assert_eq!(resolved_override.stable_key.local().raw(), 0x0012_3456);
    assert_eq!(resolved_override.target_class, FormNamespaceClass::Regular);

    let own_valid = resolver
        .resolve_u32(0x0100_0801, def_ctx)
        .expect("own 0x801");
    let resolved_own = own_valid.as_resolved().expect("resolved own");
    assert_eq!(
        resolved_own.stable_key.namespace(),
        &make_key("LightPatch.esl")
    );
    assert_eq!(resolved_own.stable_key.local().raw(), 0x0000_0801);
    assert_eq!(resolved_own.target_class, FormNamespaceClass::Light);

    let overflow_err = resolver
        .resolve_u32(0x0100_1801, def_ctx)
        .expect_err("must reject 0x01001801 before masking");
    assert_eq!(
        overflow_err,
        KeyError::LocalIdExceedsNamespaceWidth {
            target_plugin: Some(make_key("LightPatch.esl")),
            target_class: FormNamespaceClass::Light,
            local_value: 0x0000_1801,
            max_allowed: 0x0000_0FFF,
            upper_nonzero_bits: 0x0000_1000,
        }
    );
}

#[test]
fn regular_esp_overrides_light_master_with_target_width_check() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            hybrid_esm_esl("LightMaster.esl", &[], 1),
            esp("RegularPatch.esp", &["LightMaster.esl"], 2),
        ],
        &["RegularPatch.esp"],
        &policy,
    );
    let session = build_session(&plan, 1, KeyProfile::fallout4_confirmed_external(0x001));
    let resolver = session
        .plugin_resolver(&make_key("RegularPatch.esp"))
        .expect("resolver");
    let def_ctx = RawFormContext::record_definition(Some(FourCc(*b"WEAP")), Some(2));

    let valid_master_override = resolver.resolve_u32(0x0000_0801, def_ctx).expect("valid");
    let r = valid_master_override.as_resolved().expect("resolved");
    assert_eq!(r.stable_key.namespace(), &make_key("LightMaster.esl"));
    assert_eq!(r.stable_key.local().raw(), 0x0000_0801);
    assert_eq!(r.target_class, FormNamespaceClass::Light);

    let overflow_master = resolver
        .resolve_u32(0x0000_1000, def_ctx)
        .expect_err("light master cannot hold 0x1000");
    assert_eq!(
        overflow_master,
        KeyError::LocalIdExceedsNamespaceWidth {
            target_plugin: Some(make_key("LightMaster.esl")),
            target_class: FormNamespaceClass::Light,
            local_value: 0x0000_1000,
            max_allowed: 0x0000_0FFF,
            upper_nonzero_bits: 0x0000_1000,
        }
    );

    let overflow_master_24 = resolver
        .resolve_u32(0x0012_3456, def_ctx)
        .expect_err("light master cannot hold 0x123456");
    assert!(matches!(
        overflow_master_24,
        KeyError::LocalIdExceedsNamespaceWidth {
            target_class: FormNamespaceClass::Light,
            upper_nonzero_bits: 0x0012_3000,
            ..
        }
    ));

    let own_regular_24 = resolver
        .resolve_u32(0x0112_3456, def_ctx)
        .expect("own 24-bit");
    let ro = own_regular_24.as_resolved().expect("resolved own regular");
    assert_eq!(ro.stable_key.namespace(), &make_key("RegularPatch.esp"));
    assert_eq!(ro.stable_key.local().raw(), 0x0012_3456);
    assert_eq!(ro.target_class, FormNamespaceClass::Regular);
}

#[test]
fn boundary_ids_across_regular_light_and_profiles() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Base.esm", &[], 1),
            candidate(
                "Light095.esl",
                FILE_FLAG_ESL,
                hedr_v095(5000),
                &["Base.esm"],
                Some(2),
            ),
        ],
        &["Light095.esl"],
        &policy,
    );
    let def_ctx = RawFormContext::record_definition(Some(FourCc(*b"MISC")), Some(1));
    let light_key = make_key("Light095.esl");
    let base_key = make_key("Base.esm");

    let conservative = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let lres = conservative
        .plugin_resolver(&light_key)
        .expect("light resolver");

    assert!(lres.resolve_u32(0x0000_0000, def_ctx).expect("0").is_null());

    let zero_local = lres.resolve_u32(0x0100_0000, def_ctx).expect("local 0");
    assert_eq!(
        zero_local.unresolved_status(),
        Some(&UnresolvedStatus::ZeroLocalInNonNullFormId {
            target_plugin: light_key.clone(),
            raw_index: 1,
        })
    );

    for boundary in [0x001u32, 0x7FFu32] {
        let res = lres
            .resolve_u32(0x0100_0000 | boundary, def_ctx)
            .expect("unconfirmed lower bound");
        assert_eq!(
            res.unresolved_status(),
            Some(&UnresolvedStatus::UnconfirmedRule {
                reason: UnconfirmedRuleKind::LightLowerBound {
                    target_plugin: light_key.clone(),
                    target_hedr_version_bits: 0.95_f32.to_bits(),
                    local_value: boundary,
                    threshold: 0x0800,
                }
            })
        );
    }

    for boundary in [0x800u32, 0xFFFu32] {
        let res = lres
            .resolve_u32(0x0100_0000 | boundary, def_ctx)
            .expect("valid light boundary");
        assert_eq!(res.stable_key().expect("resolved").local().raw(), boundary);
    }

    assert!(matches!(
        lres.resolve_u32(0x0100_1000, def_ctx),
        Err(KeyError::LocalIdExceedsNamespaceWidth {
            target_class: FormNamespaceClass::Light,
            local_value: 0x1000,
            max_allowed: 0x0FFF,
            upper_nonzero_bits: 0x1000,
            ..
        })
    ));

    let bres = conservative
        .plugin_resolver(&base_key)
        .expect("base resolver");
    for boundary in [
        0x0000_0001u32,
        0x0000_07FF,
        0x0000_0800,
        0x0000_0FFF,
        0x0000_1000,
        0x00FF_FFFF,
    ] {
        let res = bres
            .resolve_u32(boundary, def_ctx)
            .expect("valid regular boundary");
        assert_eq!(res.stable_key().expect("resolved").local().raw(), boundary);
    }

    let confirmed_001 = build_session(&plan, 2, KeyProfile::fallout4_confirmed_external(0x001));
    let lres_001 = confirmed_001.plugin_resolver(&light_key).expect("resolver");
    for boundary in [0x001u32, 0x7FF, 0x800, 0xFFF] {
        let res = lres_001
            .resolve_u32(0x0100_0000 | boundary, def_ctx)
            .expect("confirmed 0x001");
        assert_eq!(res.stable_key().expect("resolved").local().raw(), boundary);
    }
    assert!(matches!(
        lres_001.resolve_u32(0x0100_1000, def_ctx),
        Err(KeyError::LocalIdExceedsNamespaceWidth { .. })
    ));

    let confirmed_800 = build_session(
        &plan,
        3,
        KeyProfile::fallout4_confirmed_external(0x800)
            .with_zero_local_policy(ZeroLocalPolicy::Reject),
    );
    let lres_800 = confirmed_800.plugin_resolver(&light_key).expect("resolver");
    assert!(matches!(
        lres_800.resolve_u32(0x0100_0000, def_ctx),
        Err(KeyError::LocalIdZeroNotAllowed { .. })
    ));
    for below in [0x001u32, 0x7FF] {
        assert!(matches!(
            lres_800.resolve_u32(0x0100_0000 | below, def_ctx),
            Err(KeyError::LocalIdBelowNamespaceMin {
                local_value,
                min_allowed: 0x800,
                ..
            }) if local_value == below
        ));
    }

    let allow_zero = build_session(
        &plan,
        4,
        KeyProfile::fallout4_candidate_conservative()
            .with_zero_local_policy(ZeroLocalPolicy::Allow)
            .with_regular_min_local(0)
            .with_light_lower_bound(LightLowerBoundPolicy::ConfirmedMin { min_local: 0 }),
    );
    let lres_zero = allow_zero.plugin_resolver(&light_key).expect("resolver");
    let z = lres_zero
        .resolve_u32(0x0100_0000, def_ctx)
        .expect("allowed local 0");
    assert_eq!(z.stable_key().expect("resolved").local().raw(), 0);
    assert!(lres_zero
        .resolve_u32(0x0000_0000, def_ctx)
        .expect("null")
        .is_null());

    assert!(matches!(
        LocalFormNumber::from_regular_24(0x0100_0000),
        Err(KeyError::LocalIdExceedsNamespaceWidth {
            target_class: FormNamespaceClass::Regular,
            max_allowed: 0x00FF_FFFF,
            upper_nonzero_bits: 0x0100_0000,
            ..
        })
    ));
    assert!(matches!(
        LocalFormNumber::from_regular_24(0),
        Err(KeyError::LocalIdZeroNotAllowed {
            target_class: FormNamespaceClass::Regular,
            ..
        })
    ));
    assert!(matches!(
        LocalFormNumber::from_light_12(0x1000),
        Err(KeyError::LocalIdExceedsNamespaceWidth {
            target_class: FormNamespaceClass::Light,
            max_allowed: 0x0FFF,
            upper_nonzero_bits: 0x1000,
            ..
        })
    ));
    assert!(matches!(
        LocalFormNumber::from_light_12(0),
        Err(KeyError::LocalIdZeroNotAllowed {
            target_class: FormNamespaceClass::Light,
            ..
        })
    ));
}

#[test]
fn raw_encode_roundtrip_and_missing_master_rejection() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Base.esm", &[], 1),
            esm("Dlc.esm", &["Base.esm"], 2),
            esp("Leaf.esp", &["Base.esm"], 3),
        ],
        &["Dlc.esm", "Leaf.esp"],
        &policy,
    );
    let session = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let leaf = make_key("Leaf.esp");
    let base = make_key("Base.esm");
    let dlc = make_key("Dlc.esm");
    let ctx = RawFormContext::field_reference(
        Some(FourCc(*b"WEAP")),
        Some(FourCc(*b"NAM1")),
        Some(1),
        Some(32),
    );

    let base_form = StableFormKey::new(
        base.clone(),
        LocalFormNumber::from_regular_24(0x0001_ABCD).expect("local"),
    );
    let encoded_base = session
        .encode_raw(&leaf, &base_form, ctx)
        .expect("encode base");
    assert_eq!(encoded_base.raw(), 0x0001_ABCD);
    let round_base = session.resolve_raw(&encoded_base).expect("resolve base");
    assert_eq!(round_base.stable_key(), Some(&base_form));

    let leaf_form = StableFormKey::new(
        leaf.clone(),
        LocalFormNumber::from_regular_24(0x0000_0810).expect("local"),
    );
    let encoded_leaf = session
        .encode_raw(&leaf, &leaf_form, ctx)
        .expect("encode self");
    assert_eq!(encoded_leaf.raw(), 0x0100_0810);
    let round_leaf = session.resolve_raw(&encoded_leaf).expect("resolve self");
    assert_eq!(round_leaf.stable_key(), Some(&leaf_form));

    let dlc_form = StableFormKey::new(
        dlc.clone(),
        LocalFormNumber::from_regular_24(0x0000_0820).expect("local"),
    );
    assert_eq!(
        session.encode_raw(&leaf, &dlc_form, ctx),
        Err(KeyError::TargetPluginNotInMasterTable {
            source_plugin: leaf.clone(),
            target_plugin: dlc,
        })
    );

    assert!(matches!(
        session.encode_raw(
            &leaf,
            &base_form,
            RawFormContext::special(None, None, None, None),
        ),
        Err(KeyError::InvalidEncodeContext { .. })
    ));

    let allow_zero_profile = KeyProfile::fallout4_candidate_conservative()
        .with_zero_local_policy(ZeroLocalPolicy::Allow)
        .with_regular_min_local(0);
    let zero_session = build_session(&plan, 9, allow_zero_profile);
    let zero_local =
        LocalFormNumber::new(0, FormNamespaceClass::Regular, &allow_zero_profile).expect("zero");
    let base_zero = StableFormKey::new(base, zero_local);
    assert_eq!(
        zero_session.encode_raw(&leaf, &base_zero, ctx),
        Err(KeyError::NullEncodedFormId)
    );
}

#[test]
fn custom_regular_width_rejects_overflow_before_masking() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(vec![esm("Base.esm", &[], 1)], &["Base.esm"], &policy);
    let profile = KeyProfile::fallout4_candidate_conservative()
        .with_regular_local_bits(16)
        .with_light_local_bits(12);
    let session = build_session(&plan, 1, profile);
    let resolver = session.plugin_resolver(&make_key("Base.esm")).expect("r");
    let ctx = RawFormContext::record_definition(Some(FourCc(*b"MISC")), Some(1));

    let ok = resolver.resolve_u32(0x0000_FFFF, ctx).expect("max 16-bit");
    assert_eq!(ok.stable_key().expect("k").local().raw(), 0xFFFF);

    let err = resolver
        .resolve_u32(0x0001_0000, ctx)
        .expect_err("overflow 16-bit");
    assert_eq!(
        err,
        KeyError::LocalIdExceedsNamespaceWidth {
            target_plugin: Some(make_key("Base.esm")),
            target_class: FormNamespaceClass::Regular,
            local_value: 0x0001_0000,
            max_allowed: 0x0000_FFFF,
            upper_nonzero_bits: 0x0001_0000,
        }
    );
}

#[test]
fn namespace_capacity_ignores_foreign_overrides_and_hedr_num_records() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            candidate(
                "OverrideHeavy.esl",
                FILE_FLAG_ESL,
                hedr_v095(9000),
                &["Fallout4.esm"],
                Some(2),
            ),
        ],
        &["OverrideHeavy.esl"],
        &policy,
    );
    let light = make_key("OverrideHeavy.esl");
    let fo4 = make_key("Fallout4.esm");

    let mut observed = Vec::new();
    for i in 1u32..=5000 {
        observed.push(StableFormKey::new(
            fo4.clone(),
            LocalFormNumber::from_regular_24(i).expect("local"),
        ));
    }
    observed.push(StableFormKey::new(
        light.clone(),
        LocalFormNumber::from_light_12(0x800).expect("local"),
    ));
    observed.push(StableFormKey::new(
        light.clone(),
        LocalFormNumber::from_light_12(0x801).expect("local"),
    ));
    observed.push(StableFormKey::new(
        light.clone(),
        LocalFormNumber::from_light_12(0x801).expect("dup"),
    ));

    let deleted = [LocalFormNumber::from_light_12(0x802).expect("del")];
    let reserved = [LocalFormNumber::from_light_12(0x803).expect("res")];

    let conservative = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let unconfirmed_report = evaluate_namespace_capacity(
        &conservative,
        &light,
        &NamespaceAllocationInput {
            observed_keys: &observed,
            deleted_own_locals: &deleted,
            reserved_own_locals: &reserved,
            deleted_reuse: Some(DeletedIdReusePolicy::DoNotReuse),
        },
    )
    .expect("report");
    assert_eq!(unconfirmed_report.allocatable_range, None);
    assert_eq!(unconfirmed_report.free_slots, None);
    assert_eq!(unconfirmed_report.ignored_foreign_overrides, 5000);
    assert_eq!(unconfirmed_report.own_active_count, 2);
    assert_eq!(unconfirmed_report.duplicate_own_locals, vec![0x801]);

    let confirmed_800 = build_session(&plan, 2, KeyProfile::fallout4_confirmed_external(0x800));
    let no_reuse = evaluate_namespace_capacity(
        &confirmed_800,
        &light,
        &NamespaceAllocationInput {
            observed_keys: &observed,
            deleted_own_locals: &deleted,
            reserved_own_locals: &reserved,
            deleted_reuse: Some(DeletedIdReusePolicy::DoNotReuse),
        },
    )
    .expect("report no reuse");
    assert_eq!(no_reuse.allocatable_range, Some((0x800, 0xFFF)));
    assert_eq!(no_reuse.total_allocatable_slots, Some(2048));
    assert_eq!(no_reuse.occupied_allocatable_count, Some(4));
    assert_eq!(no_reuse.free_slots, Some(2044));
    assert_eq!(no_reuse.can_allocate_more, Some(true));
    assert_eq!(no_reuse.ignored_foreign_overrides, 5000);

    let with_reuse = evaluate_namespace_capacity(
        &confirmed_800,
        &light,
        &NamespaceAllocationInput {
            observed_keys: &observed,
            deleted_own_locals: &deleted,
            reserved_own_locals: &reserved,
            deleted_reuse: Some(DeletedIdReusePolicy::AllowReuse),
        },
    )
    .expect("report allow reuse");
    assert_eq!(with_reuse.occupied_allocatable_count, Some(3));
    assert_eq!(with_reuse.free_slots, Some(2045));

    let empty_light =
        evaluate_namespace_capacity(&confirmed_800, &light, &NamespaceAllocationInput::default())
            .expect("empty report");
    assert_eq!(empty_light.free_slots, Some(2048));
    assert_eq!(empty_light.can_allocate_more, Some(true));
}

#[test]
fn no_inferred_injection_when_target_record_absent_and_explicit_provenance_api() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![
            esm("Base.esm", &[], 1),
            esp("InjectorOrOverride.esp", &["Base.esm"], 2),
        ],
        &["InjectorOrOverride.esp"],
        &policy,
    );
    let session = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let resolver = session
        .plugin_resolver(&make_key("InjectorOrOverride.esp"))
        .expect("resolver");

    let res = resolver
        .resolve_u32(
            0x0099_9999,
            RawFormContext::record_definition(Some(FourCc(*b"ACTI")), Some(1)),
        )
        .expect("resolved");
    let resolved = match res {
        RawResolution::Resolved(r) => r,
        other => panic!("expected Resolved, got {:?}", other),
    };
    assert_eq!(resolved.provenance.id_namespace, make_key("Base.esm"));
    assert_eq!(resolved.provenance.defining_plugin, None);
    assert_eq!(
        resolved.provenance.layer_plugin,
        make_key("InjectorOrOverride.esp")
    );
    assert_eq!(
        resolved.provenance.kind,
        ProvenanceKind::TargetPresenceUnverified
    );

    let confirmed_inj = ck_keys::FormProvenance::confirmed_injection(
        make_key("Base.esm"),
        make_key("InjectorOrOverride.esp"),
        make_key("PatchLayer.esp"),
    );
    assert_eq!(confirmed_inj.kind, ProvenanceKind::ConfirmedInjection);
    assert_eq!(confirmed_inj.id_namespace, make_key("Base.esm"));
    assert_eq!(
        confirmed_inj.defining_plugin,
        Some(make_key("InjectorOrOverride.esp"))
    );
    assert_eq!(confirmed_inj.layer_plugin, make_key("PatchLayer.esp"));
}
