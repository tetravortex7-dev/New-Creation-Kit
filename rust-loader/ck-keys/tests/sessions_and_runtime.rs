mod common;

use std::collections::HashSet;

use ck_format::FourCc;
use ck_keys::{
    FormNamespaceClass, KeyError, KeyProfile, KeySession, LocalFormNumber, RawFormContext,
    RuntimeEncodingPolicy, RuntimeOrderAuthority, SessionFormKey, SessionGeneration, StableFormKey,
    ZeroLocalPolicy,
};
use ck_masters::{MasterPolicy, SourceRevision};

use common::{build_session, build_standalone_plan, build_supplied_plan, esl, esm, esp, make_key};

#[test]
fn standalone_vs_policy_confirmed_external_runtime_order() {
    let policy = MasterPolicy::fallout4_default();
    let standalone_plan = build_standalone_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            esp("ModA.esp", &["Fallout4.esm"], 2),
            esl("LightA.esl", &["Fallout4.esm"], 3),
        ],
        &["ModA.esp", "LightA.esl"],
        &policy,
    );
    let full_profile = KeyProfile::fallout4_confirmed_external(0x001);
    let standalone_session = build_session(&standalone_plan, 1, full_profile);
    assert_eq!(
        standalone_session.runtime_authority(),
        RuntimeOrderAuthority::StandaloneNotRuntimeAuthoritative
    );

    let stable_reg = StableFormKey::new(
        make_key("ModA.esp"),
        LocalFormNumber::from_regular_24(0x0000_0801).expect("local"),
    );
    let session_reg = standalone_session
        .stable_to_session(&stable_reg)
        .expect("stable -> session works in standalone");
    assert_eq!(
        standalone_session
            .session_to_stable(session_reg)
            .expect("reverse"),
        stable_reg
    );
    assert_eq!(
        standalone_session.session_to_runtime(session_reg),
        Err(KeyError::StandaloneOrderNotRuntimeConfirmed)
    );
    assert_eq!(
        standalone_session.decode_runtime_u32(0x0100_0801),
        Err(KeyError::StandaloneOrderNotRuntimeConfirmed)
    );

    let supplied_plan = build_supplied_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            esp("ModA.esp", &["Fallout4.esm"], 2),
            esl("LightA.esl", &["Fallout4.esm"], 3),
        ],
        &["ModA.esp", "LightA.esl"],
        &["Fallout4.esm", "ModA.esp", "LightA.esl"],
        &policy,
    );

    let unconfirmed_session = build_session(
        &supplied_plan,
        2,
        KeyProfile::fallout4_candidate_conservative(),
    );
    assert_eq!(
        unconfirmed_session.runtime_authority(),
        RuntimeOrderAuthority::ExternalOrderUnconfirmedEncoding
    );
    let reg_skey = unconfirmed_session
        .stable_to_session(&stable_reg)
        .expect("skey");
    assert_eq!(
        unconfirmed_session.session_to_runtime(reg_skey),
        Err(KeyError::UnconfirmedRuntimeEncoding {
            policy: RuntimeEncodingPolicy::Unconfirmed,
            class: FormNamespaceClass::Regular,
        })
    );

    let reg_only_session = build_session(
        &supplied_plan,
        3,
        KeyProfile::fallout4_confirmed_external(0x001)
            .with_runtime_encoding(RuntimeEncodingPolicy::ConfirmedRegularOnly),
    );
    assert_eq!(
        reg_only_session.runtime_authority(),
        RuntimeOrderAuthority::PolicyConfirmedExternalOrderRegularOnly
    );
    let rt_reg = reg_only_session
        .stable_to_runtime(&stable_reg)
        .expect("regular confirmed");
    assert_eq!(rt_reg.raw(), 0x0100_0801);
    assert_eq!(
        reg_only_session.runtime_to_stable(rt_reg).expect("back"),
        stable_reg
    );

    let stable_light = StableFormKey::new(
        make_key("LightA.esl"),
        LocalFormNumber::from_light_12(0x0801).expect("local"),
    );
    assert_eq!(
        reg_only_session.stable_to_runtime(&stable_light),
        Err(KeyError::UnconfirmedRuntimeEncoding {
            policy: RuntimeEncodingPolicy::ConfirmedRegularOnly,
            class: FormNamespaceClass::Light,
        })
    );
    assert_eq!(
        reg_only_session.decode_runtime_u32(0xFE00_0801),
        Err(KeyError::UnconfirmedRuntimeEncoding {
            policy: RuntimeEncodingPolicy::ConfirmedRegularOnly,
            class: FormNamespaceClass::Light,
        })
    );

    let confirmed_full = build_session(&supplied_plan, 4, full_profile);
    assert_eq!(
        confirmed_full.runtime_authority(),
        RuntimeOrderAuthority::PolicyConfirmedExternalOrderFull
    );
    let rt_light = confirmed_full
        .stable_to_runtime(&stable_light)
        .expect("light confirmed");
    assert_eq!(rt_light.raw(), 0xFE00_0801);
    assert_eq!(
        confirmed_full.runtime_to_stable(rt_light).expect("back"),
        stable_light
    );
    assert_eq!(
        confirmed_full.decode_runtime_u32(0x0000_0000),
        Err(KeyError::NullRuntimeFormId)
    );
    assert_eq!(
        confirmed_full.decode_runtime_u32(0xFF00_0001),
        Err(KeyError::DynamicRuntimeFormIdNotPersistent { raw: 0xFF00_0001 })
    );

    let allow_zero_profile = full_profile
        .with_zero_local_policy(ZeroLocalPolicy::Allow)
        .with_regular_min_local(0);
    let allow_zero_session = build_session(&supplied_plan, 5, allow_zero_profile);
    let zero_reg_key = StableFormKey::new(
        make_key("Fallout4.esm"),
        LocalFormNumber::new(0, FormNamespaceClass::Regular, &allow_zero_profile).expect("zero"),
    );
    assert_eq!(
        allow_zero_session.stable_to_runtime(&zero_reg_key),
        Err(KeyError::NullRuntimeFormId)
    );
}

