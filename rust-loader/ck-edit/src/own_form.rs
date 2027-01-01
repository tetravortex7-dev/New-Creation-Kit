use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned};
use ck_format::{FOURCC_DATA, FOURCC_MAST};
use ck_io::validate_for_publication;
use ck_keys::{
    propose_fresh_form_key, CompleteFormOccupancy, FormNamespaceClass, FreshFormError, KeySession,
    RawFormContext, StableFormKey,
};
use ck_masters::{
    parse_master_key, CatalogPluginId, LoadOrderPlan, MasterDataMeta, PluginExtension,
    PluginSlotClass, RawMasterName, ResolvedMasterRef, ResolvedPlugin, SlotCountSummary,
};
use ck_session::{Plugin, View};
use ck_store::{ContributionKind, FormRegistry, PluginIngestState, PluginRecord};
use std::sync::{Arc, Weak};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnFormPlan {
    pub key: StableFormKey,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub cursor: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnFormError {
    StaleRevision,
    Reserved,
    SourceMismatch,
    UnsupportedPlugin,
    IncompleteOccupancy,
    Binding,
    Proposal(FreshFormError),
    Allocation,
}

#[derive(Debug)]
pub struct LeaseSlot<K> {
    lease: Weak<K>,
}

impl<K: Eq> Default for LeaseSlot<K> {
    fn default() -> Self {
        Self { lease: Weak::new() }
    }
}

impl<K: Eq> LeaseSlot<K> {
    pub fn is_live(&self, key: &K) -> bool {
        self.lease
            .upgrade()
            .is_some_and(|lease| lease.as_ref() == key)
    }
    pub fn claim(&mut self, key: K) -> Result<Arc<K>, OwnFormError> {
        if self.is_live(&key) {
            return Err(OwnFormError::Reserved);
        }
        let lease = Arc::new(key);
        self.lease = Arc::downgrade(&lease);
        Ok(lease)
    }
    pub fn owns(&self, lease: &Arc<K>) -> bool {
        self.lease.as_ptr() == Arc::as_ptr(lease)
    }
}

fn verify_inputs(registry: &FormRegistry, inputs: &[Plugin<'_>]) -> Result<(), OwnFormError> {
    let records = registry.plugins();
    if records.len() != inputs.len() {
        return Err(OwnFormError::SourceMismatch);
    }
    for (record, input) in records.iter().zip(inputs) {
        if input.name != record.key.raw_name().as_bytes()
            || input.revision != record.revision
            || input.source.identity() != &record.source_identity
            || input.active != record.role.is_active
            || validate_for_publication(input.source).is_err()
        {
            return Err(OwnFormError::SourceMismatch);
        }
    }
    Ok(())
}

pub(crate) fn resolved_masters(
    registry: &FormRegistry,
    record: &PluginRecord,
) -> Result<Vec<ResolvedMasterRef>, OwnFormError> {
    let tes4 = record.tes4.as_ref().ok_or(OwnFormError::Binding)?;
    if tes4.header.flags != record.header_flags.raw || tes4.hedr != Some(record.hedr) {
        return Err(OwnFormError::Binding);
    }
    let retained = tes4.retained_fields.as_ref().ok_or(OwnFormError::Binding)?;
    let RecordBodyOwned::Parsed { entries, .. } = &retained.body else {
        return Err(OwnFormError::Binding);
    };
    let mut masters = Vec::new();
    let mut iter = entries.iter().peekable();
    while let Some(entry) = iter.next() {
        let FieldEntryOwned::Known {
            framing,
            value: FieldValueOwned::MasterName(raw_bytes),
            ..
        } = entry
        else {
            if matches!(
                entry,
                FieldEntryOwned::Known { framing, .. }
                    if framing.tag == FOURCC_MAST || framing.tag == FOURCC_DATA
            ) || entry.framing().tag == FOURCC_MAST
            {
                return Err(OwnFormError::Binding);
            }
            continue;
        };
        if framing.tag != FOURCC_MAST {
            return Err(OwnFormError::Binding);
        }
        let data = match iter.peek() {
            Some(FieldEntryOwned::Known {
                framing: data_framing,
                value: FieldValueOwned::U64(value),
                ..
            }) if data_framing.tag == FOURCC_DATA => {
                iter.next();
                Some(MasterDataMeta {
                    subrecord_index: data_framing.subrecord_index,
                    header_span: data_framing.header_span,
                    data_span: data_framing.data_span,
                    raw_short_len: data_framing.raw_short_len,
                    value: *value,
                })
            }
            _ => None,
        };
        let raw_name = RawMasterName::from_slice(raw_bytes);
        let (target_key, _) = parse_master_key(
            &raw_name,
            registry.name_policy(),
            registry.mast_nul_policy(),
        )
        .map_err(|_| OwnFormError::Binding)?;
        let target = registry
            .plugin_by_key(&target_key)
            .ok_or(OwnFormError::Binding)?;
        if target.plan_index >= record.plan_index {
            return Err(OwnFormError::Binding);
        }
        masters
            .try_reserve(1)
            .map_err(|_| OwnFormError::Allocation)?;
        masters.push(ResolvedMasterRef {
            mast_index: masters.len(),
            target_key: target.key.clone(),
            target_catalog_id: CatalogPluginId(target.plan_index),
            target_plan_index: target.plan_index,
            raw_name,
            data,
        });
    }
    Ok(masters)
}

pub(crate) fn active_keys(
    registry: &FormRegistry,
    active: &PluginRecord,
) -> Result<KeySession, OwnFormError> {
    use OwnFormError::*;
    let active_idx = active.idx;
    let records = registry.plugins();
    let mut ordered_plugins = Vec::new();
    ordered_plugins
        .try_reserve_exact(records.len())
        .map_err(|_| Allocation)?;
    let mut regular_count = 0usize;
    let mut light_count = 0usize;
    for (idx, record) in records.iter().enumerate() {
        if record.ingest_state != PluginIngestState::Completed || !record.unkeyed_records.is_empty()
        {
            return Err(IncompleteOccupancy);
        }
        if record.idx.as_usize() != idx
            || record.plan_index != idx
            || record.key.policy() != registry.name_policy()
            || record.slot.generation() != registry.session_generation()
            || record.slot.class() != FormNamespaceClass::from(record.role.slot_class)
        {
            return Err(Binding);
        }
        let masters = resolved_masters(registry, record)?;
        if record.idx == active_idx {
            let tes4 = record.tes4.as_ref().ok_or(Binding)?;
            if tes4.header.internal_version != 131
                || tes4.header.form_id != 0
                || ![0.95f32.to_bits(), 1.0f32.to_bits()].contains(&record.hedr.version_bits)
            {
                return Err(UnsupportedPlugin);
            }
        }
        match record.role.slot_class {
            PluginSlotClass::Regular => regular_count += 1,
            PluginSlotClass::Light => light_count += 1,
        }
        ordered_plugins.push(ResolvedPlugin {
            plan_index: record.plan_index,
            catalog_id: CatalogPluginId(record.plan_index),
            key: record.key.clone(),
            revision: record.revision,
            role: record.role,
            header_flags: record.header_flags,
            hedr: record.hedr,
            masters,
        });
    }
    let plan = LoadOrderPlan {
        provenance: registry.order_provenance(),
        policy_name_version: registry.name_policy(),
        ordered_plugins,
        active_plugin: Some(active.key.clone()),
        active_plan_index: Some(active.plan_index),
        slot_counts: SlotCountSummary {
            regular_count,
            light_count,
            total_count: records.len(),
        },
        diagnostics: Vec::new(),
    };
    let keys = KeySession::build(
        &plan,
        registry.session_generation(),
        *registry.key_profile(),
    )
    .map_err(|_| Binding)?;
    for record in records {
        let ns = keys
            .plugin_by_plan_index(record.plan_index)
            .ok_or(Binding)?;
        if ns.key != record.key
            || ns.slot != record.slot
            || ns.revision != record.revision
            || ns.hedr != record.hedr
        {
            return Err(Binding);
        }
    }
    Ok(keys)
}

pub fn plan_own_form(view: &View, inputs: &[Plugin<'_>]) -> Result<OwnFormPlan, OwnFormError> {
    use OwnFormError::*;
    let registry = view.registry();
    let active_idx = registry.active_plugin_idx().ok_or(UnsupportedPlugin)?;
    let active = registry.plugin(active_idx).ok_or(Binding)?;
    if active.header_flags.raw != 0
        || !active.role.is_active
        || active.role.is_effective_master
        || active.role.is_base_master
        || active.role.slot_class != PluginSlotClass::Regular
        || active.key.extension() != PluginExtension::Esp
    {
        return Err(UnsupportedPlugin);
    }
    verify_inputs(registry, inputs)?;
    let keys = active_keys(registry, active)?;
    let mut live = Vec::new();
    let mut deleted = Vec::new();
    for &handle in registry.forms_in_encounter_order() {
        let form = registry.form(handle).map_err(|_| IncompleteOccupancy)?;
        if form.namespace_idx != active_idx {
            continue;
        }
        if form.versions.len() != 1
            || form.defining_plugin_idx != Some(active_idx)
            || form.stable_key.namespace() != &active.key
        {
            return Err(IncompleteOccupancy);
        }
        let version = registry
            .version(form.versions[0])
            .map_err(|_| IncompleteOccupancy)?;
        if version.plugin_idx != active_idx
            || version.contribution_kind != ContributionKind::InitialOwnDefinition
        {
            return Err(IncompleteOccupancy);
        }
        let target = if version.raw_flags().is_deleted() {
            &mut deleted
        } else {
            &mut live
        };
        target.try_reserve(1).map_err(|_| Allocation)?;
        target.push(form.stable_key.clone());
    }
    let cursor = active.hedr.next_form_id;
    let key = propose_fresh_form_key(
        &keys,
        &active.key,
        cursor,
        CompleteFormOccupancy {
            active: &live,
            deleted: &deleted,
            reserved: &[],
        },
    )
    .map_err(Proposal)?;
    let raw = keys
        .encode_raw(
            &active.key,
            &key,
            RawFormContext::record_definition(None, None),
        )
        .map_err(|e| Proposal(e.into()))?
        .raw();
    let session_key = keys
        .stable_to_session(&key)
        .map_err(|e| Proposal(e.into()))?;
    if session_key.class() != FormNamespaceClass::Regular
        || session_key.slot_index() != active.slot.slot_index()
        || session_key.slot_index() > registry.key_profile().max_regular_slot
    {
        return Err(Binding);
    }
    let published_form_id = (u32::from(session_key.slot_index()) << 24) | session_key.local().raw();
    Ok(OwnFormPlan {
        key,
        raw_form_id: raw,
        published_form_id,
        cursor,
    })
}

pub struct EditorOwnReservation<'a> {
    revision: super::Revision,
    lease: Arc<u64>,
    plan: OwnFormPlan,
    sources: Vec<Plugin<'a>>,
}

impl std::fmt::Debug for EditorOwnReservation<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorOwnReservation")
            .field("plan", &self.plan)
            .finish_non_exhaustive()
    }
}

