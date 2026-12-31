mod common;

use ck_keys::{
    propose_fresh_form_key, CompleteFormOccupancy, FormNamespaceClass, FreshFormError, KeyError,
    KeyProfile, LocalFormNumber, RawFormContext, StableFormKey, ZeroLocalPolicy, REGULAR_LOCAL_MAX,
};
use ck_masters::{
    resolve_standalone, LoadOrderPlan, MasterPolicy, PluginCatalog, PluginSelection,
    SelectionOrigin,
};
use common::*;

const EMPTY: CompleteFormOccupancy<'static> = CompleteFormOccupancy {
    active: &[],
    deleted: &[],
    reserved: &[],
};

fn plan() -> LoadOrderPlan {
    let policy = MasterPolicy::fallout4_default();
    let catalog = PluginCatalog::build(
        vec![
            esm("Fallout4.esm", &[], 1),
            esl("Light.esl", &["Fallout4.esm"], 2),
            esp("Other.esp", &["Fallout4.esm"], 3),
            esp("Own.esp", &["Fallout4.esm", "Light.esl"], 4),
        ],
        policy.name_policy,
    )
    .unwrap();
    let selection = PluginSelection::from_names(["Other.esp"]).with_active("Own.esp");
    resolve_standalone(&catalog, &selection, &policy).unwrap()
}

fn key(name: &str, local: u32) -> StableFormKey {
    StableFormKey::new(
        make_key(name),
        LocalFormNumber::from_regular_24(local).unwrap(),
    )
}

fn own(local: u32) -> StableFormKey {
    key("Own.esp", local)
}

fn small_profile() -> KeyProfile {
    KeyProfile::fallout4_confirmed_external(1)
        .with_regular_local_bits(12)
        .with_regular_min_local(4092)
}

#[test]
fn all_small_occupancy_partitions_and_cursors_match_linear_oracle() {
    let session = build_session(&plan(), 1, small_profile());
    for pattern in 0..256u32 {
        let mut groups = [Vec::new(), Vec::new(), Vec::new()];
        for offset in (0..4).rev() {
            let state = (pattern >> (offset * 2)) & 3;
            if state != 0 {
                groups[state as usize - 1].push(own(4092 + offset));
            }
        }
        let snapshot = CompleteFormOccupancy {
            active: &groups[0],
            deleted: &groups[1],
            reserved: &groups[2],
        };
        for start in 4092..=4095 {
            let expected = (start..=4095)
                .find(|local| (pattern >> ((local - 4092) * 2)) & 3 == 0)
                .map(own)
                .ok_or(FreshFormError::Exhausted);
            assert_eq!(
                propose_fresh_form_key(&session, &make_key("own.ESP"), start, snapshot),
                expected,
                "pattern {pattern}, start {start}"
            );
        }
    }
}

#[test]
fn sparse_proposal_round_trips_without_reserving_or_updating_header() {
    let session = build_session(&plan(), 2, KeyProfile::default());
    let plugin = make_key("OWN.esp");
    let before = session.plugin_by_key(&plugin).unwrap().hedr;
    let active = [own(REGULAR_LOCAL_MAX), key("Fallout4.esm", 4), own(1)];
    let deleted = [key("Light.esl", 0x800), own(3)];
    let reserved = [own(2)];
    let snapshot = CompleteFormOccupancy {
        active: &active,
        deleted: &deleted,
        reserved: &reserved,
    };
    assert_eq!(
        propose_fresh_form_key(&session, &plugin, 1, EMPTY),
        Ok(own(1))
    );
    for _ in 0..2 {
        let result = propose_fresh_form_key(&session, &plugin, 1, snapshot).unwrap();
        assert_eq!(result, own(4));
        assert_eq!(result.namespace().raw_name(), "Own.esp");
        let resolver = session.plugin_resolver(&plugin).unwrap();
        let raw = resolver
            .encode_stable(&result, RawFormContext::record_definition(None, None))
            .unwrap();
        assert_eq!(raw.raw(), 0x02000004);
        assert_eq!(
            resolver.resolve_raw(&raw).unwrap().stable_key(),
            Some(&result)
        );
        assert_eq!(session.plugin_by_key(&plugin).unwrap().hedr, before);
    }
    assert_eq!(
        propose_fresh_form_key(&session, &plugin, 0x800, snapshot),
        Ok(own(0x800))
    );
    assert_eq!(
        propose_fresh_form_key(&session, &plugin, REGULAR_LOCAL_MAX, EMPTY),
        Ok(own(REGULAR_LOCAL_MAX))
    );
    assert_eq!(
        propose_fresh_form_key(&session, &plugin, REGULAR_LOCAL_MAX, snapshot),
        Err(FreshFormError::Exhausted)
    );
}

