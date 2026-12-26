use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::{CatalogLookup, CatalogPluginId, PluginCatalog};
use crate::error::{MasterError, MasterErrorKind};
use crate::identity::{
    parse_master_key, parse_plugin_key, PluginExtension, PluginKey, RawMasterName,
};
use crate::metadata::{MasterDataMeta, PluginHeaderFlags};
use crate::plan::{
    PlanDiagnostic, PluginSelection, PluginSlotClass, SelectionOrigin, SlotCountSummary,
};
use crate::policy::{ImplicitDependencyPolicy, MasterPolicy};

pub(crate) struct ClosureEdge {
    pub(crate) mast_index: usize,
    pub(crate) target_closure_idx: usize,
    pub(crate) target_catalog_id: CatalogPluginId,
    pub(crate) raw_name: RawMasterName,
    pub(crate) data: Option<MasterDataMeta>,
}

pub(crate) struct ClosureNode {
    pub(crate) catalog_id: CatalogPluginId,
    pub(crate) selection_origin: SelectionOrigin,
    pub(crate) discovered_from: Option<usize>,
    pub(crate) is_base_master: bool,
    pub(crate) is_effective_master: bool,
    pub(crate) slot_class: PluginSlotClass,
    pub(crate) edges: Vec<ClosureEdge>,
}

pub(crate) struct ValidatedClosure {
    pub(crate) nodes: Vec<ClosureNode>,
    pub(crate) catalog_to_closure: Vec<Option<usize>>,
    pub(crate) active_closure_idx: Option<usize>,
    pub(crate) slot_counts: SlotCountSummary,
    pub(crate) diagnostics: Vec<PlanDiagnostic>,
}

impl ValidatedClosure {
    pub(crate) fn path_to_node(&self, catalog: &PluginCatalog, mut idx: usize) -> Vec<PluginKey> {
        let mut rev = Vec::new();
        loop {
            rev.push(catalog.get(self.nodes[idx].catalog_id).key.clone());
            match self.nodes[idx].discovered_from {
                Some(parent) => idx = parent,
                None => break,
            }
        }
        rev.reverse();
        rev
    }
}

fn is_inherent_master(flags: PluginHeaderFlags, ext: PluginExtension) -> bool {
    flags.is_esm() || matches!(ext, PluginExtension::Esm | PluginExtension::Esl)
}

fn classify_slot_class(flags: PluginHeaderFlags, ext: PluginExtension) -> PluginSlotClass {
    if flags.is_esl() || ext == PluginExtension::Esl {
        PluginSlotClass::Light
    } else {
        PluginSlotClass::Regular
    }
}

fn has_extension_flag_mismatch(flags: PluginHeaderFlags, ext: PluginExtension) -> bool {
    match ext {
        PluginExtension::Esm => !flags.is_esm(),
        PluginExtension::Esl => !flags.is_esl(),
        PluginExtension::Esp => flags.is_esm(),
        PluginExtension::Other => false,
    }
}

fn stack_to_keys(
    catalog: &PluginCatalog,
    nodes: &[ClosureNode],
    stack: &[usize],
) -> Vec<PluginKey> {
    stack
        .iter()
        .map(|&idx| catalog.get(nodes[idx].catalog_id).key.clone())
        .collect()
}

struct DfsContext<'a> {
    catalog: &'a PluginCatalog,
    policy: &'a MasterPolicy,
    base_masters_folded: &'a BTreeSet<String>,
    nodes: Vec<ClosureNode>,
    catalog_to_closure: Vec<Option<usize>>,
    visit_state: Vec<u8>,
    stack: Vec<usize>,
    diagnostics: Vec<PlanDiagnostic>,
}

impl<'a> DfsContext<'a> {
    fn ensure_implicit_node(&mut self, cat_id: CatalogPluginId, parent_idx: usize) -> usize {
        if let Some(existing) = self.catalog_to_closure[cat_id.0] {
            return existing;
        }
        let plugin = self.catalog.get(cat_id);
        let folded = plugin.key.ascii_folded();
        let is_base = self.base_masters_folded.contains(folded.as_ref());
        let inherent_master = is_inherent_master(plugin.metadata.flags, plugin.key.extension());
        let slot_class = classify_slot_class(plugin.metadata.flags, plugin.key.extension());
        let idx = self.nodes.len();
        self.nodes.push(ClosureNode {
            catalog_id: cat_id,
            selection_origin: SelectionOrigin::ImplicitDependency,
            discovered_from: Some(parent_idx),
            is_base_master: is_base,
            is_effective_master: inherent_master,
            slot_class,
            edges: Vec::new(),
        });
        self.catalog_to_closure[cat_id.0] = Some(idx);
        self.visit_state.push(0);
        idx
    }

