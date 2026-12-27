use std::collections::{HashMap, HashSet};

use ck_format::FourCc;
use ck_keys::{
    FormProvenance, KeyProfile, SessionFormKey, SessionGeneration, SessionInstanceId, StableFormKey,
};
use ck_masters::{MastNulPolicy, NamePolicyVersion, OrderProvenance, PluginKey};

use crate::error::{HandleError, RegistryError, RegistryErrorKind};
use crate::handle::{
    FormHandle, GroupHandle, PluginIdx, SlotTable, StoreInstanceId, UnkeyedRecordHandle,
    VersionHandle,
};
use crate::input::ascii_fold_bytes;
use crate::limits::{MemoryAccounting, RegistryLimits};
use crate::types::{
    ChildGroupMergeStatus, ChildGroupOccurrence, ContributionKind, EdidLookupResult, EdidMatchMode,
    FormEntry, FormLayerSummary, GroupNode, ParentChildGroupsView, PluginIngestState, PluginRecord,
    ProvenEditorId, RegistryStats, UnkeyedRecord, VersionRecord,
};

pub(crate) fn compact_key(
    plugins: &[PluginRecord],
    index: &HashMap<PluginKey, PluginIdx>,
    key: &StableFormKey,
) -> Option<SessionFormKey> {
    let slot = plugins.get(index.get(key.namespace())?.as_usize())?.slot;
    Some(SessionFormKey::from_parts(
        slot.generation(),
        slot.class(),
        slot.slot_index(),
        key.local(),
    ))
}

#[derive(Debug)]
pub(crate) struct TypeBucket {
    pub versions: Vec<VersionHandle>,
    pub forms: Vec<FormHandle>,
}

#[derive(Debug)]
pub struct FormRegistry {
    pub(crate) concrete_base_source: Option<ck_io::SourceIdentity>,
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
    pub(crate) plugins: Vec<PluginRecord>,
    pub(crate) plugin_by_key: HashMap<PluginKey, PluginIdx>,
    pub(crate) forms: SlotTable<FormEntry>,
    pub(crate) form_order: Vec<FormHandle>,
    pub(crate) form_order_by_stable_key: Vec<FormHandle>,
    pub(crate) form_by_session_key: HashMap<SessionFormKey, FormHandle>,
    pub(crate) versions: SlotTable<VersionRecord>,
    pub(crate) version_order: Vec<VersionHandle>,
    pub(crate) unkeyed_records: SlotTable<UnkeyedRecord>,
    pub(crate) unkeyed_order: Vec<UnkeyedRecordHandle>,
    pub(crate) groups: SlotTable<GroupNode>,
    pub(crate) groups_in_order: Vec<GroupHandle>,
    pub(crate) child_groups_by_parent_key: HashMap<StableFormKey, Vec<GroupHandle>>,
    pub(crate) parent_keys_with_child_groups: Vec<StableFormKey>,
    pub(crate) orphan_parent_groups: Vec<GroupHandle>,
    pub(crate) unresolved_parent_groups: Vec<GroupHandle>,
    pub(crate) type_buckets: Vec<TypeBucket>,
    pub(crate) type_index: HashMap<FourCc, usize>,
    pub(crate) types_in_order: Vec<FourCc>,
    pub(crate) edid_exact: HashMap<Box<[u8]>, Vec<VersionHandle>>,
    pub(crate) edid_ascii_ci: HashMap<Box<[u8]>, Vec<VersionHandle>>,
    pub(crate) edid_exact_keys_sorted: Vec<Box<[u8]>>,
    pub(crate) empty_edid_versions: Vec<VersionHandle>,
}

