mod common;

use ck_format::FILE_FLAG_ESM;
use ck_masters::{
    resolve_standalone, validate_supplied_order_strs, ImplicitDependencyPolicy, MastNulPolicy,
    MasterErrorKind, MasterPolicy, NameError, NamePolicyVersion, OrderProvenance, PlanDiagnostic,
    PluginCatalog, PluginSelection, SelectionEntry, SelectionOrigin, SlotLimits,
    DEFAULT_MAX_REGULAR_PLUGINS,
};

use common::{candidate_with_flags, esm_candidate, esp_candidate};

fn plan_names(plan: &ck_masters::LoadOrderPlan) -> Vec<&str> {
    plan.ordered_plugins
        .iter()
        .map(|p| p.key.raw_name())
        .collect()
}

fn path_names(err: &ck_masters::MasterError) -> Vec<&str> {
    err.dependency_path.iter().map(|k| k.raw_name()).collect()
}

#[test]
fn empty_selection_yields_empty_plan() {
    let catalog = PluginCatalog::build(
        vec![esm_candidate("Fallout4.esm", &[])],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let plan = resolve_standalone(
        &catalog,
        &PluginSelection::default(),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();
    assert!(plan.is_empty());
    assert_eq!(plan.len(), 0);
    assert!(plan.active_plugin.is_none());
    assert!(plan.active_plan_index.is_none());
    assert_eq!(plan.slot_counts.total_count, 0);
    assert_eq!(plan.provenance, OrderProvenance::StandaloneInputOrderTies);

    let supplied = validate_supplied_order_strs(
        &catalog,
        &PluginSelection::default(),
        &[],
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();
    assert!(supplied.is_empty());
    assert_eq!(
        supplied.provenance,
        OrderProvenance::ValidatedSuppliedCkOrder
    );
}

#[test]
fn chain_has_unique_order_with_implicit_and_explicit_selections() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Fallout4.esm", &[]),
            esm_candidate("XDI.esm", &["Fallout4.esm"]),
            esp_candidate("Talking10mm.esp", &["Fallout4.esm", "XDI.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let sel_active_only = PluginSelection::new(vec![SelectionEntry::active("Talking10mm.esp")]);
    let plan = resolve_standalone(
        &catalog,
        &sel_active_only,
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();

    assert_eq!(plan.provenance, OrderProvenance::StandaloneInputOrderTies);
    assert_eq!(
        plan_names(&plan),
        vec!["Fallout4.esm", "XDI.esm", "Talking10mm.esp"]
    );
    assert_eq!(
        plan.active_plugin.as_ref().map(|k| k.raw_name()),
        Some("Talking10mm.esp")
    );
    assert_eq!(plan.active_plan_index, Some(2));
    assert_eq!(
        plan.ordered_plugins[0].role.selection_origin,
        SelectionOrigin::ImplicitDependency
    );
    assert_eq!(
        plan.ordered_plugins[1].role.selection_origin,
        SelectionOrigin::ImplicitDependency
    );
    assert_eq!(
        plan.ordered_plugins[2].role.selection_origin,
        SelectionOrigin::Explicit { input_index: 0 }
    );
    assert!(!plan
        .diagnostics
        .iter()
        .any(|d| matches!(d, PlanDiagnostic::StandaloneTieBreakUsed { .. })));

    let talking = &plan.ordered_plugins[2];
    assert_eq!(talking.masters.len(), 2);
    assert_eq!(talking.masters[0].mast_index, 0);
    assert_eq!(talking.masters[0].target_key.raw_name(), "Fallout4.esm");
    assert_eq!(talking.masters[0].target_plan_index, 0);
    assert_eq!(talking.masters[1].mast_index, 1);
    assert_eq!(talking.masters[1].target_key.raw_name(), "XDI.esm");
    assert_eq!(talking.masters[1].target_plan_index, 1);
}

#[test]
fn diamond_breaks_ties_by_input_order_and_never_sorts_mast() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Base.esm", &[]),
            esm_candidate("BranchA.esm", &["Base.esm"]),
            esm_candidate("BranchB.esm", &["Base.esm"]),
            esp_candidate("Top.esp", &["Base.esm", "BranchB.esm", "BranchA.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let policy = MasterPolicy::fallout4_default();

    let sel_ab = PluginSelection::from_names(["Base.esm", "BranchA.esm", "BranchB.esm"])
        .with_active("Top.esp");
    let plan_ab = resolve_standalone(&catalog, &sel_ab, &policy).unwrap();
    assert_eq!(
        plan_names(&plan_ab),
        vec!["Base.esm", "BranchA.esm", "BranchB.esm", "Top.esp"]
    );
    assert!(plan_ab
        .diagnostics
        .contains(&PlanDiagnostic::StandaloneTieBreakUsed { tie_count: 1 }));

    let top_ab = &plan_ab.ordered_plugins[3];
    assert_eq!(top_ab.masters[0].target_key.raw_name(), "Base.esm");
    assert_eq!(top_ab.masters[0].mast_index, 0);
    assert_eq!(top_ab.masters[0].target_plan_index, 0);
    assert_eq!(top_ab.masters[1].target_key.raw_name(), "BranchB.esm");
    assert_eq!(top_ab.masters[1].mast_index, 1);
    assert_eq!(top_ab.masters[1].target_plan_index, 2);
    assert_eq!(top_ab.masters[2].target_key.raw_name(), "BranchA.esm");
    assert_eq!(top_ab.masters[2].mast_index, 2);
    assert_eq!(top_ab.masters[2].target_plan_index, 1);

    let sel_ba = PluginSelection::from_names(["Base.esm", "BranchB.esm", "BranchA.esm"])
        .with_active("Top.esp");
    let plan_ba = resolve_standalone(&catalog, &sel_ba, &policy).unwrap();
    assert_eq!(
        plan_names(&plan_ba),
        vec!["Base.esm", "BranchB.esm", "BranchA.esm", "Top.esp"]
    );

    let sel_implicit = PluginSelection::new(vec![SelectionEntry::active("Top.esp")]);
    let plan_implicit = resolve_standalone(&catalog, &sel_implicit, &policy).unwrap();
    assert_eq!(
        plan_names(&plan_implicit),
        vec!["Base.esm", "BranchB.esm", "BranchA.esm", "Top.esp"]
    );
}

#[test]
fn supplied_ck_order_validates_any_valid_topological_order_and_rejects_violations() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Base.esm", &[]),
            esm_candidate("BranchA.esm", &["Base.esm"]),
            esm_candidate("BranchB.esm", &["Base.esm"]),
            esp_candidate("Top.esp", &["Base.esm", "BranchB.esm", "BranchA.esm"]),
            esp_candidate("Unused.esp", &[]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let policy = MasterPolicy::fallout4_default();
    let sel = PluginSelection::new(vec![SelectionEntry::active("Top.esp")]);

    let ok_ab = validate_supplied_order_strs(
        &catalog,
        &sel,
        &["Base.esm", "BranchA.esm", "BranchB.esm", "Top.esp"],
        &policy,
    )
    .unwrap();
    assert_eq!(ok_ab.provenance, OrderProvenance::ValidatedSuppliedCkOrder);
    assert_eq!(
        plan_names(&ok_ab),
        vec!["Base.esm", "BranchA.esm", "BranchB.esm", "Top.esp"]
    );
    assert!(!ok_ab
        .diagnostics
        .iter()
        .any(|d| matches!(d, PlanDiagnostic::StandaloneTieBreakUsed { .. })));

    let ok_ba = validate_supplied_order_strs(
        &catalog,
        &sel,
        &["Base.esm", "BranchB.esm", "BranchA.esm", "Top.esp"],
        &policy,
    )
    .unwrap();
    assert_eq!(
        plan_names(&ok_ba),
        vec!["Base.esm", "BranchB.esm", "BranchA.esm", "Top.esp"]
    );

    let bad_prec = validate_supplied_order_strs(
        &catalog,
        &sel,
        &["BranchA.esm", "Base.esm", "BranchB.esm", "Top.esp"],
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        bad_prec.kind,
        MasterErrorKind::SuppliedOrderPrecedenceViolation {
            plugin_position: 0,
            master_position: 1,
            mast_index: 0,
            ..
        }
    ));
    assert_eq!(path_names(&bad_prec), vec!["BranchA.esm", "Base.esm"]);

    let missing_err = validate_supplied_order_strs(
        &catalog,
        &sel,
        &["Base.esm", "BranchA.esm", "Top.esp"],
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        missing_err.kind,
        MasterErrorKind::SuppliedOrderMissingPlugin { ref key } if key.raw_name() == "BranchB.esm"
    ));
    assert_eq!(path_names(&missing_err), vec!["Top.esp", "BranchB.esm"]);

    let extra_err = validate_supplied_order_strs(
        &catalog,
        &sel,
        &[
            "Base.esm",
            "BranchA.esm",
            "BranchB.esm",
            "Top.esp",
            "Unused.esp",
        ],
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        extra_err.kind,
        MasterErrorKind::SuppliedOrderUnexpectedPlugin {
            position: 4,
            ref key,
        } if key.raw_name() == "Unused.esp"
    ));

    let dup_err = validate_supplied_order_strs(
        &catalog,
        &sel,
        &[
            "Base.esm",
            "base.esm",
            "BranchA.esm",
            "BranchB.esm",
            "Top.esp",
        ],
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        dup_err.kind,
        MasterErrorKind::DuplicateInSuppliedOrder {
            first_position: 0,
            duplicate_position: 1,
            ..
        }
    ));

    let unknown_err = validate_supplied_order_strs(
        &catalog,
        &sel,
        &[
            "Unknown.esm",
            "Base.esm",
            "BranchA.esm",
            "BranchB.esm",
            "Top.esp",
        ],
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        unknown_err.kind,
        MasterErrorKind::SuppliedOrderPluginNotFound { position: 0, .. }
    ));

    let bad_name_err =
        validate_supplied_order_strs(&catalog, &sel, &["bad/name.esm"], &policy).unwrap_err();
    assert!(matches!(
        bad_name_err.kind,
        MasterErrorKind::SuppliedOrderInvalidName {
            position: 0,
            reason: NameError::PathSeparator { .. },
            ..
        }
    ));

    let exact_catalog = PluginCatalog::build(
        vec![
            esm_candidate("Base.esm", &[]),
            esp_candidate("Top.esp", &["Base.esm"]),
        ],
        NamePolicyVersion::ExactAsciiV1,
    )
    .unwrap();
    let exact_policy =
        MasterPolicy::fallout4_default().with_name_policy(NamePolicyVersion::ExactAsciiV1);
    let exact_case_err = validate_supplied_order_strs(
        &exact_catalog,
        &PluginSelection::from_names(["Top.esp"]),
        &["base.esm", "Top.esp"],
        &exact_policy,
    )
    .unwrap_err();
    assert!(matches!(
        exact_case_err.kind,
        MasterErrorKind::SuppliedOrderCaseMismatch { position: 0, .. }
    ));

    let bad_base_policy = MasterPolicy::fallout4_default().with_base_masters(["NoExtension"]);
    let base_err = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Base.esm"]),
        &bad_base_policy,
    )
    .unwrap_err();
    assert!(matches!(
        base_err.kind,
        MasterErrorKind::InvalidBaseMasterPolicyEntry {
            reason: NameError::MissingExtension,
            ..
        }
    ));
}