#[test]
fn independent_plugin_reorder_preserves_stable_keys_while_changing_session_and_runtime() {
    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_confirmed_external(0x001);

    let plan_ab = build_supplied_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            esp("Alpha.esp", &["Fallout4.esm"], 2),
            esp("Beta.esp", &["Fallout4.esm"], 3),
            esl("LightOne.esl", &["Fallout4.esm"], 4),
            esl("LightTwo.esl", &["Fallout4.esm"], 5),
        ],
        &["Alpha.esp", "Beta.esp", "LightOne.esl", "LightTwo.esl"],
        &[
            "Fallout4.esm",
            "Alpha.esp",
            "Beta.esp",
            "LightOne.esl",
            "LightTwo.esl",
        ],
        &policy,
    );
    let plan_ba = build_supplied_plan(
        vec![
            esm("Fallout4.esm", &[], 1),
            esp("Alpha.esp", &["Fallout4.esm"], 2),
            esp("Beta.esp", &["Fallout4.esm"], 3),
            esl("LightOne.esl", &["Fallout4.esm"], 4),
            esl("LightTwo.esl", &["Fallout4.esm"], 5),
        ],
        &["Beta.esp", "Alpha.esp", "LightTwo.esl", "LightOne.esl"],
        &[
            "Fallout4.esm",
            "Beta.esp",
            "Alpha.esp",
            "LightTwo.esl",
            "LightOne.esl",
        ],
        &policy,
    );

    let s1 = build_session(&plan_ab, 1, profile);
    let s2 = build_session(&plan_ba, 2, profile);
    let def_ctx = RawFormContext::record_definition(Some(FourCc(*b"WEAP")), Some(1));

    let k_alpha_1 = s1
        .plugin_resolver(&make_key("Alpha.esp"))
        .expect("r1")
        .resolve_u32(0x0100_0801, def_ctx)
        .expect("res1")
        .stable_key()
        .expect("stable")
        .clone();
    let k_alpha_2 = s2
        .plugin_resolver(&make_key("Alpha.esp"))
        .expect("r2")
        .resolve_u32(0x0100_0801, def_ctx)
        .expect("res2")
        .stable_key()
        .expect("stable")
        .clone();
    assert_eq!(k_alpha_1, k_alpha_2);

    let rt_alpha_1 = s1.stable_to_runtime(&k_alpha_1).expect("rt1");
    let rt_alpha_2 = s2.stable_to_runtime(&k_alpha_2).expect("rt2");
    assert_eq!(rt_alpha_1.raw(), 0x0100_0801);
    assert_eq!(rt_alpha_2.raw(), 0x0200_0801);
    assert_ne!(rt_alpha_1.raw(), rt_alpha_2.raw());

    let k_light_1 = s1
        .plugin_resolver(&make_key("LightOne.esl"))
        .expect("lr1")
        .resolve_u32(0x0100_0805, def_ctx)
        .expect("lres1")
        .stable_key()
        .expect("stable")
        .clone();
    let k_light_2 = s2
        .plugin_resolver(&make_key("LightOne.esl"))
        .expect("lr2")
        .resolve_u32(0x0100_0805, def_ctx)
        .expect("lres2")
        .stable_key()
        .expect("stable")
        .clone();
    assert_eq!(k_light_1, k_light_2);
    assert_eq!(
        s1.stable_to_runtime(&k_light_1).expect("lrt1").raw(),
        0xFE00_0805
    );
    assert_eq!(
        s2.stable_to_runtime(&k_light_2).expect("lrt2").raw(),
        0xFE00_1805
    );
}