impl FormRegistry {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_parts(
        store_id: StoreInstanceId,
        session_instance_id: SessionInstanceId,
        session_generation: SessionGeneration,
        plan_snapshot_id: Option<u64>,
        key_profile: KeyProfile,
        name_policy: NamePolicyVersion,
        order_provenance: OrderProvenance,
        mast_nul_policy: MastNulPolicy,
        active_plugin_plan_idx: Option<PluginIdx>,
        limits: RegistryLimits,
        memory: MemoryAccounting,
        plugins: Vec<PluginRecord>,
        plugin_by_key: HashMap<PluginKey, PluginIdx>,
        forms: SlotTable<FormEntry>,
        form_order: Vec<FormHandle>,
        form_order_by_stable_key: Vec<FormHandle>,
        form_by_session_key: HashMap<SessionFormKey, FormHandle>,
        versions: SlotTable<VersionRecord>,
        version_order: Vec<VersionHandle>,
        unkeyed_records: SlotTable<UnkeyedRecord>,
        unkeyed_order: Vec<UnkeyedRecordHandle>,
        groups: SlotTable<GroupNode>,
        groups_in_order: Vec<GroupHandle>,
        child_groups_by_parent_key: HashMap<StableFormKey, Vec<GroupHandle>>,
        parent_keys_with_child_groups: Vec<StableFormKey>,
        orphan_parent_groups: Vec<GroupHandle>,
        unresolved_parent_groups: Vec<GroupHandle>,
        type_buckets: Vec<TypeBucket>,
        type_index: HashMap<FourCc, usize>,
        types_in_order: Vec<FourCc>,
        edid_exact: HashMap<Box<[u8]>, Vec<VersionHandle>>,
        edid_ascii_ci: HashMap<Box<[u8]>, Vec<VersionHandle>>,
        edid_exact_keys_sorted: Vec<Box<[u8]>>,
        empty_edid_versions: Vec<VersionHandle>,
    ) -> Self {
        Self {
            concrete_base_source: None,
            store_id,
            session_instance_id,
            session_generation,
            plan_snapshot_id,
            key_profile,
            name_policy,
            order_provenance,
            mast_nul_policy,
            active_plugin_plan_idx,
            limits,
            memory,
            plugins,
            plugin_by_key,
            forms,
            form_order,
            form_order_by_stable_key,
            form_by_session_key,
            versions,
            version_order,
            unkeyed_records,
            unkeyed_order,
            groups,
            groups_in_order,
            child_groups_by_parent_key,
            parent_keys_with_child_groups,
            orphan_parent_groups,
            unresolved_parent_groups,
            type_buckets,
            type_index,
            types_in_order,
            edid_exact,
            edid_ascii_ci,
            edid_exact_keys_sorted,
            empty_edid_versions,
        }
    }

    pub const fn store_id(&self) -> StoreInstanceId {
        self.store_id
    }

    pub const fn session_instance_id(&self) -> SessionInstanceId {
        self.session_instance_id
    }

    pub const fn session_generation(&self) -> SessionGeneration {
        self.session_generation
    }

    pub const fn plan_snapshot_id(&self) -> Option<u64> {
        self.plan_snapshot_id
    }

    pub const fn key_profile(&self) -> &KeyProfile {
        &self.key_profile
    }

    pub const fn name_policy(&self) -> NamePolicyVersion {
        self.name_policy
    }

    pub const fn order_provenance(&self) -> OrderProvenance {
        self.order_provenance
    }

    pub const fn mast_nul_policy(&self) -> MastNulPolicy {
        self.mast_nul_policy
    }

    pub const fn limits(&self) -> RegistryLimits {
        self.limits
    }

    pub const fn memory(&self) -> MemoryAccounting {
        self.memory
    }

    pub const fn active_plugin_idx(&self) -> Option<PluginIdx> {
        self.active_plugin_plan_idx
    }

    pub fn concrete_base_source(&self) -> Option<&ck_io::SourceIdentity> {
        self.concrete_base_source.as_ref()
    }
    pub fn stats(&self) -> RegistryStats {
        let ingested_plugin_count = self
            .plugins
            .iter()
            .filter(|p| p.ingest_state == PluginIngestState::Completed)
            .count();
        let partial_plugin_count = self
            .plugins
            .iter()
            .filter(|p| p.ingest_state == PluginIngestState::Partial)
            .count();
        RegistryStats {
            plugin_count: self.plugins.len(),
            ingested_plugin_count,
            partial_plugin_count,
            form_count: self.form_order.len(),
            version_count: self.version_order.len(),
            unkeyed_record_count: self.unkeyed_order.len(),
            group_count: self.groups_in_order.len(),
            distinct_record_type_count: self.types_in_order.len(),
            distinct_exact_edid_count: self.edid_exact_keys_sorted.len(),
            empty_edid_version_count: self.empty_edid_versions.len(),
            orphan_parent_group_count: self.orphan_parent_groups.len(),
            unresolved_parent_group_count: self.unresolved_parent_groups.len(),
            used_edid_bytes: self.memory.used_edid_bytes(),
            used_total_memory_bytes: self.memory.used_total_bytes(),
        }
    }

