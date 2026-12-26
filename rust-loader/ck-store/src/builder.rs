use std::collections::{HashMap, HashSet};
use std::mem::size_of;

use ck_fields::{
    BoundPluginContext, MaterializeBudget, RecordFactsOwned, RecordFactsView, TrustedPlanSnapshot,
};
use ck_format::{EndGroupEvent, FourCc};
use ck_keys::{
    KeyProfile, KeySession, SessionFormKey, SessionGeneration, SessionInstanceId, StableFormKey,
};
use ck_masters::{LoadOrderPlan, MastNulPolicy, NamePolicyVersion, OrderProvenance, PluginKey};

use crate::error::{HandleKind, RegistryError, RegistryErrorKind};
use crate::handle::{
    FormHandle, GroupHandle, PluginIdx, SlotTable, StoreInstanceId, UnkeyedRecordHandle,
    VersionHandle,
};
use crate::input::RecordFactsInput;
use crate::limits::{FieldRetentionPolicy, MemoryAccounting, RegistryLimits};
use crate::registry::{FormRegistry, TypeBucket};
use crate::types::{
    FormEntry, GroupNode, PluginIngestState, PluginRecord, UnkeyedRecord, VersionRecord,
};

pub(crate) struct BuilderTypeBucket {
    pub(crate) record_type: FourCc,
    pub(crate) versions: Vec<VersionHandle>,
    pub(crate) forms: Vec<FormHandle>,
    pub(crate) form_set: HashSet<FormHandle>,
}

impl BuilderTypeBucket {
    pub(crate) fn new(record_type: FourCc) -> Self {
        Self {
            record_type,
            versions: Vec::new(),
            forms: Vec::new(),
            form_set: HashSet::new(),
        }
    }

    fn into_final(self) -> TypeBucket {
        TypeBucket {
            versions: self.versions,
            forms: self.forms,
        }
    }
}

pub(crate) struct ActiveGroupEntry {
    pub(crate) handle: GroupHandle,
    pub(crate) frame: ck_fields::GroupFrame,
}

pub(crate) struct ActivePluginState {
    pub(crate) plugin_idx: PluginIdx,
    pub(crate) seen_tes4: bool,
    pub(crate) last_record_seq: u64,
    pub(crate) group_file_order: u32,
    pub(crate) group_stack: Vec<ActiveGroupEntry>,
}

pub struct FormRegistryBuilder {
    pub(crate) store_id: StoreInstanceId,
    pub(crate) session_instance_id: SessionInstanceId,
    pub(crate) session_generation: SessionGeneration,
    pub(crate) plan_snapshot_id: Option<u64>,
    pub(crate) key_profile: KeyProfile,
    pub(crate) name_policy: NamePolicyVersion,
    pub(crate) order_provenance: OrderProvenance,
    pub(crate) mast_nul_policy: MastNulPolicy,
    pub(crate) active_plugin_plan_idx: Option<PluginIdx>,
    pub(crate) limits: RegistryLimits,
    pub(crate) memory: MemoryAccounting,
    pub(crate) materialize_budget: Option<MaterializeBudget>,
    pub(crate) plugins: Vec<PluginRecord>,
    pub(crate) plugin_by_key: HashMap<PluginKey, PluginIdx>,
    pub(crate) forms: SlotTable<FormEntry>,
    pub(crate) form_order: Vec<FormHandle>,
    pub(crate) form_by_stable_key: HashMap<StableFormKey, FormHandle>,
    pub(crate) form_by_session_key: HashMap<SessionFormKey, FormHandle>,
    pub(crate) versions: SlotTable<VersionRecord>,
    pub(crate) version_order: Vec<VersionHandle>,
    pub(crate) unkeyed_records: SlotTable<UnkeyedRecord>,
    pub(crate) unkeyed_order: Vec<UnkeyedRecordHandle>,
    pub(crate) groups: SlotTable<GroupNode>,
    pub(crate) groups_in_order: Vec<GroupHandle>,
    pub(crate) child_groups_by_parent_key: HashMap<StableFormKey, Vec<GroupHandle>>,
    pub(crate) unresolved_parent_groups: Vec<GroupHandle>,
    pub(crate) type_buckets: Vec<BuilderTypeBucket>,
    pub(crate) type_index: HashMap<FourCc, usize>,
    pub(crate) edid_exact: HashMap<Box<[u8]>, Vec<VersionHandle>>,
    pub(crate) edid_ascii_ci: HashMap<Box<[u8]>, Vec<VersionHandle>>,
    pub(crate) empty_edid_versions: Vec<VersionHandle>,
    pub(crate) active_plugin: Option<ActivePluginState>,
    pub(crate) min_next_plan_index: usize,
    pub(crate) next_stream_order: u64,
    pub(crate) poisoned: bool,
}