#[test]
fn mast_reorder_is_not_equivalent_and_stale_raw_is_rejected() {
    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_candidate_conservative();

    let plan_ab = build_standalone_plan(
        vec![
            esm("MasterA.esm", &[], 1),
            esm("MasterB.esm", &[], 2),
            esp("Child.esp", &["MasterA.esm", "MasterB.esm"], 10),
        ],
        &["Child.esp"],
        &policy,
    );
    let plan_ba = build_standalone_plan(
        vec![
            esm("MasterA.esm", &[], 1),
            esm("MasterB.esm", &[], 2),
            esp("Child.esp", &["MasterB.esm", "MasterA.esm"], 10),
        ],
        &["Child.esp"],
        &policy,
    );

    let s_ab = build_session(&plan_ab, 1, profile);
    let s_ba = build_session(&plan_ba, 2, profile);
    let child = make_key("Child.esp");
    let ctx = RawFormContext::field_reference(
        Some(FourCc(*b"WEAP")),
        Some(FourCc(*b"KYWD")),
        Some(1),
        Some(40),
    );

    let raw_ab = s_ab.make_raw_id(&child, 0x0000_0801, ctx).expect("raw ab");
    let raw_ba = s_ba.make_raw_id(&child, 0x0000_0801, ctx).expect("raw ba");
    assert_ne!(raw_ab.mast_version(), raw_ba.mast_version());
    assert_ne!(raw_ab, raw_ba);
    assert!(!raw_ab.same_mast_context(&raw_ba));

    let resolved_ab = s_ab.resolve_raw(&raw_ab).expect("res ab");
    let resolved_ba = s_ba.resolve_raw(&raw_ba).expect("res ba");
    assert_eq!(
        resolved_ab.stable_key().expect("k").namespace(),
        &make_key("MasterA.esm")
    );
    assert_eq!(
        resolved_ba.stable_key().expect("k").namespace(),
        &make_key("MasterB.esm")
    );
    assert_ne!(resolved_ab.stable_key(), resolved_ba.stable_key());

    assert!(matches!(
        s_ba.resolve_raw(&raw_ab),
        Err(KeyError::MastTableMismatch { plugin, .. }) if plugin == child
    ));
}

#[test]
fn source_revision_mismatch_rejected_while_stable_key_persists() {
    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_candidate_conservative();

    let plan_r1 = build_standalone_plan(
        vec![
            esm("Base.esm", &[], 100),
            esp("Mod.esp", &["Base.esm"], 200),
        ],
        &["Mod.esp"],
        &policy,
    );
    let plan_r2 = build_standalone_plan(
        vec![
            esm("Base.esm", &[], 100),
            esp("Mod.esp", &["Base.esm"], 201),
        ],
        &["Mod.esp"],
        &policy,
    );

    let s1 = build_session(&plan_r1, 1, profile);
    let s2 = build_session(&plan_r2, 2, profile);
    let mod_key = make_key("Mod.esp");
    let ctx = RawFormContext::record_definition(Some(FourCc(*b"MISC")), Some(1));

    let raw_r1 = s1.make_raw_id(&mod_key, 0x0100_0900, ctx).expect("r1");
    let raw_r2 = s2.make_raw_id(&mod_key, 0x0100_0900, ctx).expect("r2");
    assert_ne!(raw_r1, raw_r2);

    assert_eq!(
        s2.resolve_raw(&raw_r1),
        Err(KeyError::SourceRevisionMismatch {
            plugin: mod_key.clone(),
            expected: Some(SourceRevision(201)),
            actual: Some(SourceRevision(200)),
        })
    );

    let stable_1 = s1
        .resolve_raw(&raw_r1)
        .expect("s1")
        .stable_key()
        .expect("k1")
        .clone();
    let stable_2 = s2
        .resolve_raw(&raw_r2)
        .expect("s2")
        .stable_key()
        .expect("k2")
        .clone();
    assert_eq!(stable_1, stable_2);
}

