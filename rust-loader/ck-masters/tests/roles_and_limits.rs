mod common;

use ck_format::{FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_masters::{
    resolve_standalone, MasterErrorKind, MasterPolicy, NamePolicyVersion, PlanDiagnostic,
    PluginCatalog, PluginExtension, PluginSelection, PluginSlotClass, SelectionEntry, SlotLimits,
    DEFAULT_MAX_LIGHT_PLUGINS, DEFAULT_MAX_MASTERS_PER_PLUGIN, DEFAULT_MAX_REGULAR_PLUGINS,
};

use common::{candidate_with_flags, esl_esp_candidate, esm_candidate, esp_candidate};

#[test]
fn zero_active_and_one_active_including_esl_esp() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Fallout4.esm", &[]),
            esl_esp_candidate("SmallPatch.esp", &["Fallout4.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let policy = MasterPolicy::fallout4_default();

    let zero_active = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Fallout4.esm", "SmallPatch.esp"]),
        &policy,
    )
    .unwrap();
    assert!(zero_active.active_plugin.is_none());
    assert!(zero_active.active_plan_index.is_none());
    assert!(zero_active.ordered_plugins[0].role.is_base_master);
    assert!(zero_active.ordered_plugins[0].role.is_effective_master);
    assert_eq!(
        zero_active.ordered_plugins[0].role.slot_class,
        PluginSlotClass::Regular
    );
    assert!(!zero_active.ordered_plugins[1].role.is_effective_master);
    assert_eq!(
        zero_active.ordered_plugins[1].role.slot_class,
        PluginSlotClass::Light
    );
    assert_eq!(zero_active.slot_counts.regular_count, 1);
    assert_eq!(zero_active.slot_counts.light_count, 1);

    let one_active = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("SmallPatch.esp")]),
        &policy,
    )
    .unwrap();
    assert_eq!(
        one_active.active_plugin.as_ref().map(|k| k.raw_name()),
        Some("SmallPatch.esp")
    );
    assert_eq!(one_active.active_plan_index, Some(1));
    assert!(one_active.ordered_plugins[1].role.is_active);
    assert!(!one_active.ordered_plugins[1].role.is_effective_master);
    assert!(!one_active
        .diagnostics
        .iter()
        .any(|d| matches!(d, PlanDiagnostic::ExtensionFlagMismatch { .. })));
}

#[test]
fn base_master_and_allow_save_esm_rules() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Fallout4.esm", &[]),
            esm_candidate("CustomMaster.esm", &["Fallout4.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let base_default_err = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("fallout4.esm")]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        base_default_err.kind,
        MasterErrorKind::BaseMasterCannotBeActive { .. }
    ));

    let save_esm_policy = MasterPolicy::fallout4_default().with_allow_save_esm(true);
    let base_still_err = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("Fallout4.esm")]),
        &save_esm_policy,
    )
    .unwrap_err();
    assert!(matches!(
        base_still_err.kind,
        MasterErrorKind::BaseMasterCannotBeActive { .. }
    ));

    let custom_disallowed = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("CustomMaster.esm")]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        custom_disallowed.kind,
        MasterErrorKind::ActiveEsmDisallowed { .. }
    ));

    let custom_allowed = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("CustomMaster.esm")]),
        &save_esm_policy,
    )
    .unwrap();
    let active = &custom_allowed.ordered_plugins[1];
    assert!(active.role.is_active);
    assert!(!active.role.is_effective_master);
    assert!(active.header_flags.is_esm());
    assert!(custom_allowed.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::ActiveEsmAllowedByPolicy { plugin } if plugin.raw_name() == "CustomMaster.esm"
    )));
}