#[test]
fn missing_duplicate_self_and_cyclic_dependencies_report_exact_paths() {
    let missing_catalog = PluginCatalog::build(
        vec![
            esm_candidate("Mid.esm", &["Ghost.esm"]),
            esp_candidate("Root.esp", &["Mid.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let missing_err = resolve_standalone(
        &missing_catalog,
        &PluginSelection::from_names(["Root.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        missing_err.kind,
        MasterErrorKind::MissingMaster {
            mast_index: 0,
            ref master_raw,
            ..
        } if master_raw == b"Ghost.esm\0"
    ));
    assert_eq!(path_names(&missing_err), vec!["Root.esp", "Mid.esm"]);

    let dup_catalog = PluginCatalog::build(
        vec![
            esm_candidate("Base.esm", &[]),
            esm_candidate("Mid.esm", &["Base.esm", "base.ESM"]),
            esp_candidate("Root.esp", &["Mid.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let dup_err = resolve_standalone(
        &dup_catalog,
        &PluginSelection::from_names(["Root.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        dup_err.kind,
        MasterErrorKind::DuplicateMaster {
            first_mast_index: 0,
            duplicate_mast_index: 1,
            ..
        }
    ));
    assert_eq!(path_names(&dup_err), vec!["Root.esp", "Mid.esm"]);

    let self_catalog = PluginCatalog::build(
        vec![
            esm_candidate("SelfRef.esm", &["selfref.esm"]),
            esp_candidate("Root.esp", &["SelfRef.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let self_err = resolve_standalone(
        &self_catalog,
        &PluginSelection::from_names(["Root.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        self_err.kind,
        MasterErrorKind::SelfDependency { mast_index: 0, .. }
    ));
    assert_eq!(path_names(&self_err), vec!["Root.esp", "SelfRef.esm"]);

    let cycle_catalog = PluginCatalog::build(
        vec![
            esm_candidate("A.esm", &["B.esm"]),
            esm_candidate("B.esm", &["C.esm"]),
            esm_candidate("C.esm", &["A.esm"]),
            esp_candidate("Root.esp", &["A.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let cycle_err = resolve_standalone(
        &cycle_catalog,
        &PluginSelection::from_names(["Root.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    match &cycle_err.kind {
        MasterErrorKind::DependencyCycle { cycle } => {
            let names: Vec<&str> = cycle.iter().map(|k| k.raw_name()).collect();
            assert_eq!(names, vec!["A.esm", "B.esm", "C.esm", "A.esm"]);
        }
        other => panic!("expected DependencyCycle, got {:?}", other),
    }
    assert_eq!(
        path_names(&cycle_err),
        vec!["Root.esp", "A.esm", "B.esm", "C.esm", "A.esm"]
    );
}

#[test]
fn unselected_policy_unreachable_broken_plugins_and_selection_errors() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Fallout4.esm", &[]),
            esp_candidate("Good.esp", &["Fallout4.esm"]),
            esm_candidate("BrokenCycle1.esm", &["BrokenCycle2.esm"]),
            esm_candidate("BrokenCycle2.esm", &["BrokenCycle1.esm"]),
            esp_candidate("BrokenMissing.esp", &["NoSuch.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let ok = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Good.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();
    assert_eq!(plan_names(&ok), vec!["Fallout4.esm", "Good.esp"]);

    let strict_sel_policy = MasterPolicy::fallout4_default()
        .with_implicit_dependencies(ImplicitDependencyPolicy::RequireExplicitSelection);
    let unsel_err = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Good.esp"]),
        &strict_sel_policy,
    )
    .unwrap_err();
    assert!(matches!(
        unsel_err.kind,
        MasterErrorKind::UnselectedMaster {
            mast_index: 0,
            ref master,
            ..
        } if master.raw_name() == "Fallout4.esm"
    ));

    let dup_sel = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Good.esp", "good.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        dup_sel.kind,
        MasterErrorKind::DuplicateSelection {
            first_index: 0,
            duplicate_index: 1,
            ..
        }
    ));

    let not_found = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["DoesNotExist.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        not_found.kind,
        MasterErrorKind::SelectedPluginNotFound { .. }
    ));

    let multi_active = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![
            SelectionEntry::active("Good.esp"),
            SelectionEntry::active("BrokenMissing.esp"),
        ]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        multi_active.kind,
        MasterErrorKind::MultipleActivePlugins { .. }
    ));
}

#[test]
fn mast_missing_nul_policy_and_optional_nul_diagnostic() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Base.esm", &[]),
            candidate_with_flags("NoNulMast.esp", 0, &[(b"Base.esm", Some(0))], None),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let strict_err = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["NoNulMast.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        strict_err.kind,
        MasterErrorKind::InvalidMasterName {
            mast_index: 0,
            reason: NameError::MissingTrailingNul,
            ..
        }
    ));

    let lenient_policy = MasterPolicy::fallout4_default()
        .with_mast_nul_policy(MastNulPolicy::AllowOptionalTrailingNul);
    let plan = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["NoNulMast.esp"]),
        &lenient_policy,
    )
    .unwrap();
    assert!(plan.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::MastMissingTrailingNul { mast_index: 0, .. }
    )));
    assert_eq!(
        plan.ordered_plugins[1].masters[0].raw_name.raw_bytes(),
        b"Base.esm"
    );

    let bad_policy =
        MasterPolicy::fallout4_default().with_name_policy(NamePolicyVersion::ExactAsciiV1);
    let mismatch = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["NoNulMast.esp"]),
        &bad_policy,
    )
    .unwrap_err();
    assert!(matches!(
        mismatch.kind,
        MasterErrorKind::PolicyMismatch {
            catalog_policy: NamePolicyVersion::AsciiCaseInsensitiveV1,
            requested_policy: NamePolicyVersion::ExactAsciiV1,
        }
    ));
}

#[test]
fn independent_plugin_permutation_preserves_stable_keys_and_mast_indices() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Base.esm", &[]),
            candidate_with_flags("Mod1.esp", 0, &[(b"Base.esm\0", Some(1))], Some(10)),
            candidate_with_flags("Mod2.esp", 0, &[(b"Base.esm\0", Some(2))], Some(20)),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let policy = MasterPolicy::fallout4_default();

    let p1 = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Base.esm", "Mod1.esp", "Mod2.esp"]),
        &policy,
    )
    .unwrap();
    let p2 = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Base.esm", "Mod2.esp", "Mod1.esp"]),
        &policy,
    )
    .unwrap();

    assert_eq!(plan_names(&p1), vec!["Base.esm", "Mod1.esp", "Mod2.esp"]);
    assert_eq!(plan_names(&p2), vec!["Base.esm", "Mod2.esp", "Mod1.esp"]);

    let m1_a = p1.find_by_key(&p1.ordered_plugins[1].key).unwrap();
    let m1_b = p2.find_by_key(&p1.ordered_plugins[1].key).unwrap();
    assert_eq!(m1_a.key, m1_b.key);
    assert_eq!(m1_a.catalog_id, m1_b.catalog_id);
    assert_eq!(m1_a.revision, m1_b.revision);
    assert_eq!(m1_a.masters[0].mast_index, m1_b.masters[0].mast_index);
    assert_ne!(m1_a.plan_index, m1_b.plan_index);

    let esm_flag_check = candidate_with_flags("EsmFlagged.esp", FILE_FLAG_ESM, &[], None);
    assert!(esm_flag_check.metadata.flags.is_esm());
}

#[test]
fn deep_dependency_chain_uses_iterative_dfs_without_stack_overflow() {
    let depth: usize = 6_000;
    let names: Vec<String> = (0..depth).map(|i| format!("Chain_{:04}.esm", i)).collect();

    let mut acyclic_candidates = Vec::with_capacity(depth);
    acyclic_candidates.push(esm_candidate(&names[0], &[]));
    for i in 1..depth {
        acyclic_candidates.push(esm_candidate(&names[i], &[names[i - 1].as_str()]));
    }
    let acyclic_catalog = PluginCatalog::build(
        acyclic_candidates,
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let root_sel = PluginSelection::from_names([names[depth - 1].as_str()]);

    let default_err = resolve_standalone(
        &acyclic_catalog,
        &root_sel,
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert_eq!(
        default_err.kind,
        MasterErrorKind::RegularSlotLimitExceeded {
            count: depth,
            limit: DEFAULT_MAX_REGULAR_PLUGINS,
        }
    );

    let wide_policy = MasterPolicy::fallout4_default().with_slot_limits(SlotLimits {
        max_regular_plugins: depth,
        ..SlotLimits::fallout4_default()
    });
    let plan = resolve_standalone(&acyclic_catalog, &root_sel, &wide_policy).unwrap();
    assert_eq!(plan.len(), depth);
    assert_eq!(plan.ordered_plugins[0].key.raw_name(), names[0]);
    assert_eq!(
        plan.ordered_plugins[depth - 1].key.raw_name(),
        names[depth - 1]
    );

    let mut cyclic_candidates = Vec::with_capacity(depth);
    cyclic_candidates.push(esm_candidate(&names[0], &[names[depth - 1].as_str()]));
    for i in 1..depth {
        cyclic_candidates.push(esm_candidate(&names[i], &[names[i - 1].as_str()]));
    }
    let cyclic_catalog =
        PluginCatalog::build(cyclic_candidates, NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();

    let cycle_err = resolve_standalone(
        &cyclic_catalog,
        &root_sel,
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    match &cycle_err.kind {
        MasterErrorKind::DependencyCycle { cycle } => {
            assert_eq!(cycle.len(), depth + 1);
            assert_eq!(cycle[0].raw_name(), names[depth - 1]);
            assert_eq!(cycle[depth - 1].raw_name(), names[0]);
            assert_eq!(cycle[depth].raw_name(), names[depth - 1]);
        }
        other => panic!("expected DependencyCycle, got {:?}", other),
    }
    assert_eq!(cycle_err.dependency_path.len(), depth + 1);
    assert_eq!(cycle_err.dependency_path[0].raw_name(), names[depth - 1]);
    assert_eq!(
        cycle_err.dependency_path[depth].raw_name(),
        names[depth - 1]
    );

    let mut missing_candidates = Vec::with_capacity(depth);
    missing_candidates.push(esm_candidate(&names[0], &["GhostLeaf.esm"]));
    for i in 1..depth {
        missing_candidates.push(esm_candidate(&names[i], &[names[i - 1].as_str()]));
    }
    let missing_catalog = PluginCatalog::build(
        missing_candidates,
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let missing_err = resolve_standalone(
        &missing_catalog,
        &root_sel,
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        missing_err.kind,
        MasterErrorKind::MissingMaster {
            mast_index: 0,
            ref master_raw,
            ..
        } if master_raw == b"GhostLeaf.esm\0"
    ));
    assert_eq!(missing_err.dependency_path.len(), depth);
    assert_eq!(missing_err.dependency_path[0].raw_name(), names[depth - 1]);
    assert_eq!(missing_err.dependency_path[depth - 1].raw_name(), names[0]);
}
