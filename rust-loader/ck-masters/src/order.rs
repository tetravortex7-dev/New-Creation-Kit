use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::catalog::{CatalogLookup, PluginCatalog};
use crate::closure::{build_validated_closure, ValidatedClosure};
use crate::error::{MasterError, MasterErrorKind};
use crate::identity::parse_plugin_key;
use crate::plan::{
    LoadOrderPlan, OrderProvenance, PlanDiagnostic, PluginRole, PluginSelection, ResolvedMasterRef,
    ResolvedPlugin,
};
use crate::policy::MasterPolicy;

fn assemble_plan(
    catalog: &PluginCatalog,
    closure: ValidatedClosure,
    ordered_closure_indices: &[usize],
    provenance: OrderProvenance,
    extra_diagnostics: Vec<PlanDiagnostic>,
) -> LoadOrderPlan {
    let mut plan_index_of = vec![0usize; closure.nodes.len()];
    for (plan_index, &closure_idx) in ordered_closure_indices.iter().enumerate() {
        plan_index_of[closure_idx] = plan_index;
    }

    let mut ordered_plugins = Vec::with_capacity(ordered_closure_indices.len());
    for (plan_index, &closure_idx) in ordered_closure_indices.iter().enumerate() {
        let node = &closure.nodes[closure_idx];
        let cat_plugin = catalog.get(node.catalog_id);
        let is_active = closure.active_closure_idx == Some(closure_idx);

        let mut masters = Vec::with_capacity(node.edges.len());
        for edge in &node.edges {
            let target_plugin = catalog.get(edge.target_catalog_id);
            masters.push(ResolvedMasterRef {
                mast_index: edge.mast_index,
                target_key: target_plugin.key.clone(),
                target_catalog_id: edge.target_catalog_id,
                target_plan_index: plan_index_of[edge.target_closure_idx],
                raw_name: edge.raw_name.clone(),
                data: edge.data,
            });
        }

        ordered_plugins.push(ResolvedPlugin {
            plan_index,
            catalog_id: node.catalog_id,
            key: cat_plugin.key.clone(),
            revision: cat_plugin.revision,
            role: PluginRole {
                is_active,
                is_effective_master: node.is_effective_master,
                is_base_master: node.is_base_master,
                selection_origin: node.selection_origin,
                slot_class: node.slot_class,
            },
            header_flags: cat_plugin.metadata.flags,
            hedr: cat_plugin.metadata.hedr,
            masters,
        });
    }

    let active_plan_index = closure.active_closure_idx.map(|idx| plan_index_of[idx]);
    let active_plugin = active_plan_index.map(|idx| ordered_plugins[idx].key.clone());

    let mut diagnostics = closure.diagnostics;
    diagnostics.extend(extra_diagnostics);

    LoadOrderPlan {
        provenance,
        policy_name_version: catalog.policy(),
        ordered_plugins,
        active_plugin,
        active_plan_index,
        slot_counts: closure.slot_counts,
        diagnostics,
    }
}

pub fn resolve_standalone(
    catalog: &PluginCatalog,
    selection: &PluginSelection,
    policy: &MasterPolicy,
) -> Result<LoadOrderPlan, MasterError> {
    let closure = build_validated_closure(catalog, selection, policy)?;
    let n = closure.nodes.len();

    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut in_degree: Vec<usize> = vec![0; n];

    for (child_idx, node) in closure.nodes.iter().enumerate() {
        in_degree[child_idx] = node.edges.len();
        for edge in &node.edges {
            dependents[edge.target_closure_idx].push(child_idx);
        }
    }

    let mut ready: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    for (idx, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            ready.push(Reverse(idx));
        }
    }

    let mut ordered = Vec::with_capacity(n);
    let mut tie_count: usize = 0;

    while let Some(Reverse(u)) = ready.pop() {
        if !ready.is_empty() {
            tie_count += 1;
        }
        ordered.push(u);
        for &v in &dependents[u] {
            in_degree[v] -= 1;
            if in_degree[v] == 0 {
                ready.push(Reverse(v));
            }
        }
    }

    let mut extra = Vec::new();
    if tie_count > 0 {
        extra.push(PlanDiagnostic::StandaloneTieBreakUsed { tie_count });
    }

    Ok(assemble_plan(
        catalog,
        closure,
        &ordered,
        OrderProvenance::StandaloneInputOrderTies,
        extra,
    ))
}