    fn visit(&mut self, node_idx: usize) -> Result<(), MasterError> {
        if self.visit_state[node_idx] == 2 {
            return Ok(());
        }
        self.visit_state[node_idx] = 1;
        self.stack.push(node_idx);

        let cat_id = self.nodes[node_idx].catalog_id;
        let plugin = self.catalog.get(cat_id);
        let masters = &plugin.metadata.masters;

        if masters.len() > self.policy.slot_limits.max_masters_per_plugin {
            let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
            return Err(MasterError::with_path(
                MasterErrorKind::MasterListLimitExceeded {
                    plugin: plugin.key.clone(),
                    master_count: masters.len(),
                    limit: self.policy.slot_limits.max_masters_per_plugin,
                },
                path,
            ));
        }

        let mut seen_masters: BTreeMap<CatalogPluginId, usize> = BTreeMap::new();
        let mut resolved_edges = Vec::with_capacity(masters.len());

        for mast in masters {
            let (master_key, missing_nul) = parse_master_key(
                &mast.raw_name,
                self.policy.name_policy,
                self.policy.mast_nul_policy,
            )
            .map_err(|reason| {
                let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                MasterError::with_path(
                    MasterErrorKind::InvalidMasterName {
                        plugin: plugin.key.clone(),
                        mast_index: mast.mast_index,
                        raw_bytes: mast.raw_name.raw_bytes().to_vec(),
                        reason,
                    },
                    path,
                )
            })?;

            if missing_nul {
                self.diagnostics
                    .push(PlanDiagnostic::MastMissingTrailingNul {
                        plugin: plugin.key.clone(),
                        mast_index: mast.mast_index,
                    });
            }

            let target_cat_id = match self.catalog.lookup_key(&master_key) {
                CatalogLookup::ExactMatch(id) => id,
                CatalogLookup::CaseFoldedMatch { id, catalog_raw } => {
                    self.diagnostics.push(PlanDiagnostic::MastCaseDifference {
                        plugin: plugin.key.clone(),
                        mast_index: mast.mast_index,
                        mast_raw: master_key.raw_name().to_owned(),
                        catalog_raw,
                    });
                    id
                }
                CatalogLookup::CaseMismatch { catalog_raw } => {
                    let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                    return Err(MasterError::with_path(
                        MasterErrorKind::MasterCaseMismatch {
                            plugin: plugin.key.clone(),
                            mast_index: mast.mast_index,
                            master_raw: master_key.raw_name().to_owned(),
                            catalog_raw,
                        },
                        path,
                    ));
                }
                CatalogLookup::NotFound => {
                    let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                    return Err(MasterError::with_path(
                        MasterErrorKind::MissingMaster {
                            plugin: plugin.key.clone(),
                            mast_index: mast.mast_index,
                            master_raw: mast.raw_name.raw_bytes().to_vec(),
                        },
                        path,
                    ));
                }
            };

            if target_cat_id == cat_id {
                let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                return Err(MasterError::with_path(
                    MasterErrorKind::SelfDependency {
                        plugin: plugin.key.clone(),
                        mast_index: mast.mast_index,
                    },
                    path,
                ));
            }

            if let Some(&first_mast_index) = seen_masters.get(&target_cat_id) {
                let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                return Err(MasterError::with_path(
                    MasterErrorKind::DuplicateMaster {
                        plugin: plugin.key.clone(),
                        master: self.catalog.get(target_cat_id).key.clone(),
                        first_mast_index,
                        duplicate_mast_index: mast.mast_index,
                    },
                    path,
                ));
            }
            seen_masters.insert(target_cat_id, mast.mast_index);

            let target_plugin = self.catalog.get(target_cat_id);
            let target_in_explicit = self.catalog_to_closure[target_cat_id.0].is_some_and(|idx| {
                matches!(
                    self.nodes[idx].selection_origin,
                    SelectionOrigin::Explicit { .. }
                )
            });

            if self.policy.implicit_dependencies
                == ImplicitDependencyPolicy::RequireExplicitSelection
                && !target_in_explicit
            {
                let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                return Err(MasterError::with_path(
                    MasterErrorKind::UnselectedMaster {
                        plugin: plugin.key.clone(),
                        mast_index: mast.mast_index,
                        master: target_plugin.key.clone(),
                    },
                    path,
                ));
            }

            let target_idx = self.ensure_implicit_node(target_cat_id, node_idx);

            if !self.nodes[target_idx].is_effective_master {
                if !self.policy.allow_master_esp {
                    let path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                    return Err(MasterError::with_path(
                        MasterErrorKind::NonMasterDependency {
                            plugin: plugin.key.clone(),
                            mast_index: mast.mast_index,
                            master: target_plugin.key.clone(),
                        },
                        path,
                    ));
                }
                self.nodes[target_idx].is_effective_master = true;
                self.diagnostics
                    .push(PlanDiagnostic::NonMasterPromotedByPolicy {
                        plugin: plugin.key.clone(),
                        mast_index: mast.mast_index,
                        master: target_plugin.key.clone(),
                    });
            }

            resolved_edges.push(ClosureEdge {
                mast_index: mast.mast_index,
                target_closure_idx: target_idx,
                target_catalog_id: target_cat_id,
                raw_name: mast.raw_name.clone(),
                data: mast.data,
            });

            match self.visit_state[target_idx] {
                1 => {
                    let cycle_start = self
                        .stack
                        .iter()
                        .position(|&s| s == target_idx)
                        .unwrap_or(0);
                    let mut path = stack_to_keys(self.catalog, &self.nodes, &self.stack);
                    path.push(target_plugin.key.clone());
                    let mut cycle =
                        stack_to_keys(self.catalog, &self.nodes, &self.stack[cycle_start..]);
                    cycle.push(target_plugin.key.clone());
                    return Err(MasterError::with_path(
                        MasterErrorKind::DependencyCycle { cycle },
                        path,
                    ));
                }
                0 => {
                    self.visit(target_idx)?;
                }
                _ => {}
            }
        }

        self.nodes[node_idx].edges = resolved_edges;
        self.stack.pop();
        self.visit_state[node_idx] = 2;
        Ok(())
    }
}