#[test]
fn invalid_cursor_and_out_of_profile_entries_fail_before_any_gap_is_returned() {
    let session = build_session(&plan(), 3, small_profile());
    let plugin = make_key("Own.esp");
    for start in [0, 4091, 4096, u32::MAX] {
        assert_eq!(
            propose_fresh_form_key(&session, &plugin, start, EMPTY),
            Err(FreshFormError::InvalidCursor {
                start,
                min: 4092,
                max: 4095
            })
        );
    }
    for bad in [own(4091), own(4096), key("Light.esl", 4096)] {
        let entries = [bad];
        for snapshot in [
            CompleteFormOccupancy {
                active: &entries,
                ..EMPTY
            },
            CompleteFormOccupancy {
                deleted: &entries,
                ..EMPTY
            },
            CompleteFormOccupancy {
                reserved: &entries,
                ..EMPTY
            },
        ] {
            assert!(matches!(
                propose_fresh_form_key(&session, &plugin, 4092, snapshot),
                Err(FreshFormError::Key(
                    KeyError::LocalIdBelowNamespaceMin { .. }
                        | KeyError::LocalIdExceedsNamespaceWidth { .. }
                ))
            ));
        }
    }
}

#[test]
fn duplicate_and_contradictory_entries_include_case_aliases_and_foreign_duplicates() {
    let session = build_session(&plan(), 4, KeyProfile::default());
    let entries = [own(8), key("OWN.ESP", 8)];
    for snapshot in [
        CompleteFormOccupancy {
            active: &entries,
            ..EMPTY
        },
        CompleteFormOccupancy {
            deleted: &entries,
            ..EMPTY
        },
        CompleteFormOccupancy {
            reserved: &entries,
            ..EMPTY
        },
        CompleteFormOccupancy {
            active: &entries[..1],
            deleted: &entries[1..],
            ..EMPTY
        },
        CompleteFormOccupancy {
            active: &entries[..1],
            reserved: &entries[1..],
            ..EMPTY
        },
        CompleteFormOccupancy {
            deleted: &entries[..1],
            reserved: &entries[1..],
            ..EMPTY
        },
    ] {
        assert_eq!(
            propose_fresh_form_key(&session, &make_key("Own.esp"), 1, snapshot),
            Err(FreshFormError::DuplicateOccupancy(own(8)))
        );
    }
    let foreign = [key("Fallout4.esm", 8)];
    assert_eq!(
        propose_fresh_form_key(
            &session,
            &make_key("Own.esp"),
            1,
            CompleteFormOccupancy {
                active: &foreign,
                deleted: &foreign,
                ..EMPTY
            }
        ),
        Err(FreshFormError::DuplicateOccupancy(foreign[0].clone()))
    );
}