pub fn validate_supplied_order(
    catalog: &PluginCatalog,
    selection: &PluginSelection,
    supplied_order: &[&[u8]],
    policy: &MasterPolicy,
) -> Result<LoadOrderPlan, MasterError> {
    let closure = build_validated_closure(catalog, selection, policy)?;
    let n = closure.nodes.len();

    let mut seen_pos_by_catalog: Vec<Option<usize>> = vec![None; catalog.len()];
    let mut pos_by_closure: Vec<Option<usize>> = vec![None; n];
    let mut ordered_closure = Vec::with_capacity(supplied_order.len());
    let mut extra_diagnostics = Vec::new();

    for (position, &raw_bytes) in supplied_order.iter().enumerate() {
        let parsed = parse_plugin_key(raw_bytes, policy.name_policy).map_err(|reason| {
            MasterError::new(MasterErrorKind::SuppliedOrderInvalidName {
                position,
                raw_bytes: raw_bytes.to_vec(),
                reason,
            })
        })?;

        let cat_id = match catalog.lookup_key(&parsed)? {
            CatalogLookup::ExactMatch(id) => id,
            CatalogLookup::CaseFoldedMatch { id, catalog_raw } => {
                extra_diagnostics.push(PlanDiagnostic::SuppliedOrderCaseDifference {
                    position,
                    supplied_raw: parsed.raw_name().to_owned(),
                    catalog_raw,
                });
                id
            }
            CatalogLookup::CaseMismatch { catalog_raw } => {
                return Err(MasterError::new(
                    MasterErrorKind::SuppliedOrderCaseMismatch {
                        position,
                        raw_name: parsed.raw_name().to_owned(),
                        catalog_raw,
                    },
                ));
            }
            CatalogLookup::NotFound => {
                return Err(MasterError::new(
                    MasterErrorKind::SuppliedOrderPluginNotFound {
                        position,
                        raw_name: raw_bytes.to_vec(),
                    },
                ));
            }
        };

        if let Some(first_position) = seen_pos_by_catalog[cat_id.0] {
            return Err(MasterError::new(
                MasterErrorKind::DuplicateInSuppliedOrder {
                    key: catalog.get(cat_id).key.clone(),
                    first_position,
                    duplicate_position: position,
                },
            ));
        }
        seen_pos_by_catalog[cat_id.0] = Some(position);

        let Some(closure_idx) = closure.catalog_to_closure[cat_id.0] else {
            return Err(MasterError::new(
                MasterErrorKind::SuppliedOrderUnexpectedPlugin {
                    key: catalog.get(cat_id).key.clone(),
                    position,
                },
            ));
        };

        pos_by_closure[closure_idx] = Some(position);
        ordered_closure.push(closure_idx);
    }

    for (closure_idx, pos) in pos_by_closure.iter().enumerate() {
        if pos.is_none() {
            let key = catalog
                .get(closure.nodes[closure_idx].catalog_id)
                .key
                .clone();
            let path = closure.path_to_node(catalog, closure_idx);
            return Err(MasterError::with_path(
                MasterErrorKind::SuppliedOrderMissingPlugin { key },
                path,
            ));
        }
    }

    for (plugin_position, &closure_idx) in ordered_closure.iter().enumerate() {
        let node = &closure.nodes[closure_idx];
        let plugin_key = &catalog.get(node.catalog_id).key;
        for edge in &node.edges {
            let master_position = pos_by_closure[edge.target_closure_idx].unwrap_or(usize::MAX);
            if master_position >= plugin_position {
                let master_key = catalog.get(edge.target_catalog_id).key.clone();
                return Err(MasterError::with_path(
                    MasterErrorKind::SuppliedOrderPrecedenceViolation {
                        plugin: plugin_key.clone(),
                        plugin_position,
                        master: master_key.clone(),
                        master_position,
                        mast_index: edge.mast_index,
                    },
                    vec![plugin_key.clone(), master_key],
                ));
            }
        }
    }

    Ok(assemble_plan(
        catalog,
        closure,
        &ordered_closure,
        OrderProvenance::ValidatedSuppliedCkOrder,
        extra_diagnostics,
    ))
}

pub fn validate_supplied_order_strs(
    catalog: &PluginCatalog,
    selection: &PluginSelection,
    supplied_order: &[&str],
    policy: &MasterPolicy,
) -> Result<LoadOrderPlan, MasterError> {
    let raw_slices: Vec<&[u8]> = supplied_order.iter().map(|s| s.as_bytes()).collect();
    validate_supplied_order(catalog, selection, &raw_slices, policy)
}