    pub fn plugins(&self) -> &[PluginRecord] {
        &self.plugins
    }

    pub fn plugin(&self, idx: PluginIdx) -> Option<&PluginRecord> {
        self.plugins.get(idx.as_usize())
    }

    pub fn plugin_by_key(&self, key: &PluginKey) -> Option<&PluginRecord> {
        self.plugin_by_key
            .get(key)
            .and_then(|idx| self.plugins.get(idx.as_usize()))
    }

    pub fn form(&self, handle: FormHandle) -> Result<&FormEntry, HandleError> {
        self.forms.get(handle.into_raw())
    }

    pub fn version(&self, handle: VersionHandle) -> Result<&VersionRecord, HandleError> {
        self.versions.get(handle.into_raw())
    }

    pub fn group(&self, handle: GroupHandle) -> Result<&GroupNode, HandleError> {
        self.groups.get(handle.into_raw())
    }

    pub fn unkeyed_record(
        &self,
        handle: UnkeyedRecordHandle,
    ) -> Result<&UnkeyedRecord, HandleError> {
        self.unkeyed_records.get(handle.into_raw())
    }

    pub fn form_handle_by_stable_key(&self, key: &StableFormKey) -> Option<FormHandle> {
        let session = compact_key(&self.plugins, &self.plugin_by_key, key)?;
        self.form_by_session_key.get(&session).copied()
    }

    pub fn form_by_stable_key(&self, key: &StableFormKey) -> Option<&FormEntry> {
        let fh = self.form_handle_by_stable_key(key)?;
        self.forms.get(fh.into_raw()).ok()
    }

    pub fn form_handle_by_session_key(
        &self,
        key: SessionFormKey,
    ) -> Result<Option<FormHandle>, RegistryError> {
        if key.generation() != self.session_generation {
            return Err(RegistryError::new(
                RegistryErrorKind::SessionGenerationMismatch {
                    expected: self.session_generation,
                    actual: key.generation(),
                },
            ));
        }
        Ok(self.form_by_session_key.get(&key).copied())
    }

    pub fn form_by_session_key(
        &self,
        key: SessionFormKey,
    ) -> Result<Option<&FormEntry>, RegistryError> {
        let Some(fh) = self.form_handle_by_session_key(key)? else {
            return Ok(None);
        };
        Ok(self.forms.get(fh.into_raw()).ok())
    }

    pub fn versions_in_load_order(&self) -> &[VersionHandle] {
        &self.version_order
    }

    pub fn forms_in_encounter_order(&self) -> &[FormHandle] {
        &self.form_order
    }

    pub fn forms_in_canonical_key_order(&self) -> &[FormHandle] {
        &self.form_order_by_stable_key
    }

    pub fn unkeyed_records_in_load_order(&self) -> &[UnkeyedRecordHandle] {
        &self.unkeyed_order
    }

    pub fn groups_in_load_order(&self) -> &[GroupHandle] {
        &self.groups_in_order
    }

    pub fn record_types(&self) -> &[FourCc] {
        &self.types_in_order
    }

    pub fn versions_by_type(&self, record_type: FourCc) -> &[VersionHandle] {
        match self.type_index.get(&record_type).copied() {
            Some(idx) => &self.type_buckets[idx].versions,
            None => &[],
        }
    }

    pub fn forms_by_type(&self, record_type: FourCc) -> &[FormHandle] {
        match self.type_index.get(&record_type).copied() {
            Some(idx) => &self.type_buckets[idx].forms,
            None => &[],
        }
    }

    pub fn forms_by_type_canonical(&self, record_type: FourCc) -> Vec<FormHandle> {
        let mut out = self.forms_by_type(record_type).to_vec();
        out.sort_by(|a, b| {
            let fa = self.forms.get(a.into_raw()).expect("valid form handle");
            let fb = self.forms.get(b.into_raw()).expect("valid form handle");
            fa.stable_key.cmp(&fb.stable_key)
        });
        out
    }

