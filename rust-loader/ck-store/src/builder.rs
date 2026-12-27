use std::collections::{HashMap, HashSet};
use std::mem::size_of;

use ck_fields::{BoundPluginContext, RecordFactsOwned, RecordFactsView, TrustedPlanSnapshot};
use ck_format::{EndGroupEvent, FourCc};
use ck_keys::{
    FormNamespaceClass, KeyProfile, KeySession, ProvenanceKind, SessionGeneration,
    SessionInstanceId, StableFormKey,
};
use ck_masters::{LoadOrderPlan, MastNulPolicy, NamePolicyVersion, OrderProvenance, PluginKey};

use crate::error::{HandleKind, RegistryError, RegistryErrorKind};
use crate::form_index::FormIndex;
use crate::handle::{
    FormHandle, GroupHandle, PluginIdx, SlotTable, StoreInstanceId, UnkeyedRecordHandle,
    VersionHandle,
};
use crate::input::{plugin_key_heap_bytes, RecordFactsInput, RetainedOwnedBudget};
use crate::limits::{FieldRetentionPolicy, MemoryAccounting, RegistryLimits};
use crate::registry::TypeBucket;
use crate::types::{
    FormEntry, GroupNode, PluginIngestState, PluginRecord, UnkeyedRecord, VersionRecord,
};

pub(crate) const HASH_BUCKET_OVERHEAD_BYTES: u64 = 16;

pub(crate) struct BuilderTypeBucket {
    pub(crate) record_type: FourCc,
    pub(crate) versions: Vec<VersionHandle>,
    pub(crate) forms: Vec<FormHandle>,
    pub(crate) secondary_forms: HashSet<FormHandle>,
}

impl BuilderTypeBucket {
    pub(crate) fn new(record_type: FourCc) -> Self {
        Self {
            record_type,
            versions: Vec::new(),
            forms: Vec::new(),
            secondary_forms: HashSet::new(),
        }
    }

    pub(crate) fn into_final(self) -> TypeBucket {
        TypeBucket {
            versions: self.versions,
            forms: self.forms,
        }
    }
}

pub(crate) struct FormBuildMeta {
    pub(crate) last_plugin_idx: PluginIdx,
    pub(crate) last_plugin_count: u32,
    pub(crate) last_plugin_first_version: VersionHandle,
    pub(crate) last_plugin_first_prov: ProvenanceKind,
}

pub(crate) struct ActiveGroupEntry {
    pub(crate) handle: GroupHandle,
    pub(crate) frame: ck_fields::GroupFrame,
    pub(crate) cursor: u64,
    pub(crate) end_offset: u64,
}

pub(crate) struct ActivePluginState {
    pub(crate) plugin_idx: PluginIdx,
    pub(crate) seen_tes4: bool,
    pub(crate) next_expected_record_seq: u64,
    pub(crate) next_expected_group_id: u64,
    pub(crate) next_expected_event_index: u64,
    pub(crate) file_cursor: u64,
    pub(crate) group_file_order: u32,
    pub(crate) group_stack: Vec<ActiveGroupEntry>,
}

impl ActivePluginState {
    pub(crate) fn current_cursor_and_limit(&self, source_len: u64) -> (u64, u64) {
        match self.group_stack.last() {
            Some(group) => (group.cursor, group.end_offset),
            None => (self.file_cursor, source_len),
        }
    }