#[test]
fn equal_slot_numbers_different_classes_same_locals_different_plugins_and_repeated_sessions() {
    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_confirmed_external(0x001);
    let plan = build_supplied_plan(
        vec![
            esm("Reg0.esm", &[], 1),
            esp("Reg1.esp", &["Reg0.esm"], 2),
            esl("Light0.esl", &["Reg0.esm"], 3),
            esl("Light1.esl", &["Reg0.esm"], 4),
        ],
        &["Reg1.esp", "Light0.esl", "Light1.esl"],
        &["Reg0.esm", "Reg1.esp", "Light0.esl", "Light1.esl"],
        &policy,
    );

    let gen1 = SessionGeneration::new(1);
    let gen2 = gen1.checked_next().expect("gen2");
    assert_eq!(
        SessionGeneration::new(u64::MAX).checked_next(),
        Err(KeyError::SessionGenerationExhausted)
    );

    let s1 = KeySession::build(&plan, gen1, profile).expect("s1");
    let s2 = KeySession::build(&plan, gen2, profile).expect("s2");

    let reg0 = make_key("Reg0.esm");
    let reg1 = make_key("Reg1.esp");
    let light0 = make_key("Light0.esl");
    let light1 = make_key("Light1.esl");

    assert_eq!(s1.plugin_slot(&reg0).expect("s").slot_index(), 0);
    assert_eq!(s1.plugin_slot(&light0).expect("s").slot_index(), 0);
    assert_ne!(
        s1.plugin_slot(&reg0).expect("s"),
        s1.plugin_slot(&light0).expect("s")
    );

    let local_801 = LocalFormNumber::from_light_12(0x0801).expect("local");
    let stables = [
        StableFormKey::new(reg0.clone(), local_801),
        StableFormKey::new(reg1.clone(), local_801),
        StableFormKey::new(light0.clone(), local_801),
        StableFormKey::new(light1.clone(), local_801),
    ];

    let mut unique_stables = HashSet::new();
    let mut unique_sessions = HashSet::new();
    let mut unique_runtimes = HashSet::new();

    for st in &stables {
        assert!(unique_stables.insert(st.clone()));
        let sk = s1.stable_to_session(st).expect("skey");
        assert!(unique_sessions.insert(sk));
        assert_eq!(s1.session_to_stable(sk).expect("back"), *st);

        let rt = s1.session_to_runtime(sk).expect("rt");
        assert!(unique_runtimes.insert(rt.raw()));
        assert_eq!(s1.runtime_to_session(rt).expect("rt back"), sk);
        assert_eq!(s1.runtime_to_stable(rt).expect("rt stable"), *st);
    }

    assert_eq!(
        s1.stable_to_runtime(&stables[0]).expect("r0").raw(),
        0x0000_0801
    );
    assert_eq!(
        s1.stable_to_runtime(&stables[1]).expect("r1").raw(),
        0x0100_0801
    );
    assert_eq!(
        s1.stable_to_runtime(&stables[2]).expect("l0").raw(),
        0xFE00_0801
    );
    assert_eq!(
        s1.stable_to_runtime(&stables[3]).expect("l1").raw(),
        0xFE00_1801
    );

    let (borrowed_plugin, borrowed_local) = s1
        .session_to_stable_ref(s1.stable_to_session(&stables[3]).expect("sk"))
        .expect("ref");
    assert_eq!(borrowed_plugin, &light1);
    assert_eq!(borrowed_local, local_801);

    assert!(matches!(
        s1.decode_runtime_u32(0xFE00_0000),
        Err(KeyError::LocalIdZeroNotAllowed {
            target_class: FormNamespaceClass::Light,
            ..
        })
    ));
    assert!(matches!(
        s1.decode_runtime_u32(0x0100_0000),
        Err(KeyError::LocalIdZeroNotAllowed {
            target_class: FormNamespaceClass::Regular,
            ..
        })
    ));
    assert_eq!(
        s1.decode_runtime_u32(0xFEFF_F801),
        Err(KeyError::SlotOutOfRange {
            class: FormNamespaceClass::Light,
            slot_index: 0x0FFF,
            available_count: 2,
        })
    );

    let s_min_800 = KeySession::build(
        &plan,
        SessionGeneration::new(99),
        KeyProfile::fallout4_confirmed_external(0x800),
    )
    .expect("s_min_800");
    assert!(matches!(
        s_min_800.decode_runtime_u32(0xFE00_0001),
        Err(KeyError::LocalIdBelowNamespaceMin {
            target_class: FormNamespaceClass::Light,
            local_value: 1,
            min_allowed: 0x800,
            ..
        })
    ));

    let s1_key = s1.stable_to_session(&stables[0]).expect("s1 key");
    let s1_rt = s1.session_to_runtime(s1_key).expect("s1 rt");
    assert_eq!(
        s2.session_to_stable(s1_key),
        Err(KeyError::SessionGenerationMismatch {
            expected: gen2,
            actual: gen1,
        })
    );
    assert_eq!(
        s2.session_to_runtime(s1_key),
        Err(KeyError::SessionGenerationMismatch {
            expected: gen2,
            actual: gen1,
        })
    );
    assert_eq!(
        s2.runtime_to_session(s1_rt),
        Err(KeyError::SessionGenerationMismatch {
            expected: gen2,
            actual: gen1,
        })
    );
    assert_eq!(
        s2.plugin_by_slot(s1.plugin_slot(&reg0).expect("slot")),
        Err(KeyError::SessionGenerationMismatch {
            expected: gen2,
            actual: gen1,
        })
    );

    let forged_bad_light_local = SessionFormKey::from_parts(
        gen1,
        FormNamespaceClass::Light,
        0,
        LocalFormNumber::from_regular_24(0x0012_3456).expect("24bit"),
    );
    assert!(matches!(
        s1.session_to_stable(forged_bad_light_local),
        Err(KeyError::LocalIdExceedsNamespaceWidth {
            target_class: FormNamespaceClass::Light,
            local_value: 0x0012_3456,
            ..
        })
    ));

    let forged_oor_slot =
        SessionFormKey::from_parts(gen1, FormNamespaceClass::Regular, 99, local_801);
    assert_eq!(
        s1.session_to_stable(forged_oor_slot),
        Err(KeyError::SlotOutOfRange {
            class: FormNamespaceClass::Regular,
            slot_index: 99,
            available_count: 2,
        })
    );
}