    pub fn version_provenance(&self, handle: VersionHandle) -> Result<FormProvenance, HandleError> {
        let ver = self.version(handle)?;
        Ok(FormProvenance {
            id_namespace: self.plugins[ver.namespace_idx.as_usize()].key.clone(),
            defining_plugin: ver
                .defining_plugin_idx
                .map(|idx| self.plugins[idx.as_usize()].key.clone()),
            layer_plugin: self.plugins[ver.plugin_idx.as_usize()].key.clone(),
            kind: ver.provenance_kind,
        })
    }

    pub fn version_group_path(
        &self,
        handle: VersionHandle,
    ) -> Result<Vec<GroupHandle>, HandleError> {
        let ver = self.version(handle)?;
        Ok(self.group_ancestor_chain(ver.parent_group))
    }

    pub fn unkeyed_group_path(
        &self,
        handle: UnkeyedRecordHandle,
    ) -> Result<Vec<GroupHandle>, HandleError> {
        let rec = self.unkeyed_record(handle)?;
        Ok(self.group_ancestor_chain(rec.parent_group))
    }

    pub fn group_path(&self, handle: GroupHandle) -> Result<Vec<GroupHandle>, HandleError> {
        let _ = self.group(handle)?;
        Ok(self.group_ancestor_chain(Some(handle)))
    }

    fn group_ancestor_chain(&self, start: Option<GroupHandle>) -> Vec<GroupHandle> {
        let mut chain = Vec::new();
        let mut cursor = start;
        while let Some(gh) = cursor {
            chain.push(gh);
            cursor = self
                .groups
                .get(gh.into_raw())
                .ok()
                .and_then(|node| node.parent_group);
        }
        chain.reverse();
        chain
    }

    pub fn physical_plugin_root_groups(&self, plugin_idx: PluginIdx) -> &[GroupHandle] {
        match self.plugins.get(plugin_idx.as_usize()) {
            Some(p) => &p.root_groups,
            None => &[],
        }
    }

    pub fn parent_keys_with_child_groups(&self) -> &[StableFormKey] {
        &self.parent_keys_with_child_groups
    }

    pub fn orphan_parent_groups(&self) -> &[GroupHandle] {
        &self.orphan_parent_groups
    }

    pub fn unresolved_parent_groups(&self) -> &[GroupHandle] {
        &self.unresolved_parent_groups
    }

    pub fn child_groups_for_parent(&self, parent_key: &StableFormKey) -> ParentChildGroupsView {
        let parent_form_handle = self.form_handle_by_stable_key(parent_key);
        let parent_present_in_registry = parent_form_handle.is_some();
        let mut occurrences = Vec::new();

        if let Some(group_handles) = self.child_groups_by_parent_key.get(parent_key) {
            occurrences.reserve(group_handles.len());
            for &gh in group_handles {
                let node = self.groups.get(gh.into_raw()).expect("valid group handle");
                let parent_present_in_same_plugin = match parent_form_handle {
                    Some(fh) => {
                        let form = self.forms.get(fh.into_raw()).expect("valid form handle");
                        form.versions.iter().any(|&vh| {
                            self.versions
                                .get(vh.into_raw())
                                .map(|v| v.plugin_idx == node.plugin_idx)
                                .unwrap_or(false)
                        })
                    }
                    None => false,
                };
                occurrences.push(ChildGroupOccurrence {
                    group_handle: gh,
                    plugin_idx: node.plugin_idx,
                    load_order_index: node.load_order_index,
                    group_type: node.group_type(),
                    parent_present_in_same_plugin,
                    parent_present_in_registry,
                });
            }
        }

        ParentChildGroupsView {
            parent_key: parent_key.clone(),
            parent_form_handle,
            merge_status: ChildGroupMergeStatus::UnmergedPhysicalTrees,
            occurrences,
        }
    }

    pub fn edid_exact_keys_sorted(&self) -> &[Box<[u8]>] {
        &self.edid_exact_keys_sorted
    }

    pub fn empty_edid_versions(&self) -> &[VersionHandle] {
        &self.empty_edid_versions
    }

    pub fn lookup_edid_exact(&self, text_bytes: &[u8]) -> EdidLookupResult {
        let raw_matches = self
            .edid_exact
            .get(text_bytes)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        self.build_edid_lookup_result(EdidMatchMode::ExactBytes, raw_matches)
    }

    pub fn lookup_edid_ascii_ci(&self, text_bytes: &[u8]) -> EdidLookupResult {
        let folded = ascii_fold_bytes(text_bytes);
        let raw_matches = self
            .edid_ascii_ci
            .get(folded.as_slice())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        self.build_edid_lookup_result(EdidMatchMode::AsciiCaseInsensitive, raw_matches)
    }