    pub(crate) fn advance_cursor(&mut self, next_offset: u64) {
        match self.group_stack.last_mut() {
            Some(group) => group.cursor = next_offset,
            None => self.file_cursor = next_offset,
        }
    }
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
    pub(crate) retained_budget: Option<RetainedOwnedBudget>,
    pub(crate) plugins: Vec<PluginRecord>,
    pub(crate) plugin_by_key: HashMap<PluginKey, PluginIdx>,
    pub(crate) forms: SlotTable<FormEntry>,
    pub(crate) form_build_meta: Vec<FormBuildMeta>,
    pub(crate) form_order: Vec<FormHandle>,
    pub(crate) form_by_session_key: FormIndex,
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
        let declared_slot_sum = plan
            .slot_counts
            .regular_count
            .checked_add(plan.slot_counts.light_count);
        if declared_slot_sum != Some(plan.ordered_plugins.len())
            || plan.slot_counts.total_count != plan.ordered_plugins.len()
            || plan.slot_counts.regular_count != key_session.regular_slot_count()
            || plan.slot_counts.light_count != key_session.light_slot_count()
        {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: None,
                    reason: "LoadOrderPlan slot_counts diverge from KeySession",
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
        let mut active_role_count: usize = 0;

        for (idx_usize, resolved) in plan.ordered_plugins.iter().enumerate() {
            if resolved.plan_index != idx_usize {
                return Err(RegistryError::new(
                    RegistryErrorKind::PluginBindingMismatch {
                        plugin: Some(resolved.key.clone()),
                        reason: "LoadOrderPlan plan_index is not sequential",
                    },
                ));
            }
            if plugin_by_key.contains_key(&resolved.key) {
                return Err(RegistryError::new(
                    RegistryErrorKind::PluginBindingMismatch {
                        plugin: Some(resolved.key.clone()),
                        reason: "duplicate plugin key in LoadOrderPlan",
                    },
                ));
            }
            if resolved.role.is_active {
                active_role_count += 1;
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
            if ns.key != resolved.key
                || ns.plan_index != resolved.plan_index
                || ns.revision != resolved.revision
                || ns.hedr != resolved.hedr
                || ns.slot.class() != FormNamespaceClass::from(resolved.role.slot_class)
                || ns.master_count() != resolved.masters.len()
                || ctx.header_flags() != resolved.header_flags
            {
                return Err(RegistryError::new(
                    RegistryErrorKind::PluginBindingMismatch {
                        plugin: Some(resolved.key.clone()),
                        reason: "TrustedPlanSnapshot or KeySession diverges from LoadOrderPlan",
                    },
                ));
            }
            for (m_idx, mref) in resolved.masters.iter().enumerate() {
                if mref.mast_index != m_idx
                    || mref.target_plan_index >= resolved.plan_index
                    || ns.mast_version.masters().get(m_idx) != Some(&mref.target_key)
                    || ns.master_plan_indices().get(m_idx) != Some(&mref.target_plan_index)
                    || plan
                        .ordered_plugins
                        .get(mref.target_plan_index)
                        .map(|p| &p.key)
                        != Some(&mref.target_key)
                {
                    return Err(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: Some(resolved.key.clone()),
                            reason: "LoadOrderPlan master table diverges from KeySession",
                        },
                    ));
                }
            }

            let plugin_mem = (size_of::<PluginRecord>() as u64)
                .saturating_add(size_of::<(PluginKey, PluginIdx)>() as u64)
                .saturating_add(HASH_BUCKET_OVERHEAD_BYTES)
                .saturating_add(plugin_key_heap_bytes(&resolved.key).saturating_mul(2));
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

        let active_plugin_plan_idx = match (plan.active_plan_index, &plan.active_plugin) {
            (Some(idx), Some(active_key)) => {
                if idx >= plugins.len()
                    || &plugins[idx].key != active_key
                    || !plugins[idx].role.is_active
                    || active_role_count != 1
                {
                    return Err(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: Some(active_key.clone()),
                            reason: "LoadOrderPlan active_plugin, active_plan_index, and role.is_active are inconsistent",
                        },
                    ));
                }
                Some(PluginIdx(idx as u16))
            }
            (None, None) => {
                if active_role_count != 0 {
                    return Err(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: None,
                            reason: "plugin has role.is_active without LoadOrderPlan active_plugin",
                        },
                    ));
                }
                None
            }
            _ => {
                return Err(RegistryError::new(
                    RegistryErrorKind::PluginBindingMismatch {
                        plugin: plan.active_plugin.clone(),
                        reason: "LoadOrderPlan active_plugin and active_plan_index disagree",
                    },
                ));
            }
        };

        let store_id = StoreInstanceId::allocate();
        let session_generation = key_session.generation();
        let retained_budget = match limits.field_retention {
            FieldRetentionPolicy::CompactProvenSummary => None,
            FieldRetentionPolicy::RetainOwnedFields {
                materialize_budget, ..
            } => Some(RetainedOwnedBudget::from_materialize_budget(
                materialize_budget,
            )),
        };

        let form_by_session_key = FormIndex::new(
            session_generation,
            *key_session.profile(),
            key_session.regular_slot_count(),
            key_session.light_slot_count(),
            &mut memory,
        )?;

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
            retained_budget,
            plugins,
            plugin_by_key,
            forms: SlotTable::new(HandleKind::Form, store_id, session_generation),
            form_build_meta: Vec::new(),
            form_order: Vec::new(),
            form_by_session_key,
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
        let res = self.finish_plugin_inner(ctx, false);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    pub fn finish_plugin_partial(
        &mut self,
        ctx: BoundPluginContext<'_>,
    ) -> Result<(), RegistryError> {
        let res = self.finish_plugin_inner(ctx, true);
        if res.is_err() {
            self.poisoned = true;
        }
        res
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
            next_expected_record_seq: 0,
            next_expected_group_id: 0,
            next_expected_event_index: 0,
            file_cursor: 0,
            group_file_order: 0,
            group_stack: Vec::new(),
        });
        Ok(plugin_idx)
    }

    fn finish_plugin_inner(
        &mut self,
        ctx: BoundPluginContext<'_>,
        allow_partial: bool,
    ) -> Result<(), RegistryError> {
        let plugin_idx = self.verify_context(ctx)?;
        let active = self.require_active_plugin(plugin_idx)?;
        let plugin = &self.plugins[plugin_idx.as_usize()];
        let plugin_key = plugin.key.clone();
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
        let expected_bytes = plugin.source_identity.byte_len();
        let consumed_bytes = active.file_cursor;
        if !allow_partial && consumed_bytes != expected_bytes {
            return Err(RegistryError::new(
                RegistryErrorKind::IncompletePluginStream {
                    plugin: plugin_key,
                    consumed_bytes,
                    expected_bytes,
                },
            ));
        }
        let next_state = if allow_partial {
            PluginIngestState::Partial
        } else {
            PluginIngestState::Completed
        };
        self.plugins[plugin_idx.as_usize()].ingest_state = next_state;
        self.min_next_plan_index = self.plugins[plugin_idx.as_usize()].plan_index + 1;
        self.active_plugin = None;
        Ok(())
    }
}
