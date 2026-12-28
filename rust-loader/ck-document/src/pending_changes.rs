use crate::catalog::normalize_namespace_filter;
use crate::command::Error;
use crate::document::Document;
use crate::inspector::{map_usage, SlotTargetOrigin, UsageEvidenceStatus};
use crate::read_model::{
    builtin_fallout4_namespace, form_type_summary, proven_edid_for_form, proven_edid_for_version,
    FormTypeSummary, ProvenEditorIdStatus, ResultBudget, SharedName, MAX_RESULT_ALLOCATION_BYTES,
};
use crate::selection::{canonical_row_for_handle, shared_plugin_name};
use crate::types::DocumentRevision;
use ck_edit::Change;
use ck_format::FourCc;
use ck_keys::FormNamespaceClass;
use ck_masters::NamePolicyVersion;
use ck_session::{Slot, Target, View};
use ck_store::{FormHandle, VersionHandle};
use ck_validate::Scope;
use std::mem::size_of;

pub const DEFAULT_PENDING_CHANGES_PAGE_SIZE: usize = 100;
pub const MAX_PENDING_CHANGES_PAGE_SIZE: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingChangesCoverage {
    PartialActiveOwnFlstLnam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingChangesQuery {
    pub namespace: Option<String>,
    pub page_size: usize,
}

impl Default for PendingChangesQuery {
    fn default() -> Self {
        Self {
            namespace: None,
            page_size: DEFAULT_PENDING_CHANGES_PAGE_SIZE,
        }
    }
}

impl PendingChangesQuery {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedPendingChangesFilter {
    namespace: Option<String>,
}

struct NormalizedPendingChangesQuery {
    filter: NormalizedPendingChangesFilter,
    page_size: usize,
}

#[derive(Debug, Clone)]
pub struct PendingChangesCursor {
    revision: DocumentRevision,
    filter: NormalizedPendingChangesFilter,
    next_index: usize,
    cumulative_returned: usize,
}

impl PendingChangesCursor {
    pub fn generation(&self) -> u64 {
        self.revision.generation()
    }

    pub fn edit_sequence(&self) -> u64 {
        self.revision.edit_sequence()
    }

    pub fn next_index(&self) -> usize {
        self.next_index
    }

    pub fn cumulative_returned(&self) -> usize {
        self.cumulative_returned
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTargetRef {
    pub raw: u32,
    pub origin: SlotTargetOrigin,
    pub handle: Option<FormHandle>,
    pub version: Option<VersionHandle>,
    pub canonical_row: Option<usize>,
    pub namespace: SharedName,
    pub namespace_class: FormNamespaceClass,
    pub local_id: u32,
    pub record_type: FourCc,
    pub scope: Option<Scope>,
    pub usage: Option<UsageEvidenceStatus>,
    pub editor_id: ProvenEditorIdStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSlotChange {
    pub source_canonical_row: usize,
    pub source_handle: FormHandle,
    pub source_version: VersionHandle,
    pub source_namespace: SharedName,
    pub source_namespace_class: FormNamespaceClass,
    pub source_local_id: u32,
    pub source_form_type: FormTypeSummary,
    pub source_scope: Scope,
    pub source_editor_id: ProvenEditorIdStatus,
    pub slot_index: usize,
    pub file_offset: u64,
    pub before: PendingTargetRef,
    pub after: PendingTargetRef,
}

#[derive(Debug, Clone)]
pub struct PendingChangesPage {
    pub revision: DocumentRevision,
    pub coverage: PendingChangesCoverage,
    pub is_dirty: bool,
    pub active_plugin: Option<SharedName>,
    pub total_changed_forms: usize,
    pub total_changed_slots: usize,
    pub start_index: usize,
    pub next_index: usize,
    pub cumulative_returned: usize,
    pub changes: Vec<PendingSlotChange>,
    pub exhausted: bool,
    pub next_cursor: Option<PendingChangesCursor>,
    pub result_bytes: usize,
}

impl Document {
    pub fn pending_changes(
        &self,
        revision: &DocumentRevision,
        query: &PendingChangesQuery,
        cursor: Option<&PendingChangesCursor>,
    ) -> Result<PendingChangesPage, Error> {
        self.pending_changes_with_budget(revision, query, cursor, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub(crate) fn pending_changes_with_budget(
        &self,
        revision: &DocumentRevision,
        query: &PendingChangesQuery,
        cursor: Option<&PendingChangesCursor>,
        budget_limit: usize,
    ) -> Result<PendingChangesPage, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        query_pending_changes_page(
            &state.view,
            &state.plugin_names,
            self.revision(),
            state.history.changes(),
            state.history.is_dirty(),
            query,
            cursor,
            budget_limit,
        )
    }
}

fn normalize_pending_changes_query(
    query: &PendingChangesQuery,
    name_policy: NamePolicyVersion,
) -> Result<NormalizedPendingChangesQuery, Error> {
    if query.page_size == 0 || query.page_size > MAX_PENDING_CHANGES_PAGE_SIZE {
        return Err(Error::InvalidQuery(format!(
            "page_size must be in 1..={MAX_PENDING_CHANGES_PAGE_SIZE}"
        )));
    }
    let namespace = query
        .namespace
        .as_deref()
        .map(|raw| normalize_namespace_filter(raw, name_policy))
        .transpose()?;
    Ok(NormalizedPendingChangesQuery {
        filter: NormalizedPendingChangesFilter { namespace },
        page_size: query.page_size,
    })
}

#[allow(clippy::too_many_arguments)]
fn query_pending_changes_page(
    view: &View,
    plugin_names: &[SharedName],
    current_revision: DocumentRevision,
    all_changes: &[Change],
    is_dirty: bool,
    query: &PendingChangesQuery,
    cursor: Option<&PendingChangesCursor>,
    budget_limit: usize,
) -> Result<PendingChangesPage, Error> {
    let reg = view.registry();
    let normalized = normalize_pending_changes_query(query, reg.name_policy())?;
    let (window_start, window_end) = resolve_change_window(view, all_changes, &normalized.filter)?;
    if let Some(c) = cursor {
        if !current_revision.matches(&c.revision) {
            return Err(Error::StaleCursor);
        }
        if c.filter != normalized.filter {
            return Err(Error::CursorFilterMismatch);
        }
        if c.next_index < window_start || c.next_index > window_end {
            return Err(Error::StaleCursor);
        }
    }
    let mut budget = ResultBudget::new(budget_limit);
    budget.charge(size_of::<PendingChangesPage>())?;
    let total_changed_slots = all_changes.len();
    let total_changed_forms = count_unique_changed_forms(all_changes);
    let active_plugin = reg
        .active_plugin_idx()
        .map(|idx| shared_plugin_name(plugin_names, idx));
    let (start_index, prev_cumulative) = match cursor {
        Some(c) => (c.next_index, c.cumulative_returned),
        None => (window_start, 0),
    };
    let end_index = start_index
        .saturating_add(normalized.page_size)
        .min(window_end);
    let mut entries: Vec<PendingSlotChange> = Vec::new();
    for change in &all_changes[start_index..end_index] {
        reserve_change_slot(&mut entries, normalized.page_size, &mut budget)?;
        let item = build_pending_slot_change(view, plugin_names, change, &mut budget)?;
        entries.push(item);
    }
    let exhausted = end_index >= window_end;
    let cumulative_returned = prev_cumulative + entries.len();
    let next_cursor = if exhausted {
        None
    } else {
        Some(PendingChangesCursor {
            revision: current_revision.clone(),
            filter: normalized.filter,
            next_index: end_index,
            cumulative_returned,
        })
    };
    Ok(PendingChangesPage {
        revision: current_revision,
        coverage: PendingChangesCoverage::PartialActiveOwnFlstLnam,
        is_dirty,
        active_plugin,
        total_changed_forms,
        total_changed_slots,
        start_index,
        next_index: end_index,
        cumulative_returned,
        changes: entries,
        exhausted,
        next_cursor,
        result_bytes: budget.used(),
    })
}

fn count_unique_changed_forms(changes: &[Change]) -> usize {
    let mut count = 0usize;
    let mut prev_form: Option<FormHandle> = None;
    for change in changes {
        if prev_form != Some(change.form) {
            count += 1;
            prev_form = Some(change.form);
        }
    }
    count
}

fn resolve_change_window(
    view: &View,
    changes: &[Change],
    filter: &NormalizedPendingChangesFilter,
) -> Result<(usize, usize), Error> {
    let Some(ns_canon) = filter.namespace.as_deref() else {
        return Ok((0, changes.len()));
    };
    let reg = view.registry();
    if !reg
        .plugins()
        .iter()
        .any(|p| p.key.canonical_name() == ns_canon)
    {
        return Ok((changes.len(), changes.len()));
    }
    for c in changes {
        if reg.form(c.form).is_err() {
            return Err(Error::StaleHandle);
        }
    }
    let start = changes.partition_point(|c| {
        reg.form(c.form)
            .expect("validated change form handle")
            .stable_key
            .namespace()
            .canonical_name()
            < ns_canon
    });
    let end = changes.partition_point(|c| {
        reg.form(c.form)
            .expect("validated change form handle")
            .stable_key
            .namespace()
            .canonical_name()
            <= ns_canon
    });
    Ok((start, end))
}

fn reserve_change_slot(
    entries: &mut Vec<PendingSlotChange>,
    page_size: usize,
    budget: &mut ResultBudget,
) -> Result<(), Error> {
    if entries.len() < entries.capacity() {
        return Ok(());
    }
    let next_cap = if entries.capacity() == 0 {
        4.min(page_size)
    } else {
        (entries.capacity() * 2).min(page_size)
    };
    let extra = next_cap.saturating_sub(entries.capacity());
    budget.charge(extra * size_of::<PendingSlotChange>())?;
    entries.reserve_exact(next_cap - entries.len());
    Ok(())
}

pub(crate) fn build_pending_slot_change(
    view: &View,
    plugin_names: &[SharedName],
    change: &Change,
    budget: &mut ResultBudget,
) -> Result<PendingSlotChange, Error> {
    let reg = view.registry();
    let source_canonical_row = canonical_row_for_handle(view, change.form)?;
    let form = view
        .forms()
        .get(source_canonical_row)
        .ok_or(Error::StaleHandle)?;
    let entry = reg.form(change.form).map_err(|_| Error::StaleHandle)?;
    let source_form_type = form_type_summary(&entry.type_state, budget)?;
    let source_editor_id = proven_edid_for_form(reg, form.winner, budget)?;
    let before = build_target_ref(view, plugin_names, change.before, budget)?;
    let after = build_target_ref(view, plugin_names, change.after, budget)?;
    Ok(PendingSlotChange {
        source_canonical_row,
        source_handle: change.form,
        source_version: change.version,
        source_namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
        source_namespace_class: entry.target_class,
        source_local_id: entry.stable_key.local().raw(),
        source_form_type,
        source_scope: form.scope,
        source_editor_id,
        slot_index: change.index,
        file_offset: change.file_offset,
        before,
        after,
    })
}

fn build_target_ref(
    view: &View,
    plugin_names: &[SharedName],
    slot: Slot,
    budget: &mut ResultBudget,
) -> Result<PendingTargetRef, Error> {
    filtered_target_ref(view, plugin_names, slot, budget, |_, _, _| true)?.ok_or(Error::StaleHandle)
}

pub(crate) fn filtered_target_ref(
    view: &View,
    plugin_names: &[SharedName],
    slot: Slot,
    budget: &mut ResultBudget,
    accept: impl FnOnce(SlotTargetOrigin, &str, FourCc) -> bool,
) -> Result<Option<PendingTargetRef>, Error> {
    let reg = view.registry();
    match slot.target {
        Target::Physical(vh) => {
            let ver = reg.version(vh).map_err(|_| Error::StaleHandle)?;
            let handle = ver.form_handle;
            let entry = reg.form(handle).map_err(|_| Error::StaleHandle)?;
            if !accept(
                SlotTargetOrigin::Physical,
                entry.stable_key.namespace().canonical_name(),
                ver.record_type(),
            ) {
                return Ok(None);
            }
            let row = canonical_row_for_handle(view, handle)?;
            let form = view.forms().get(row).ok_or(Error::StaleHandle)?;
            let editor_id = proven_edid_for_version(ver, budget)?;
            Ok(Some(PendingTargetRef {
                raw: slot.raw,
                origin: SlotTargetOrigin::Physical,
                handle: Some(handle),
                version: Some(vh),
                canonical_row: Some(row),
                namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
                namespace_class: entry.target_class,
                local_id: entry.stable_key.local().raw(),
                record_type: ver.record_type(),
                scope: Some(form.scope),
                usage: Some(map_usage(&form.usage)),
                editor_id,
            }))
        }
        Target::Builtin(builtin) => {
            let namespace = builtin_fallout4_namespace();
            if !accept(SlotTargetOrigin::Builtin, &namespace, builtin.kind()) {
                return Ok(None);
            }
            Ok(Some(PendingTargetRef {
                raw: slot.raw,
                origin: SlotTargetOrigin::Builtin,
                handle: None,
                version: None,
                canonical_row: None,
                namespace,
                namespace_class: FormNamespaceClass::Regular,
                local_id: builtin.numeric_id(),
                record_type: builtin.kind(),
                scope: None,
                usage: None,
                editor_id: ProvenEditorIdStatus::BuiltinProfile(builtin.editor_id()),
            }))
        }
    }
}