impl FormRegistryBuilder {
    pub fn new(
        plan: &LoadOrderPlan,
        key_session: &KeySession,
        trusted: &TrustedPlanSnapshot,
        limits: RegistryLimits,
    ) -> Result<Self, RegistryError> {
        limits.validate()?;
        if plan.ordered_plugins.len() > limits.max_plugins {
            return Err(RegistryError::new(RegistryErrorKind::PluginLimitExceeded {
                count: plan.ordered_plugins.len(),
                limit: limits.max_plugins,
            }));
        }
        if key_session.generation() != trusted.session_generation() {
            return Err(RegistryError::new(
                RegistryErrorKind::SessionGenerationMismatch {
                    expected: trusted.session_generation(),
                    actual: key_session.generation(),
                },
            ));
        }
        if key_session.instance_id() != trusted.session_instance_id() {
            return Err(RegistryError::new(
                RegistryErrorKind::SessionIdentityMismatch {
                    expected: trusted.session_instance_id(),
                    actual: key_session.instance_id(),
                },
            ));
        }
        if key_session.name_policy() != plan.policy_name_version
            || key_session.name_policy() != trusted.name_policy()
            || key_session.plan_provenance() != plan.provenance
            || key_session.plan_provenance() != trusted.provenance()
            || key_session.plugin_count() != plan.ordered_plugins.len()
        {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: None,
                    reason: "LoadOrderPlan, KeySession, and TrustedPlanSnapshot metadata diverge",
                },
            ));
        }

        let mut memory =
            MemoryAccounting::new(limits.max_edid_bytes_total, limits.max_total_memory_bytes);
        let mut plugins = Vec::new();
        plugins
            .try_reserve_exact(plan.ordered_plugins.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: plan.ordered_plugins.len(),
                })
            })?;
        let mut plugin_by_key = HashMap::new();
        plugin_by_key
            .try_reserve(plan.ordered_plugins.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: plan.ordered_plugins.len(),
                })
            })?;

        let mut plan_snapshot_id: Option<u64> = None;

        for (idx_usize, resolved) in plan.ordered_plugins.iter().enumerate() {
            if resolved.plan_index != idx_usize {
                return Err(RegistryError::new(
                    RegistryErrorKind::PluginBindingMismatch {
                        plugin: Some(resolved.key.clone()),
                        reason: "LoadOrderPlan plan_index is not sequential",
                    },
                ));
            }
            let ctx = trusted.plugin_context(key_session, &resolved.key)?;
            match plan_snapshot_id {
                None => plan_snapshot_id = Some(ctx.plan_snapshot_id()),
                Some(expected) if expected != ctx.plan_snapshot_id() => {
                    return Err(RegistryError::new(
                        RegistryErrorKind::PlanSnapshotMismatch {
                            expected,
                            actual: ctx.plan_snapshot_id(),
                        },
                    ));
                }
                Some(_) => {}
            }
            let ns = ctx.resolver().plugin();
            if ns.plan_index != resolved.plan_index
                || ns.revision != resolved.revision
                || ns.hedr != resolved.hedr
                || ctx.header_flags() != resolved.header_flags
            {
                return Err(RegistryError::new(
                    RegistryErrorKind::PluginBindingMismatch {
                        plugin: Some(resolved.key.clone()),
                        reason: "TrustedPlanSnapshot entry diverges from LoadOrderPlan",
                    },
                ));
            }

            let plugin_mem = (size_of::<PluginRecord>() as u64)
                .saturating_add(resolved.key.raw_name().len() as u64)
                .saturating_add(resolved.key.canonical_name().len() as u64);
            memory.charge_total(plugin_mem)?;

            let plugin_idx = PluginIdx(idx_usize as u16);
            plugin_by_key.insert(resolved.key.clone(), plugin_idx);
            plugins.push(PluginRecord {
                idx: plugin_idx,
                plan_index: resolved.plan_index,
                key: resolved.key.clone(),
                revision: resolved.revision,
                source_identity: ctx.source_identity().clone(),
                slot: ns.slot,
                role: resolved.role,
                header_flags: resolved.header_flags,
                hedr: resolved.hedr,
                file_localized: ctx.file_localized(),
                ingest_state: PluginIngestState::NotIngested,
                tes4: None,
                root_groups: Vec::new(),
                all_groups: Vec::new(),
                versions: Vec::new(),
                unkeyed_records: Vec::new(),
            });
        }

        let active_plugin_plan_idx = match plan.active_plan_index {
            Some(idx) => {
                if idx >= plugins.len() {
                    return Err(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: None,
                            reason: "LoadOrderPlan active_plan_index out of range",
                        },
                    ));
                }
                Some(PluginIdx(idx as u16))
            }
            None => None,
        };

        let store_id = StoreInstanceId::allocate();
        let session_generation = key_session.generation();
        let materialize_budget = match limits.field_retention {
            FieldRetentionPolicy::CompactProvenSummary => None,
            FieldRetentionPolicy::RetainOwnedFields {
                materialize_budget, ..
            } => Some(materialize_budget),
        };

        Ok(Self {
            store_id,
            session_instance_id: key_session.instance_id(),
            session_generation,
            plan_snapshot_id,
            key_profile: *key_session.profile(),
            name_policy: plan.policy_name_version,
            order_provenance: plan.provenance,
            mast_nul_policy: trusted.mast_nul_policy(),
            active_plugin_plan_idx,
            limits,
            memory,
            materialize_budget,
            plugins,
            plugin_by_key,
            forms: SlotTable::new(HandleKind::Form, store_id, session_generation),
            form_order: Vec::new(),
            form_by_stable_key: HashMap::new(),
            form_by_session_key: HashMap::new(),
            versions: SlotTable::new(HandleKind::Version, store_id, session_generation),
            version_order: Vec::new(),
            unkeyed_records: SlotTable::new(
                HandleKind::UnkeyedRecord,
                store_id,
                session_generation,
            ),
            unkeyed_order: Vec::new(),
            groups: SlotTable::new(HandleKind::Group, store_id, session_generation),
            groups_in_order: Vec::new(),
            child_groups_by_parent_key: HashMap::new(),
            unresolved_parent_groups: Vec::new(),
            type_buckets: Vec::new(),
            type_index: HashMap::new(),
            edid_exact: HashMap::new(),
            edid_ascii_ci: HashMap::new(),
            empty_edid_versions: Vec::new(),
            active_plugin: None,
            min_next_plan_index: 0,
            next_stream_order: 0,
            poisoned: false,
        })
    }

    pub const fn store_id(&self) -> StoreInstanceId {
        self.store_id
    }

    pub const fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    pub const fn memory(&self) -> MemoryAccounting {
        self.memory
    }

    pub fn begin_plugin(
        &mut self,
        ctx: BoundPluginContext<'_>,
    ) -> Result<PluginIdx, RegistryError> {
        let res = self.begin_plugin_inner(ctx);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn push_begin_group(
        &mut self,
        ctx: BoundPluginContext<'_>,
        frame: &ck_fields::GroupFrame,
    ) -> Result<GroupHandle, RegistryError> {
        let res = self.push_begin_group_inner(ctx, frame);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn push_end_group(
        &mut self,
        ctx: BoundPluginContext<'_>,
        event: EndGroupEvent,
    ) -> Result<GroupHandle, RegistryError> {
        let res = self.push_end_group_inner(ctx, event);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn push_record_view(
        &mut self,
        ctx: BoundPluginContext<'_>,
        facts: &RecordFactsView<'_>,
        file_event_index: u64,
    ) -> Result<(), RegistryError> {
        let res = self.push_record_inner(ctx, RecordFactsInput::View(facts), file_event_index);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn push_record_owned(
        &mut self,
        ctx: BoundPluginContext<'_>,
        facts: RecordFactsOwned,
        file_event_index: u64,
    ) -> Result<(), RegistryError> {
        let res = self.push_record_inner(ctx, RecordFactsInput::Owned(facts), file_event_index);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn finish_plugin(&mut self, ctx: BoundPluginContext<'_>) -> Result<(), RegistryError> {
        let res = self.finish_plugin_inner(ctx);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn build(mut self) -> Result<FormRegistry, RegistryError> {
        if self.poisoned {
            return Err(RegistryError::new(RegistryErrorKind::BuilderPoisoned));
        }
        if let Some(active) = &self.active_plugin {
            let plugin = self.plugins[active.plugin_idx.as_usize()].key.clone();
            return Err(RegistryError::new(
                RegistryErrorKind::ActivePluginNotFinished { plugin },
            ));
        }

        let mut form_order_by_stable_key = self.form_order.clone();
        form_order_by_stable_key.sort_by(|a, b| {
            let fa = self.forms.get(a.into_raw()).expect("valid form handle");
            let fb = self.forms.get(b.into_raw()).expect("valid form handle");
            fa.stable_key.cmp(&fb.stable_key)
        });

        self.type_buckets.sort_by_key(|b| b.record_type.0);
        let mut final_buckets = Vec::with_capacity(self.type_buckets.len());
        let mut type_index = HashMap::with_capacity(self.type_buckets.len());
        let mut types_in_order = Vec::with_capacity(self.type_buckets.len());
        for (idx, bucket) in self.type_buckets.into_iter().enumerate() {
            type_index.insert(bucket.record_type, idx);
            types_in_order.push(bucket.record_type);
            final_buckets.push(bucket.into_final());
        }

        let mut edid_exact_keys_sorted: Vec<Box<[u8]>> = self.edid_exact.keys().cloned().collect();
        edid_exact_keys_sorted.sort();

        let mut parent_keys_with_child_groups: Vec<StableFormKey> =
            self.child_groups_by_parent_key.keys().cloned().collect();
        parent_keys_with_child_groups.sort();

        let mut orphan_parent_groups = Vec::new();
        for &gh in &self.groups_in_order {
            let node = self.groups.get(gh.into_raw()).expect("valid group handle");
            if let Some(target) = &node.parent_target {
                if let Some(parent_key) = target.stable_key() {
                    if !self.form_by_stable_key.contains_key(parent_key) {
                        orphan_parent_groups.push(gh);
                    }
                }
            }
        }

        Ok(FormRegistry::from_parts(
            self.store_id,
            self.session_instance_id,
            self.session_generation,
            self.plan_snapshot_id,
            self.key_profile,
            self.name_policy,
            self.order_provenance,
            self.mast_nul_policy,
            self.active_plugin_plan_idx,
            self.limits,
            self.memory,
            self.plugins,
            self.plugin_by_key,
            self.forms,
            self.form_order,
            form_order_by_stable_key,
            self.form_by_stable_key,
            self.form_by_session_key,
            self.versions,
            self.version_order,
            self.unkeyed_records,
            self.unkeyed_order,
            self.groups,
            self.groups_in_order,
            self.child_groups_by_parent_key,
            parent_keys_with_child_groups,
            orphan_parent_groups,
            self.unresolved_parent_groups,
            final_buckets,
            type_index,
            types_in_order,
            self.edid_exact,
            self.edid_ascii_ci,
            edid_exact_keys_sorted,
            self.empty_edid_versions,
        ))
    }

    pub(crate) fn verify_context(
        &self,
        ctx: BoundPluginContext<'_>,
    ) -> Result<PluginIdx, RegistryError> {
        if self.poisoned {
            return Err(RegistryError::new(RegistryErrorKind::BuilderPoisoned));
        }
        let actual_gen = ctx.resolver().session().generation();
        if actual_gen != self.session_generation {
            return Err(RegistryError::new(
                RegistryErrorKind::SessionGenerationMismatch {
                    expected: self.session_generation,
                    actual: actual_gen,
                },
            ));
        }
        if ctx.session_instance_id() != self.session_instance_id {
            return Err(RegistryError::new(
                RegistryErrorKind::SessionIdentityMismatch {
                    expected: self.session_instance_id,
                    actual: ctx.session_instance_id(),
                },
            ));
        }
        if let Some(expected_snap) = self.plan_snapshot_id {
            if ctx.plan_snapshot_id() != expected_snap {
                return Err(RegistryError::new(
                    RegistryErrorKind::PlanSnapshotMismatch {
                        expected: expected_snap,
                        actual: ctx.plan_snapshot_id(),
                    },
                ));
            }
        }
        let Some(&plugin_idx) = self.plugin_by_key.get(ctx.plugin_key()) else {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: Some(ctx.plugin_key().clone()),
                    reason: "plugin key is not part of registry load order plan",
                },
            ));
        };
        let plugin = &self.plugins[plugin_idx.as_usize()];
        if plugin.source_identity != *ctx.source_identity() {
            return Err(RegistryError::new(
                RegistryErrorKind::SourceIdentityMismatch {
                    plugin: plugin.key.clone(),
                },
            ));
        }
        if plugin.slot != ctx.resolver().plugin().slot
            || plugin.plan_index != ctx.resolver().plugin().plan_index
        {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: Some(plugin.key.clone()),
                    reason: "plugin slot or plan_index does not match registry plan",
                },
            ));
        }
        Ok(plugin_idx)
    }

    pub(crate) fn require_active_plugin(
        &self,
        plugin_idx: PluginIdx,
    ) -> Result<&ActivePluginState, RegistryError> {
        let Some(active) = &self.active_plugin else {
            return Err(RegistryError::new(RegistryErrorKind::NoActivePlugin));
        };
        if active.plugin_idx != plugin_idx {
            return Err(RegistryError::new(
                RegistryErrorKind::ActivePluginMismatch {
                    expected: self.plugins[active.plugin_idx.as_usize()].key.clone(),
                    actual: self.plugins[plugin_idx.as_usize()].key.clone(),
                },
            ));
        }
        Ok(active)
    }

    fn begin_plugin_inner(
        &mut self,
        ctx: BoundPluginContext<'_>,
    ) -> Result<PluginIdx, RegistryError> {
        let plugin_idx = self.verify_context(ctx)?;
        if let Some(active) = &self.active_plugin {
            return Err(RegistryError::new(RegistryErrorKind::PluginAlreadyActive {
                active_plugin: self.plugins[active.plugin_idx.as_usize()].key.clone(),
                requested_plugin: self.plugins[plugin_idx.as_usize()].key.clone(),
            }));
        }
        let plugin = &self.plugins[plugin_idx.as_usize()];
        if plugin.ingest_state != PluginIngestState::NotIngested {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginAlreadyIngested {
                    plugin: plugin.key.clone(),
                },
            ));
        }
        if plugin.plan_index < self.min_next_plan_index {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginOrderViolation {
                    expected_min_plan_index: self.min_next_plan_index,
                    actual_plan_index: plugin.plan_index,
                },
            ));
        }
        self.plugins[plugin_idx.as_usize()].ingest_state = PluginIngestState::InProgress;
        self.active_plugin = Some(ActivePluginState {
            plugin_idx,
            seen_tes4: false,
            last_record_seq: 0,
            group_file_order: 0,
            group_stack: Vec::new(),
        });
        Ok(plugin_idx)
    }

    fn finish_plugin_inner(&mut self, ctx: BoundPluginContext<'_>) -> Result<(), RegistryError> {
        let plugin_idx = self.verify_context(ctx)?;
        let active = self.require_active_plugin(plugin_idx)?;
        let plugin_key = self.plugins[plugin_idx.as_usize()].key.clone();
        if !active.seen_tes4 {
            return Err(RegistryError::new(RegistryErrorKind::MissingTes4Record {
                plugin: plugin_key,
            }));
        }
        if !active.group_stack.is_empty() {
            return Err(RegistryError::new(
                RegistryErrorKind::UnclosedGroupsAtPluginEnd {
                    plugin: plugin_key,
                    remaining: active.group_stack.len(),
                },
            ));
        }
        self.plugins[plugin_idx.as_usize()].ingest_state = PluginIngestState::Completed;
        self.min_next_plan_index = self.plugins[plugin_idx.as_usize()].plan_index + 1;
        self.active_plugin = None;
        Ok(())
    }
}