#[test]
fn non_master_dependency_and_active_dependents_rules() {
    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Fallout4.esm", &[]),
            esp_candidate("Helper.esp", &["Fallout4.esm"]),
            esp_candidate("Child.esp", &["Fallout4.esm", "Helper.esp"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let disallowed = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("Child.esp")]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();
    assert!(matches!(
        disallowed.kind,
        MasterErrorKind::NonMasterDependency {
            mast_index: 1,
            ref master,
            ..
        } if master.raw_name() == "Helper.esp"
    ));

    let allow_esp_master = MasterPolicy::fallout4_default().with_allow_master_esp(true);
    let promoted = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("Child.esp")]),
        &allow_esp_master,
    )
    .unwrap();
    assert!(promoted.ordered_plugins[1].role.is_effective_master);
    assert!(!promoted.ordered_plugins[1].header_flags.is_esm());
    assert!(promoted.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::NonMasterPromotedByPolicy {
            mast_index: 1,
            master,
            ..
        } if master.raw_name() == "Helper.esp"
    )));

    let active_dep_err = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![
            SelectionEntry::active("Helper.esp"),
            SelectionEntry::selected("Child.esp"),
        ]),
        &allow_esp_master,
    )
    .unwrap_err();
    assert!(matches!(
        active_dep_err.kind,
        MasterErrorKind::ActivePluginDependedUpon { mast_index: 1, .. }
    ));

    let allow_both = allow_esp_master.with_allow_active_with_dependents(true);
    let ok = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![
            SelectionEntry::active("Helper.esp"),
            SelectionEntry::selected("Child.esp"),
        ]),
        &allow_both,
    )
    .unwrap();
    assert_eq!(
        ok.active_plugin.as_ref().map(|k| k.raw_name()),
        Some("Helper.esp")
    );
}

#[test]
fn hybrid_esm_esl_and_extension_flag_mismatch_diagnostics() {
    let catalog = PluginCatalog::build(
        vec![
            candidate_with_flags("Hybrid.esl", FILE_FLAG_ESM | FILE_FLAG_ESL, &[], None),
            candidate_with_flags("UnflaggedMaster.esm", 0, &[], None),
            candidate_with_flags("UnflaggedLight.esl", FILE_FLAG_ESM, &[], None),
            candidate_with_flags("MasterFlagged.esp", FILE_FLAG_ESM, &[], None),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let plan = resolve_standalone(
        &catalog,
        &PluginSelection::from_names([
            "Hybrid.esl",
            "UnflaggedMaster.esm",
            "UnflaggedLight.esl",
            "MasterFlagged.esp",
        ]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();

    assert!(plan.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::HybridEsmEsl { plugin } if plugin.raw_name() == "Hybrid.esl"
    )));
    assert!(plan.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::ExtensionFlagMismatch {
            plugin,
            extension: PluginExtension::Esm,
            ..
        } if plugin.raw_name() == "UnflaggedMaster.esm"
    )));
    assert!(plan.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::ExtensionFlagMismatch {
            plugin,
            extension: PluginExtension::Esl,
            ..
        } if plugin.raw_name() == "UnflaggedLight.esl"
    )));
    assert!(plan.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::ExtensionFlagMismatch {
            plugin,
            extension: PluginExtension::Esp,
            ..
        } if plugin.raw_name() == "MasterFlagged.esp"
    )));
    assert_eq!(plan.slot_counts.regular_count, 2);
    assert_eq!(plan.slot_counts.light_count, 2);
}