fn validate_active_and_slots(
    catalog: &PluginCatalog,
    policy: &MasterPolicy,
    nodes: &mut [ClosureNode],
    active_closure_idx: Option<usize>,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Result<SlotCountSummary, MasterError> {
    if let Some(act_idx) = active_closure_idx {
        let act_plugin = catalog.get(nodes[act_idx].catalog_id);
        if nodes[act_idx].is_base_master {
            return Err(MasterError::with_path(
                MasterErrorKind::BaseMasterCannotBeActive {
                    plugin: act_plugin.key.clone(),
                },
                vec![act_plugin.key.clone()],
            ));
        }

        let inherent_master =
            is_inherent_master(act_plugin.metadata.flags, act_plugin.key.extension());
        if inherent_master {
            if !policy.allow_save_esm {
                return Err(MasterError::with_path(
                    MasterErrorKind::ActiveEsmDisallowed {
                        plugin: act_plugin.key.clone(),
                    },
                    vec![act_plugin.key.clone()],
                ));
            }
            nodes[act_idx].is_effective_master = false;
            diagnostics.push(PlanDiagnostic::ActiveEsmAllowedByPolicy {
                plugin: act_plugin.key.clone(),
            });
        }

        if !policy.allow_active_with_dependents {
            for node in nodes.iter() {
                for edge in &node.edges {
                    if edge.target_closure_idx == act_idx {
                        let dep_key = catalog.get(node.catalog_id).key.clone();
                        return Err(MasterError::with_path(
                            MasterErrorKind::ActivePluginDependedUpon {
                                active: act_plugin.key.clone(),
                                dependent: dep_key.clone(),
                                mast_index: edge.mast_index,
                            },
                            vec![dep_key, act_plugin.key.clone()],
                        ));
                    }
                }
            }
        }
    }

    let mut regular_count: usize = 0;
    let mut light_count: usize = 0;
    for node in nodes.iter() {
        let plugin = catalog.get(node.catalog_id);
        if plugin.metadata.flags.is_hybrid_esm_esl() {
            diagnostics.push(PlanDiagnostic::HybridEsmEsl {
                plugin: plugin.key.clone(),
            });
        }
        if has_extension_flag_mismatch(plugin.metadata.flags, plugin.key.extension()) {
            diagnostics.push(PlanDiagnostic::ExtensionFlagMismatch {
                plugin: plugin.key.clone(),
                extension: plugin.key.extension(),
                flags: plugin.metadata.flags,
            });
        }
        match node.slot_class {
            PluginSlotClass::Regular => regular_count += 1,
            PluginSlotClass::Light => light_count += 1,
        }
    }

    if regular_count > policy.slot_limits.max_regular_plugins {
        return Err(MasterError::new(
            MasterErrorKind::RegularSlotLimitExceeded {
                count: regular_count,
                limit: policy.slot_limits.max_regular_plugins,
            },
        ));
    }
    if light_count > policy.slot_limits.max_light_plugins {
        return Err(MasterError::new(MasterErrorKind::LightSlotLimitExceeded {
            count: light_count,
            limit: policy.slot_limits.max_light_plugins,
        }));
    }

    Ok(SlotCountSummary {
        regular_count,
        light_count,
        total_count: nodes.len(),
    })
}

pub(crate) fn build_validated_closure(
    catalog: &PluginCatalog,
    selection: &PluginSelection,
    policy: &MasterPolicy,
) -> Result<ValidatedClosure, MasterError> {
    if catalog.policy() != policy.name_policy {
        return Err(MasterError::new(MasterErrorKind::PolicyMismatch {
            catalog_policy: catalog.policy(),
            requested_policy: policy.name_policy,
        }));
    }

    let mut base_masters_folded = BTreeSet::new();
    for entry in &policy.base_masters {
        let key = parse_plugin_key(entry.as_bytes(), policy.name_policy).map_err(|reason| {
            MasterError::new(MasterErrorKind::InvalidBaseMasterPolicyEntry {
                entry: entry.clone(),
                reason,
            })
        })?;
        base_masters_folded.insert(key.ascii_folded().into_owned());
    }

    let mut nodes: Vec<ClosureNode> = Vec::with_capacity(selection.entries.len());
    let mut catalog_to_closure: Vec<Option<usize>> = vec![None; catalog.len()];
    let mut diagnostics = Vec::new();
    let mut active_closure_idx: Option<usize> = None;

    for (input_index, entry) in selection.entries.iter().enumerate() {
        let parsed = parse_plugin_key(&entry.raw_name, policy.name_policy).map_err(|reason| {
            MasterError::new(MasterErrorKind::InvalidPluginName {
                raw_bytes: entry.raw_name.clone(),
                reason,
            })
        })?;

        let cat_id = match catalog.lookup_key(&parsed) {
            CatalogLookup::ExactMatch(id) => id,
            CatalogLookup::CaseFoldedMatch { id, catalog_raw } => {
                diagnostics.push(PlanDiagnostic::SelectionCaseDifference {
                    input_index,
                    selected_raw: parsed.raw_name().to_owned(),
                    catalog_raw,
                });
                id
            }
            CatalogLookup::CaseMismatch { catalog_raw } => {
                return Err(MasterError::new(MasterErrorKind::SelectedCaseMismatch {
                    raw_name: parsed.raw_name().to_owned(),
                    catalog_raw,
                }));
            }
            CatalogLookup::NotFound => {
                return Err(MasterError::new(MasterErrorKind::SelectedPluginNotFound {
                    raw_name: entry.raw_name.clone(),
                }));
            }
        };

        if let Some(existing_idx) = catalog_to_closure[cat_id.0] {
            let first_index = match nodes[existing_idx].selection_origin {
                SelectionOrigin::Explicit { input_index } => input_index,
                SelectionOrigin::ImplicitDependency => 0,
            };
            return Err(MasterError::new(MasterErrorKind::DuplicateSelection {
                key: catalog.get(cat_id).key.clone(),
                first_index,
                duplicate_index: input_index,
            }));
        }

        let plugin = catalog.get(cat_id);
        let folded = plugin.key.ascii_folded();
        let is_base = base_masters_folded.contains(folded.as_ref());
        let inherent_master = is_inherent_master(plugin.metadata.flags, plugin.key.extension());
        let slot_class = classify_slot_class(plugin.metadata.flags, plugin.key.extension());

        let node_idx = nodes.len();
        if entry.is_active {
            if let Some(prev_idx) = active_closure_idx {
                return Err(MasterError::new(MasterErrorKind::MultipleActivePlugins {
                    first: catalog.get(nodes[prev_idx].catalog_id).key.clone(),
                    second: plugin.key.clone(),
                }));
            }
            active_closure_idx = Some(node_idx);
        }

        nodes.push(ClosureNode {
            catalog_id: cat_id,
            selection_origin: SelectionOrigin::Explicit { input_index },
            discovered_from: None,
            is_base_master: is_base,
            is_effective_master: inherent_master,
            slot_class,
            edges: Vec::new(),
        });
        catalog_to_closure[cat_id.0] = Some(node_idx);
    }

    let explicit_count = nodes.len();
    let mut ctx = DfsContext {
        catalog,
        policy,
        base_masters_folded: &base_masters_folded,
        visit_state: vec![0; explicit_count],
        nodes,
        catalog_to_closure,
        stack: Vec::new(),
        diagnostics,
    };

    for root_idx in 0..explicit_count {
        ctx.visit(root_idx)?;
    }

    let mut nodes = ctx.nodes;
    let catalog_to_closure = ctx.catalog_to_closure;
    let mut diagnostics = ctx.diagnostics;
    let slot_counts = validate_active_and_slots(
        catalog,
        policy,
        &mut nodes,
        active_closure_idx,
        &mut diagnostics,
    )?;

    Ok(ValidatedClosure {
        nodes,
        catalog_to_closure,
        active_closure_idx,
        slot_counts,
        diagnostics,
    })
}