#[test]
fn max_regular_fd_and_max_light_fff_boundary_slots_and_overflows() {
    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_confirmed_external(0x001);

    let mut reg_names: Vec<String> = Vec::with_capacity(254);
    let mut reg_candidates = Vec::with_capacity(254);
    for i in 0..254 {
        let name = format!("R{:03}.esp", i);
        reg_candidates.push(esp(&name, &[], i as u64 + 1));
        reg_names.push(name);
    }
    let reg_refs: Vec<&str> = reg_names.iter().map(String::as_str).collect();
    let reg_plan = build_supplied_plan(reg_candidates, &reg_refs, &reg_refs, &policy);
    let reg_session = build_session(&reg_plan, 1, profile);
    assert_eq!(reg_session.regular_slot_count(), 254);

    let last_reg = make_key("R253.esp");
    assert_eq!(
        reg_session
            .plugin_slot(&last_reg)
            .expect("slot")
            .slot_index(),
        0xFD
    );
    let last_reg_key = StableFormKey::new(
        last_reg,
        LocalFormNumber::from_regular_24(0x00FF_FFFF).expect("max 24"),
    );
    let rt_last_reg = reg_session.stable_to_runtime(&last_reg_key).expect("rt");
    assert_eq!(rt_last_reg.raw(), 0xFDFF_FFFF);
    assert_eq!(
        reg_session.runtime_to_stable(rt_last_reg).expect("back"),
        last_reg_key
    );

    assert!(matches!(
        KeySession::build(
            &reg_plan,
            SessionGeneration::new(2),
            profile.with_max_regular_slot(0xFC),
        ),
        Err(KeyError::RegularSlotLimitExceeded {
            count: 254,
            max_slot: 0xFC,
        })
    ));

    let mut light_names: Vec<String> = Vec::with_capacity(4096);
    let mut light_candidates = Vec::with_capacity(4096);
    for i in 0..4096 {
        let name = format!("L{:04}.esl", i);
        light_candidates.push(esl(&name, &[], i as u64 + 1));
        light_names.push(name);
    }
    let light_refs: Vec<&str> = light_names.iter().map(String::as_str).collect();
    let light_plan = build_supplied_plan(light_candidates, &light_refs, &light_refs, &policy);
    let light_session = build_session(&light_plan, 3, profile);
    assert_eq!(light_session.light_slot_count(), 4096);

    let first_light = make_key("L0000.esl");
    let mid_light = make_key("L0291.esl");
    let last_light = make_key("L4095.esl");
    assert_eq!(
        light_session
            .plugin_slot(&mid_light)
            .expect("slot")
            .slot_index(),
        0x0123
    );
    assert_eq!(
        light_session
            .plugin_slot(&last_light)
            .expect("slot")
            .slot_index(),
        0x0FFF
    );

    let first_light_key = StableFormKey::new(
        first_light,
        LocalFormNumber::from_light_12(0x0001).expect("min"),
    );
    let mid_light_key = StableFormKey::new(
        mid_light,
        LocalFormNumber::from_light_12(0x0ABC).expect("mid"),
    );
    let last_light_key = StableFormKey::new(
        last_light,
        LocalFormNumber::from_light_12(0x0FFF).expect("max"),
    );
    let rt_first = light_session
        .stable_to_runtime(&first_light_key)
        .expect("rt first");
    let rt_mid = light_session
        .stable_to_runtime(&mid_light_key)
        .expect("rt mid");
    let rt_last = light_session
        .stable_to_runtime(&last_light_key)
        .expect("rt last");
    assert_eq!(rt_first.raw(), 0xFE00_0001);
    assert_eq!(rt_mid.raw(), 0xFE12_3ABC);
    assert_eq!(rt_last.raw(), 0xFEFF_FFFF);
    assert_eq!(
        light_session.runtime_to_stable(rt_first).expect("back1"),
        first_light_key
    );
    assert_eq!(
        light_session.runtime_to_stable(rt_mid).expect("back mid"),
        mid_light_key
    );
    assert_eq!(
        light_session.runtime_to_stable(rt_last).expect("back2"),
        last_light_key
    );

    assert!(matches!(
        KeySession::build(
            &light_plan,
            SessionGeneration::new(4),
            profile.with_max_light_slot(0x0FFE),
        ),
        Err(KeyError::LightSlotLimitExceeded {
            count: 4096,
            max_slot: 0x0FFE,
        })
    ));
}

#[test]
fn plugin_key_resolver_exposes_consistent_owning_session() {
    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_candidate_conservative();
    let plan = build_standalone_plan(
        vec![esm("Base.esm", &[], 1), esp("Mod.esp", &["Base.esm"], 2)],
        &["Mod.esp"],
        &policy,
    );
    let session = build_session(&plan, 42, profile);
    let session_same_gen = build_session(&plan, 42, profile);
    assert_ne!(session.instance_id(), session_same_gen.instance_id());
    assert_eq!(session.instance_id(), session.clone().instance_id());

    let mod_key = make_key("Mod.esp");
    let resolver = session.plugin_resolver(&mod_key).expect("resolver");
    assert_eq!(resolver.session().generation(), SessionGeneration::new(42));
    assert_eq!(resolver.session().instance_id(), session.instance_id());
    assert!(std::ptr::eq(resolver.session(), &session));

    let stable = StableFormKey::new(
        make_key("Base.esm"),
        LocalFormNumber::from_regular_24(0x0000_0801).expect("local"),
    );
    assert_eq!(
        resolver.stable_to_session(&stable).expect("from resolver"),
        session.stable_to_session(&stable).expect("from session")
    );
}