#[test]
fn only_session_policy_and_declared_overrides_are_accepted() {
    let session = build_session(&plan(), 5, KeyProfile::default());
    let plugin = make_key("Own.esp");
    let alias = make_exact_key("Own.esp");
    let unknown = make_key("Absent.esp");
    for target in [&alias, &unknown] {
        let error = session.plugin_by_key(target).unwrap_err();
        assert_eq!(
            propose_fresh_form_key(&session, target, 1, EMPTY),
            Err(FreshFormError::Key(error.clone()))
        );
        let entries = [StableFormKey::new(target.clone(), own(1).local())];
        for snapshot in [
            CompleteFormOccupancy {
                active: &entries,
                ..EMPTY
            },
            CompleteFormOccupancy {
                deleted: &entries,
                ..EMPTY
            },
            CompleteFormOccupancy {
                reserved: &entries,
                ..EMPTY
            },
        ] {
            assert_eq!(
                propose_fresh_form_key(&session, &plugin, 1, snapshot),
                Err(FreshFormError::Key(error.clone()))
            );
        }
    }
    assert!(matches!(
        propose_fresh_form_key(
            &session,
            &plugin,
            1,
            CompleteFormOccupancy {
                active: &[key("Other.esp", 1)],
                ..EMPTY
            }
        ),
        Err(FreshFormError::Key(
            KeyError::TargetPluginNotInMasterTable { .. }
        ))
    ));
    let foreign = key("Fallout4.esm", 1);
    assert_eq!(
        propose_fresh_form_key(
            &session,
            &plugin,
            1,
            CompleteFormOccupancy {
                reserved: std::slice::from_ref(&foreign),
                ..EMPTY
            }
        ),
        Err(FreshFormError::ForeignReservation(foreign.clone()))
    );
}

#[test]
fn only_consistent_active_regular_esp_is_eligible() {
    let plan = plan();
    let session = build_session(&plan, 6, KeyProfile::default());
    for name in ["Fallout4.esm", "Other.esp", "Light.esl"] {
        assert_eq!(
            propose_fresh_form_key(&session, &make_key(name), 1, EMPTY),
            Err(FreshFormError::NotEditableEsp)
        );
    }
    let index = plan.active_plan_index.unwrap();
    for variant in 0..10 {
        let mut altered = plan.clone();
        let target = &mut altered.ordered_plugins[index];
        match variant {
            0 => target.role.is_base_master = true,
            1 => target.role.is_effective_master = true,
            2 => target.header_flags.raw = ck_format::FILE_FLAG_ESM,
            3 => target.header_flags.raw = ck_format::FILE_FLAG_ESL,
            4 => altered.active_plugin = None,
            5 => target.role.is_active = false,
            6 => target.role.selection_origin = SelectionOrigin::ImplicitDependency,
            7 => altered.active_plan_index = None,
            8 => altered.active_plan_index = Some(altered.ordered_plugins.len()),
            _ => {
                altered
                    .ordered_plugins
                    .iter_mut()
                    .find(|p| p.key == make_key("Other.esp"))
                    .unwrap()
                    .role
                    .is_active = true
            }
        }
        let session = build_session(&altered, 40 + variant, KeyProfile::default());
        assert_eq!(
            propose_fresh_form_key(&session, &make_key("Own.esp"), 1, EMPTY),
            Err(FreshFormError::NotEditableEsp)
        );
    }
}

#[test]
fn zero_is_never_a_fresh_ordinary_id_even_with_permissive_resolution() {
    let profile = KeyProfile::default()
        .with_regular_min_local(0)
        .with_zero_local_policy(ZeroLocalPolicy::Allow);
    let session = build_session(&plan(), 13, profile);
    let plugin = make_key("Own.esp");
    let zero = LocalFormNumber::new(0, FormNamespaceClass::Regular, &profile).unwrap();
    assert!(matches!(
        propose_fresh_form_key(&session, &plugin, 0, EMPTY),
        Err(FreshFormError::InvalidCursor { .. })
    ));
    assert!(matches!(
        propose_fresh_form_key(
            &session,
            &plugin,
            1,
            CompleteFormOccupancy {
                reserved: &[StableFormKey::new(plugin.clone(), zero)],
                ..EMPTY
            }
        ),
        Err(FreshFormError::Key(KeyError::LocalIdZeroNotAllowed { .. }))
    ));
}

