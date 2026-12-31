use ck_fields::inspect_plugin_source;
use ck_keys::{
    propose_fresh_form_key, CompleteFormOccupancy, FreshFormError, KeySession, RawFormContext,
    StableFormKey,
};
use ck_masters::{
    validate_supplied_order, MasterPolicy, PluginCatalog, PluginSelection, SelectionEntry,
};
use ck_session::{Plugin, View};
use ck_store::PluginIngestState;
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

pub fn plan_own_form(view: &View, inputs: &[Plugin<'_>]) -> Result<OwnFormPlan, OwnFormError> {
    use OwnFormError::*;
    let registry = view.registry();
    let active_idx = registry.active_plugin_idx().ok_or(UnsupportedPlugin)?;
    let active = registry.plugin(active_idx).ok_or(Binding)?;
    if active.header_flags.raw != 0 || active.role.is_effective_master || active.role.is_base_master
    {
        return Err(UnsupportedPlugin);
    }
    let records = registry.plugins();
    if records.len() != inputs.len() {
        return Err(SourceMismatch);
    }
    let mut snapshots = Vec::new();
    let mut selection = Vec::new();
    let mut order = Vec::new();
    for record in records {
        let mut matches = inputs
            .iter()
            .filter(|p| p.name == record.key.raw_name().as_bytes());
        let input = matches.next().ok_or(SourceMismatch)?;
        if matches.next().is_some()
            || input.revision != record.revision
            || input.source.identity() != &record.source_identity
            || input.active != record.role.is_active
        {
            return Err(SourceMismatch);
        }
        if record.ingest_state != PluginIngestState::Completed || !record.unkeyed_records.is_empty()
        {
            return Err(IncompleteOccupancy);
        }
        let snapshot =
            inspect_plugin_source(input.source, input.name, input.revision, Default::default())
                .map_err(|_| Binding)?;
        if snapshot.metadata().hedr != record.hedr
            || snapshot.metadata().flags != record.header_flags
        {
            return Err(SourceMismatch);
        }
        if record.idx == active_idx
            && (snapshot.metadata().header.internal_version != 131
                || snapshot.metadata().header.form_id != 0
                || ![0.95f32.to_bits(), 1.0f32.to_bits()].contains(&record.hedr.version_bits))
        {
            return Err(UnsupportedPlugin);
        }
        snapshots.push(snapshot);
        selection.push(SelectionEntry {
            raw_name: input.name.to_vec(),
            is_active: input.active,
        });
        order.push(input.name);
    }
    let policy = MasterPolicy::default();
    let catalog = PluginCatalog::build(
        snapshots.iter().map(|s| s.to_catalog_candidate()).collect(),
        policy.name_policy,
    )
    .map_err(|_| Binding)?;
    let plan = validate_supplied_order(&catalog, &PluginSelection::new(selection), &order, &policy)
        .map_err(|_| Binding)?;
    let keys = KeySession::build(
        &plan,
        registry.session_generation(),
        *registry.key_profile(),
    )
    .map_err(|_| Binding)?;
    let mut live = Vec::new();
    let mut deleted = Vec::new();
    for &handle in registry.forms_in_encounter_order() {
        let form = registry.form(handle).map_err(|_| IncompleteOccupancy)?;
        if form.namespace_idx != active_idx {
            continue;
        }
        if form.versions.len() != 1 || form.defining_plugin_idx != Some(active_idx) {
            return Err(IncompleteOccupancy);
        }
        let version = registry
            .version(form.versions[0])
            .map_err(|_| IncompleteOccupancy)?;
        if version.plugin_idx != active_idx
            || version.contribution_kind != ck_store::ContributionKind::InitialOwnDefinition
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
    let published_form_id = (u32::from(active.slot.slot_index()) << 24) | key.local().raw();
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
        let lease = self.reservation.claim(revision.sequence())?;
        Ok(EditorOwnReservation {
            revision: revision.clone(),
            lease,
            plan,
            sources: inputs
                .iter()
                .map(|input| Plugin {
                    name: input.name,
                    revision: input.revision,
                    active: input.active,
                    source: input.source,
                })
                .collect(),
        })
    }

    pub fn validate_own_form(&self, ticket: &EditorOwnReservation<'_>) -> Result<(), OwnFormError> {
        self.check(&ticket.revision)
            .map_err(|_| OwnFormError::StaleRevision)?;
        if !self.reservation.owns(&ticket.lease) {
            return Err(OwnFormError::StaleRevision);
        }
        if plan_own_form(&self.base, &ticket.sources)? != ticket.plan {
            return Err(OwnFormError::SourceMismatch);
        }
        Ok(())
    }

    pub fn cancel_own_form(&self, ticket: EditorOwnReservation<'_>) -> Result<(), OwnFormError> {
        self.validate_own_form(&ticket)
    }
}