#[test]
fn regular_light_and_per_plugin_master_limit_boundaries() {
    let mut reg_candidates = Vec::with_capacity(DEFAULT_MAX_REGULAR_PLUGINS + 1);
    let mut reg_names = Vec::with_capacity(DEFAULT_MAX_REGULAR_PLUGINS + 1);
    for i in 0..=DEFAULT_MAX_REGULAR_PLUGINS {
        let name = format!("Reg_{:03}.esm", i);
        reg_candidates.push(esm_candidate(&name, &[]));
        reg_names.push(name);
    }
    let reg_catalog =
        PluginCatalog::build(reg_candidates, NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let policy = MasterPolicy::fallout4_default();

    let reg_ok = resolve_standalone(
        &reg_catalog,
        &PluginSelection::from_names(reg_names[..DEFAULT_MAX_REGULAR_PLUGINS].iter().cloned()),
        &policy,
    )
    .unwrap();
    assert_eq!(
        reg_ok.slot_counts.regular_count,
        DEFAULT_MAX_REGULAR_PLUGINS
    );
    assert_eq!(reg_ok.slot_counts.light_count, 0);

    let reg_over = resolve_standalone(
        &reg_catalog,
        &PluginSelection::from_names(reg_names.iter().cloned()),
        &policy,
    )
    .unwrap_err();
    assert_eq!(
        reg_over.kind,
        MasterErrorKind::RegularSlotLimitExceeded {
            count: DEFAULT_MAX_REGULAR_PLUGINS + 1,
            limit: DEFAULT_MAX_REGULAR_PLUGINS,
        }
    );

    let mut light_candidates = Vec::with_capacity(DEFAULT_MAX_LIGHT_PLUGINS + 2);
    let mut light_names = Vec::with_capacity(DEFAULT_MAX_LIGHT_PLUGINS + 1);
    light_candidates.push(esm_candidate("Base.esm", &[]));
    for i in 0..=DEFAULT_MAX_LIGHT_PLUGINS {
        let name = format!("Light_{:04}.esp", i);
        light_candidates.push(esl_esp_candidate(&name, &["Base.esm"]));
        light_names.push(name);
    }
    let light_catalog =
        PluginCatalog::build(light_candidates, NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();

    let light_ok = resolve_standalone(
        &light_catalog,
        &PluginSelection::from_names(light_names[..DEFAULT_MAX_LIGHT_PLUGINS].iter().cloned()),
        &policy,
    )
    .unwrap();
    assert_eq!(light_ok.slot_counts.regular_count, 1);
    assert_eq!(light_ok.slot_counts.light_count, DEFAULT_MAX_LIGHT_PLUGINS);

    let light_over = resolve_standalone(
        &light_catalog,
        &PluginSelection::from_names(light_names.iter().cloned()),
        &policy,
    )
    .unwrap_err();
    assert_eq!(
        light_over.kind,
        MasterErrorKind::LightSlotLimitExceeded {
            count: DEFAULT_MAX_LIGHT_PLUGINS + 1,
            limit: DEFAULT_MAX_LIGHT_PLUGINS,
        }
    );

    let mut mast_candidates = Vec::with_capacity(DEFAULT_MAX_MASTERS_PER_PLUGIN + 3);
    let mut master_names = Vec::with_capacity(DEFAULT_MAX_MASTERS_PER_PLUGIN + 1);
    for i in 0..=DEFAULT_MAX_MASTERS_PER_PLUGIN {
        let name = format!("M_{:03}.esm", i);
        mast_candidates.push(esm_candidate(&name, &[]));
        master_names.push(name);
    }
    let refs_ok: Vec<&str> = master_names[..DEFAULT_MAX_MASTERS_PER_PLUGIN]
        .iter()
        .map(String::as_str)
        .collect();
    let refs_over: Vec<&str> = master_names.iter().map(String::as_str).collect();
    mast_candidates.push(esp_candidate("AtLimit.esp", &refs_ok));
    mast_candidates.push(esp_candidate("OverLimit.esp", &refs_over));

    let mast_catalog =
        PluginCatalog::build(mast_candidates, NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let mast_ok = resolve_standalone(
        &mast_catalog,
        &PluginSelection::new(vec![SelectionEntry::active("AtLimit.esp")]),
        &policy,
    )
    .unwrap();
    assert_eq!(
        mast_ok.ordered_plugins.last().unwrap().masters.len(),
        DEFAULT_MAX_MASTERS_PER_PLUGIN
    );

    let mast_over = resolve_standalone(
        &mast_catalog,
        &PluginSelection::new(vec![SelectionEntry::active("OverLimit.esp")]),
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        mast_over.kind,
        MasterErrorKind::MasterListLimitExceeded {
            master_count,
            limit,
            ..
        } if master_count == DEFAULT_MAX_MASTERS_PER_PLUGIN + 1 && limit == DEFAULT_MAX_MASTERS_PER_PLUGIN
    ));
    assert_eq!(mast_over.dependency_path.len(), 1);
    assert_eq!(mast_over.dependency_path[0].raw_name(), "OverLimit.esp");

    let custom_limits = MasterPolicy::fallout4_default().with_slot_limits(SlotLimits {
        max_regular_plugins: 2,
        max_light_plugins: 1,
        max_masters_per_plugin: 1,
    });
    let custom_err = resolve_standalone(
        &mast_catalog,
        &PluginSelection::new(vec![SelectionEntry::active("AtLimit.esp")]),
        &custom_limits,
    )
    .unwrap_err();
    assert!(matches!(
        custom_err.kind,
        MasterErrorKind::MasterListLimitExceeded { limit: 1, .. }
    ));
}

#[test]
fn large_rejected_mast_list_reports_full_nested_dependency_path() {
    let oversized_count: usize = 5_000;
    let fake_masters: Vec<String> = (0..oversized_count)
        .map(|i| format!("Unresolved_{:04}.esm", i))
        .collect();
    let fake_refs: Vec<&str> = fake_masters.iter().map(String::as_str).collect();

    let catalog = PluginCatalog::build(
        vec![
            esm_candidate("Overloaded.esm", &fake_refs),
            esm_candidate("Mid.esm", &["Overloaded.esm"]),
            esp_candidate("Root.esp", &["Mid.esm"]),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let err = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("Root.esp")]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();

    assert!(matches!(
        err.kind,
        MasterErrorKind::MasterListLimitExceeded {
            ref plugin,
            master_count,
            limit,
        } if plugin.raw_name() == "Overloaded.esm"
            && master_count == oversized_count
            && limit == DEFAULT_MAX_MASTERS_PER_PLUGIN
    ));
    let path: Vec<&str> = err.dependency_path.iter().map(|k| k.raw_name()).collect();
    assert_eq!(path, vec!["Root.esp", "Mid.esm", "Overloaded.esm"]);
}

#[test]
fn duplicate_master_detected_above_inline_scan_threshold() {
    let base_count: usize = 24;
    let mut candidates = Vec::with_capacity(base_count + 2);
    let mut master_names: Vec<String> = Vec::with_capacity(base_count);
    for i in 0..base_count {
        let name = format!("Wide_{:03}.esm", i);
        candidates.push(esm_candidate(&name, &[]));
        master_names.push(name);
    }

    let mut wide_mast_list: Vec<String> = master_names[..20].to_vec();
    wide_mast_list.push("wide_003.ESM".to_owned());
    wide_mast_list.extend_from_slice(&master_names[20..]);
    let wide_refs: Vec<&str> = wide_mast_list.iter().map(String::as_str).collect();

    candidates.push(esm_candidate("WideMid.esm", &wide_refs));
    candidates.push(esp_candidate("Root.esp", &["WideMid.esm"]));

    let catalog =
        PluginCatalog::build(candidates, NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();

    let err = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![SelectionEntry::active("Root.esp")]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap_err();

    assert!(matches!(
        err.kind,
        MasterErrorKind::DuplicateMaster {
            ref plugin,
            ref master,
            first_mast_index: 3,
            duplicate_mast_index: 20,
        } if plugin.raw_name() == "WideMid.esm" && master.raw_name() == "Wide_003.esm"
    ));
    let path: Vec<&str> = err.dependency_path.iter().map(|k| k.raw_name()).collect();
    assert_eq!(path, vec!["Root.esp", "WideMid.esm"]);
}