#[test]
fn permissive_active_master_and_light_plans_do_not_grant_eligibility() {
    let policy = MasterPolicy::fallout4_default().with_allow_save_esm(true);
    for (variant, (name, flags)) in [
        ("Master.esm", ck_format::FILE_FLAG_ESM),
        ("Flagged.esp", ck_format::FILE_FLAG_ESM),
        ("Light.esp", ck_format::FILE_FLAG_ESL),
        ("Light.esl", ck_format::FILE_FLAG_ESL),
    ]
    .into_iter()
    .enumerate()
    {
        let catalog = PluginCatalog::build(
            vec![candidate(name, flags, hedr_v10(), &[], Some(1))],
            policy.name_policy,
        )
        .unwrap();
        let selection = PluginSelection::default().with_active(name);
        let plan = resolve_standalone(&catalog, &selection, &policy).unwrap();
        let session = build_session(
            &plan,
            14 + variant as u64,
            KeyProfile::fallout4_confirmed_external(1),
        );
        assert_eq!(
            propose_fresh_form_key(&session, &make_key(name), 0x800, EMPTY),
            Err(FreshFormError::NotEditableEsp)
        );
    }
}

#[test]
fn unconfirmed_light_lower_bound_rejects_declared_override() {
    let session = build_session(&plan(), 50, KeyProfile::default());
    let plugin = make_key("Own.esp");
    let below = [key("Light.esl", 0x7ff)];
    let at = [key("Light.esl", 0x800)];
    for snapshot in [
        CompleteFormOccupancy {
            active: &below,
            ..EMPTY
        },
        CompleteFormOccupancy {
            deleted: &below,
            ..EMPTY
        },
    ] {
        assert_eq!(
            propose_fresh_form_key(&session, &plugin, 1, snapshot),
            Err(FreshFormError::Key(KeyError::UnconfirmedLightLowerBound {
                target_plugin: Some(make_key("Light.esl")),
                hedr_version_bits: Some(hedr_v10().version_bits),
                local_value: 0x7ff,
                threshold: 0x800,
            }))
        );
    }
    assert_eq!(
        propose_fresh_form_key(
            &session,
            &plugin,
            1,
            CompleteFormOccupancy {
                active: &at,
                ..EMPTY
            }
        ),
        Ok(own(1))
    );
}

#[test]
fn active_ordinary_esp_with_dependent_is_rejected_even_if_role_looks_editable() {
    let policy = MasterPolicy::fallout4_default().with_allow_master_esp(true);
    let catalog = PluginCatalog::build(
        vec![
            esm("Fallout4.esm", &[], 1),
            esp("Own.esp", &["Fallout4.esm"], 2),
            esp("Child.esp", &["Fallout4.esm", "Own.esp"], 3),
        ],
        policy.name_policy,
    )
    .unwrap();
    let selection = PluginSelection::from_names(["Own.esp"]).with_active("Child.esp");
    let mut plan = resolve_standalone(&catalog, &selection, &policy).unwrap();
    let index = plan.find_by_key(&make_key("Own.esp")).unwrap().plan_index;
    let child = plan.active_plan_index.unwrap();
    assert!(plan.ordered_plugins[child]
        .masters
        .iter()
        .any(|master| master.target_plan_index == index));
    plan.active_plugin = Some(make_key("Own.esp"));
    plan.active_plan_index = Some(index);
    plan.ordered_plugins[child].role.is_active = false;
    plan.ordered_plugins[index].role.is_active = true;
    plan.ordered_plugins[index].role.is_effective_master = false;
    let session = build_session(&plan, 51, KeyProfile::default());
    assert_eq!(
        propose_fresh_form_key(&session, &make_key("Own.esp"), 1, EMPTY),
        Err(FreshFormError::NotEditableEsp)
    );
}