    fn build_edid_lookup_result(
        &self,
        mode: EdidMatchMode,
        raw_matches: &[VersionHandle],
    ) -> EdidLookupResult {
        let match_count = raw_matches.len();
        let mut versions = Vec::new();
        let mut seen_versions = HashSet::new();
        let mut forms = Vec::new();
        let mut seen_forms = HashSet::new();
        let mut distinct_types = Vec::new();
        for &vh in raw_matches {
            if seen_versions.insert(vh) {
                versions.push(vh);
            }
            let ver = self.versions.get(vh.into_raw()).expect("valid version");
            if seen_forms.insert(ver.form_handle) {
                forms.push(ver.form_handle);
            }
            let ty = ver.record_type();
            if !distinct_types.contains(&ty) {
                distinct_types.push(ty);
            }
        }
        let has_multiple_forms = forms.len() > 1;
        let has_multiple_types = distinct_types.len() > 1;
        let is_ambiguous = match_count > 1 || has_multiple_forms;
        EdidLookupResult {
            mode,
            match_count,
            versions,
            forms,
            distinct_types,
            is_ambiguous,
            has_multiple_forms,
            has_multiple_types,
        }
    }

    pub fn form_editor_ids(
        &self,
        handle: FormHandle,
    ) -> Result<Vec<(VersionHandle, Option<&ProvenEditorId>)>, HandleError> {
        let form = self.form(handle)?;
        let mut out = Vec::with_capacity(form.versions.len());
        for &vh in &form.versions {
            let ver = self.versions.get(vh.into_raw()).expect("valid version");
            out.push((vh, ver.editor_ids.first()));
        }
        Ok(out)
    }

    pub fn form_all_editor_ids(
        &self,
        handle: FormHandle,
    ) -> Result<Vec<(VersionHandle, &[ProvenEditorId])>, HandleError> {
        let form = self.form(handle)?;
        let mut out = Vec::with_capacity(form.versions.len());
        for &vh in &form.versions {
            let ver = self.versions.get(vh.into_raw()).expect("valid version");
            out.push((vh, ver.editor_ids.as_slice()));
        }
        Ok(out)
    }

    pub fn form_layer_summary(&self, handle: FormHandle) -> Result<FormLayerSummary, HandleError> {
        let form = self.form(handle)?;
        let mut has_own_definition = false;
        let mut has_override = false;
        let mut has_confirmed_injection = false;
        let mut has_unverified_foreign = false;
        let mut has_duplicate_in_same_plugin = false;
        let mut has_deleted_version = false;
        let mut has_ignored_version = false;
        let mut active_plugin_version = None;

        for &vh in &form.versions {
            let ver = self.versions.get(vh.into_raw()).expect("valid version");
            match ver.contribution_kind {
                ContributionKind::InitialOwnDefinition => has_own_definition = true,
                ContributionKind::OverrideOfOwnDefinition => has_override = true,
                ContributionKind::InjectedDefinition => has_confirmed_injection = true,
                ContributionKind::OverrideOfInjected { .. } => {
                    has_override = true;
                    has_confirmed_injection = true;
                }
                ContributionKind::UnverifiedForeignContribution => has_unverified_foreign = true,
                ContributionKind::DuplicateInSamePlugin { .. } => {
                    has_duplicate_in_same_plugin = true
                }
            }
            let flags = ver.raw_flags();
            if flags.is_deleted() {
                has_deleted_version = true;
            }
            if flags.is_ignored() {
                has_ignored_version = true;
            }
            if self.active_plugin_plan_idx == Some(ver.plugin_idx) {
                active_plugin_version = Some(vh);
            }
        }

        let first_version = *form
            .versions
            .first()
            .expect("form has at least one version");
        let last_version = *form.versions.last().expect("form has at least one version");

        Ok(FormLayerSummary {
            form_handle: handle,
            contribution_count: form.versions.len(),
            has_own_definition,
            has_override,
            has_confirmed_injection,
            has_unverified_foreign,
            has_duplicate_in_same_plugin,
            has_deleted_version,
            has_ignored_version,
            has_type_conflict: form.type_state.is_conflicting(),
            first_version,
            last_version,
            active_plugin_version,
        })
    }
}