impl EditorOwnReservation<'_> {
    pub fn plan(&self) -> &OwnFormPlan {
        &self.plan
    }
}

impl super::Editor<'_> {
    pub fn reserve_own_form<'a>(
        &mut self,
        revision: &super::Revision,
        inputs: &[Plugin<'a>],
    ) -> Result<EditorOwnReservation<'a>, OwnFormError> {
        self.check(revision)
            .map_err(|_| OwnFormError::StaleRevision)?;
        if self.reservation.is_live(&revision.sequence()) {
            return Err(OwnFormError::Reserved);
        }
        let plan = plan_own_form(&self.base, inputs)?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(inputs.len())
            .map_err(|_| OwnFormError::Allocation)?;
        sources.extend(inputs.iter().map(|input| Plugin {
            name: input.name,
            revision: input.revision,
            active: input.active,
            source: input.source,
        }));
        let lease = self.reservation.claim(revision.sequence())?;
        Ok(EditorOwnReservation {
            revision: revision.clone(),
            lease,
            plan,
            sources,
        })
    }

    pub fn validate_own_form(&self, ticket: &EditorOwnReservation<'_>) -> Result<(), OwnFormError> {
        self.check(&ticket.revision)
            .map_err(|_| OwnFormError::StaleRevision)?;
        if !self.reservation.owns(&ticket.lease) {
            return Err(OwnFormError::StaleRevision);
        }
        verify_inputs(self.base.registry(), &ticket.sources)
    }

    pub fn cancel_own_form<'a>(
        &self,
        ticket: EditorOwnReservation<'a>,
    ) -> Result<(), (OwnFormError, EditorOwnReservation<'a>)> {
        if let Err(err) = self.validate_own_form(&ticket) {
            return Err((err, ticket));
        }
        drop(ticket);
        Ok(())
    }
}
