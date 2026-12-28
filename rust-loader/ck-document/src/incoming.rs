use crate::catalog::normalize_namespace_filter;
use crate::command::Error;
use crate::document::{Document, IncomingContext};
use crate::inspector::{map_usage, UsageEvidenceStatus};
use crate::read_model::{
    form_type_summary, proven_edid_for_form, FormTypeSummary, ProvenEditorIdStatus, ResultBudget,
    SharedName, MAX_RESULT_ALLOCATION_BYTES,
};
use crate::selection::{
    canonical_row_for_handle, resolve_selection_by_key, shared_plugin_name,
    validate_selection_in_view, FormSelection,
};
use crate::types::DocumentRevision;
use ck_edit::Change;
use ck_keys::FormNamespaceClass;
use ck_masters::NamePolicyVersion;
use ck_session::{Form, Slot, View};
use ck_store::{FormHandle, VersionHandle, WinnerOutcome};
use ck_validate::Scope;
use std::mem::size_of;

pub const DEFAULT_INCOMING_PAGE_SIZE: usize = 100;
pub const MAX_INCOMING_PAGE_SIZE: usize = 256;
pub const DEFAULT_INCOMING_FORM_CANDIDATES: usize = 8_192;
pub const MAX_INCOMING_FORM_CANDIDATES_PER_CALL: usize = 8_192;
pub const DEFAULT_INCOMING_SLOTS_SCANNED: usize = 8_192;
pub const MAX_INCOMING_SLOTS_PER_CALL: usize = 8_192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncomingReferenceCoverage {
    PartialPhysicalFlst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncomingScanStatus {
    Complete,
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingQuery {
    pub source_namespace: Option<String>,
    pub page_size: usize,
    pub max_form_candidates: usize,
    pub max_slots_scanned: usize,
}

impl Default for IncomingQuery {
    fn default() -> Self {
        Self {
            source_namespace: None,
            page_size: DEFAULT_INCOMING_PAGE_SIZE,
            max_form_candidates: DEFAULT_INCOMING_FORM_CANDIDATES,
            max_slots_scanned: DEFAULT_INCOMING_SLOTS_SCANNED,
        }
    }
}

impl IncomingQuery {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_source_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.source_namespace = Some(namespace.into());
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size;
        self
    }

    pub fn with_max_form_candidates(mut self, max_form_candidates: usize) -> Self {
        self.max_form_candidates = max_form_candidates;
        self
    }

    pub fn with_max_slots_scanned(mut self, max_slots_scanned: usize) -> Self {
        self.max_slots_scanned = max_slots_scanned;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedIncomingFilter {
    source_namespace: Option<String>,
}

struct NormalizedIncomingQuery {
    filter: NormalizedIncomingFilter,
    page_size: usize,
    max_form_candidates: usize,
    max_slots_scanned: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct IncomingTargetKey {
    handle: FormHandle,
    canonical_row: usize,
    namespace: SharedName,
    namespace_class: FormNamespaceClass,
    local_id: u32,
}

#[derive(Debug, Clone)]
pub struct IncomingCursor {
    revision: DocumentRevision,
    target: IncomingTargetKey,
    filter: NormalizedIncomingFilter,
    next_row: usize,
    next_slot_index: usize,
    cumulative_returned: usize,
    cumulative_forms_scanned: usize,
    cumulative_slots_scanned: usize,
}

impl IncomingCursor {
    pub fn generation(&self) -> u64 {
        self.revision.generation()
    }

    pub fn edit_sequence(&self) -> u64 {
        self.revision.edit_sequence()
    }

    pub fn target_handle(&self) -> FormHandle {
        self.target.handle
    }

    pub fn target_canonical_row(&self) -> usize {
        self.target.canonical_row
    }

    pub fn target_namespace(&self) -> &str {
        self.target.namespace.as_str()
    }

    pub fn target_namespace_shared(&self) -> &SharedName {
        &self.target.namespace
    }

    pub fn target_namespace_class(&self) -> FormNamespaceClass {
        self.target.namespace_class
    }

    pub fn target_local_id(&self) -> u32 {
        self.target.local_id
    }

    pub fn next_row(&self) -> usize {
        self.next_row
    }

    pub fn next_slot_index(&self) -> usize {
        self.next_slot_index
    }

    pub fn cumulative_returned(&self) -> usize {
        self.cumulative_returned
    }

    pub fn cumulative_forms_scanned(&self) -> usize {
        self.cumulative_forms_scanned
    }

    pub fn cumulative_slots_scanned(&self) -> usize {
        self.cumulative_slots_scanned
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingTargetSummary {
    pub handle: FormHandle,
    pub canonical_row: usize,
    pub namespace: SharedName,
    pub namespace_class: FormNamespaceClass,
    pub local_id: u32,
    pub form_type: FormTypeSummary,
    pub scope: Scope,
    pub winner: WinnerOutcome,
    pub usage: UsageEvidenceStatus,
    pub editor_id: ProvenEditorIdStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingReference {
    pub source_canonical_row: usize,
    pub source_handle: FormHandle,
    pub source_namespace: SharedName,
    pub source_namespace_class: FormNamespaceClass,
    pub source_local_id: u32,
    pub source_scope: Scope,
    pub source_winner_plugin: Option<SharedName>,
    pub source_editor_id: ProvenEditorIdStatus,
    pub slot_index: usize,
    pub original_raw: u32,
    pub effective_raw: u32,
    pub is_modified: bool,
    pub target_version: VersionHandle,
}

#[derive(Debug, Clone)]
pub struct IncomingReferencesPage {
    pub revision: DocumentRevision,
    pub coverage: IncomingReferenceCoverage,
    pub scan_status: IncomingScanStatus,
    pub target: IncomingTargetSummary,
    pub references: Vec<IncomingReference>,
    pub total_forms_in_document: usize,
    pub start_row: usize,
    pub start_slot_index: usize,
    pub next_row: usize,
    pub next_slot_index: usize,
    pub forms_scanned: usize,
    pub slots_scanned: usize,
    pub cumulative_returned: usize,
    pub cumulative_forms_scanned: usize,
    pub cumulative_slots_scanned: usize,
    pub exhausted: bool,
    pub next_cursor: Option<IncomingCursor>,
    pub result_bytes: usize,
}

impl Document {
    pub fn incoming_references(
        &self,
        revision: &DocumentRevision,
        target: FormHandle,
        query: &IncomingQuery,
        cursor: Option<&IncomingCursor>,
    ) -> Result<IncomingReferencesPage, Error> {
        self.incoming_references_with_budget(
            revision,
            target,
            query,
            cursor,
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }

    pub(crate) fn incoming_references_with_budget(
        &self,
        revision: &DocumentRevision,
        target: FormHandle,
        query: &IncomingQuery,
        cursor: Option<&IncomingCursor>,
        budget_limit: usize,
    ) -> Result<IncomingReferencesPage, Error> {
        self.run_incoming(revision, query, cursor, budget_limit, |ctx| {
            canonical_row_for_handle(ctx.view, target)
        })
    }

    pub fn incoming_references_for_selection(
        &self,
        revision: &DocumentRevision,
        selection: &FormSelection,
        query: &IncomingQuery,
        cursor: Option<&IncomingCursor>,
    ) -> Result<IncomingReferencesPage, Error> {
        self.run_incoming(
            revision,
            query,
            cursor,
            MAX_RESULT_ALLOCATION_BYTES,
            |ctx| validate_selection_in_view(ctx.view, &ctx.revision, selection),
        )
    }

    pub fn incoming_references_for_selected(
        &self,
        revision: &DocumentRevision,
        query: &IncomingQuery,
        cursor: Option<&IncomingCursor>,
    ) -> Result<IncomingReferencesPage, Error> {
        self.run_incoming(
            revision,
            query,
            cursor,
            MAX_RESULT_ALLOCATION_BYTES,
            |ctx| {
                let selection = ctx.selected.ok_or(Error::NoSelection)?;
                validate_selection_in_view(ctx.view, &ctx.revision, selection)
            },
        )
    }

    pub fn incoming_references_by_key(
        &self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
        query: &IncomingQuery,
        cursor: Option<&IncomingCursor>,
    ) -> Result<IncomingReferencesPage, Error> {
        self.run_incoming(
            revision,
            query,
            cursor,
            MAX_RESULT_ALLOCATION_BYTES,
            |ctx| {
                let selection = resolve_selection_by_key(
                    ctx.view,
                    ctx.plugin_names,
                    ctx.revision.clone(),
                    namespace,
                    local_id,
                )?;
                Ok(selection.canonical_row())
            },
        )
    }

    fn run_incoming(
        &self,
        revision: &DocumentRevision,
        query: &IncomingQuery,
        cursor: Option<&IncomingCursor>,
        budget_limit: usize,
        resolve_row: impl FnOnce(&IncomingContext<'_>) -> Result<usize, Error>,
    ) -> Result<IncomingReferencesPage, Error> {
        let ctx = self.incoming_context(revision)?;
        let normalized = normalize_incoming_query(query, ctx.view.registry().name_policy())?;
        check_incoming_cursor_revision(&ctx.revision, cursor)?;
        let row = resolve_row(&ctx)?;
        query_incoming_references_for_row(
            ctx.view,
            ctx.plugin_names,
            ctx.revision,
            ctx.changes,
            row,
            normalized,
            cursor,
            budget_limit,
        )
    }
}

fn normalize_incoming_query(
    query: &IncomingQuery,
    name_policy: NamePolicyVersion,
) -> Result<NormalizedIncomingQuery, Error> {
    if query.page_size == 0 || query.page_size > MAX_INCOMING_PAGE_SIZE {
        return Err(Error::InvalidQuery(format!(
            "page_size must be in 1..={MAX_INCOMING_PAGE_SIZE}"
        )));
    }
    if query.max_form_candidates == 0
        || query.max_form_candidates > MAX_INCOMING_FORM_CANDIDATES_PER_CALL
    {
        return Err(Error::InvalidQuery(format!(
            "max_form_candidates must be in 1..={MAX_INCOMING_FORM_CANDIDATES_PER_CALL}"
        )));
    }
    if query.max_slots_scanned == 0 || query.max_slots_scanned > MAX_INCOMING_SLOTS_PER_CALL {
        return Err(Error::InvalidQuery(format!(
            "max_slots_scanned must be in 1..={MAX_INCOMING_SLOTS_PER_CALL}"
        )));
    }
    let source_namespace = query
        .source_namespace
        .as_deref()
        .map(|raw| normalize_namespace_filter(raw, name_policy))
        .transpose()?;
    Ok(NormalizedIncomingQuery {
        filter: NormalizedIncomingFilter { source_namespace },
        page_size: query.page_size,
        max_form_candidates: query.max_form_candidates,
        max_slots_scanned: query.max_slots_scanned,
    })
}

fn check_incoming_cursor_revision(
    current_revision: &DocumentRevision,
    cursor: Option<&IncomingCursor>,
) -> Result<(), Error> {
    if let Some(c) = cursor {
        if !current_revision.matches(&c.revision) {
            return Err(Error::StaleCursor);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn query_incoming_references_for_row(
    view: &View,
    plugin_names: &[SharedName],
    current_revision: DocumentRevision,
    changes: &[Change],
    target_row: usize,
    normalized: NormalizedIncomingQuery,
    cursor: Option<&IncomingCursor>,
    budget_limit: usize,
) -> Result<IncomingReferencesPage, Error> {
    check_incoming_cursor_revision(&current_revision, cursor)?;
    let reg = view.registry();
    let forms = view.forms();
    let mut budget = ResultBudget::new(budget_limit);
    budget.charge(size_of::<IncomingReferencesPage>())?;
    let target = build_target_summary(view, plugin_names, target_row, &mut budget)?;
    let target_key = IncomingTargetKey {
        handle: target.handle,
        canonical_row: target.canonical_row,
        namespace: target.namespace.clone(),
        namespace_class: target.namespace_class,
        local_id: target.local_id,
    };
    let (window_start, window_end) = resolve_source_window(view, &normalized.filter);
    if let Some(c) = cursor {
        if c.target != target_key || c.filter != normalized.filter {
            return Err(Error::CursorFilterMismatch);
        }
        if c.next_row < window_start || c.next_row > window_end {
            return Err(Error::StaleCursor);
        }
        if c.next_row == window_end {
            if c.next_slot_index != 0 {
                return Err(Error::StaleCursor);
            }
        } else {
            let slot_len = view.slots_at(c.next_row).map_or(0, |s| s.len());
            if c.next_slot_index > slot_len {
                return Err(Error::StaleCursor);
            }
        }
    }
    let (
        start_row,
        start_slot_index,
        prev_cumulative_returned,
        prev_cumulative_forms,
        prev_cumulative_slots,
    ) = match cursor {
        Some(c) => (
            c.next_row,
            c.next_slot_index,
            c.cumulative_returned,
            c.cumulative_forms_scanned,
            c.cumulative_slots_scanned,
        ),
        None => (window_start, 0, 0, 0, 0),
    };
    let mut row = start_row;
    let mut slot_index = start_slot_index;
    let mut forms_scanned = 0usize;
    let mut slots_scanned = 0usize;
    let mut references: Vec<IncomingReference> = Vec::new();
    while row < window_end
        && references.len() < normalized.page_size
        && forms_scanned < normalized.max_form_candidates
        && slots_scanned < normalized.max_slots_scanned
    {
        let form = &forms[row];
        forms_scanned += 1;
        let base_slots = view.slots_at(row).unwrap_or(&[]);
        if slot_index < base_slots.len() {
            let form_has_changes =
                !changes.is_empty() && changes.iter().any(|c| c.form == form.handle);
            while slot_index < base_slots.len()
                && references.len() < normalized.page_size
                && slots_scanned < normalized.max_slots_scanned
            {
                let current_slot_index = slot_index;
                let original = base_slots[current_slot_index];
                slot_index += 1;
                slots_scanned += 1;
                let pending = if form_has_changes {
                    changes
                        .iter()
                        .find(|c| c.form == form.handle && c.index == current_slot_index)
                } else {
                    None
                };
                let effective = pending.map_or(original, |c| c.after);
                let Some(physical_vh) = effective.target.physical() else {
                    continue;
                };
                let target_ver = reg.version(physical_vh).map_err(|_| Error::StaleHandle)?;
                if target_ver.form_handle != target.handle {
                    continue;
                }
                reserve_reference_slot(&mut references, normalized.page_size, &mut budget)?;
                let reference = build_incoming_reference(
                    view,
                    plugin_names,
                    row,
                    form,
                    current_slot_index,
                    original,
                    effective,
                    pending.is_some(),
                    physical_vh,
                    &mut budget,
                )?;
                references.push(reference);
            }
        }
        if slot_index >= base_slots.len() {
            row += 1;
            slot_index = 0;
        }
    }
    let exhausted = row >= window_end;
    let scan_status = if exhausted {
        IncomingScanStatus::Complete
    } else {
        IncomingScanStatus::Incomplete
    };
    let cumulative_returned = prev_cumulative_returned + references.len();
    let cumulative_forms_scanned = prev_cumulative_forms + forms_scanned;
    let cumulative_slots_scanned = prev_cumulative_slots + slots_scanned;
    let next_cursor = if exhausted {
        None
    } else {
        Some(IncomingCursor {
            revision: current_revision.clone(),
            target: target_key,
            filter: normalized.filter,
            next_row: row,
            next_slot_index: slot_index,
            cumulative_returned,
            cumulative_forms_scanned,
            cumulative_slots_scanned,
        })
    };
    Ok(IncomingReferencesPage {
        revision: current_revision,
        coverage: IncomingReferenceCoverage::PartialPhysicalFlst,
        scan_status,
        target,
        references,
        total_forms_in_document: forms.len(),
        start_row,
        start_slot_index,
        next_row: row,
        next_slot_index: slot_index,
        forms_scanned,
        slots_scanned,
        cumulative_returned,
        cumulative_forms_scanned,
        cumulative_slots_scanned,
        exhausted,
        next_cursor,
        result_bytes: budget.used(),
    })
}

fn resolve_source_window(view: &View, filter: &NormalizedIncomingFilter) -> (usize, usize) {
    let forms = view.forms();
    let Some(ns_canon) = filter.source_namespace.as_deref() else {
        return (0, forms.len());
    };
    let reg = view.registry();
    if !reg
        .plugins()
        .iter()
        .any(|p| p.key.canonical_name() == ns_canon)
    {
        return (forms.len(), forms.len());
    }
    let start = forms.partition_point(|f| {
        reg.form(f.handle)
            .expect("published view form handle")
            .stable_key
            .namespace()
            .canonical_name()
            < ns_canon
    });
    let end = forms.partition_point(|f| {
        reg.form(f.handle)
            .expect("published view form handle")
            .stable_key
            .namespace()
            .canonical_name()
            <= ns_canon
    });
    (start, end)
}

fn reserve_reference_slot(
    references: &mut Vec<IncomingReference>,
    page_size: usize,
    budget: &mut ResultBudget,
) -> Result<(), Error> {
    if references.len() < references.capacity() {
        return Ok(());
    }
    let next_cap = if references.capacity() == 0 {
        4.min(page_size)
    } else {
        (references.capacity() * 2).min(page_size)
    };
    let extra = next_cap.saturating_sub(references.capacity());
    budget.charge(extra * size_of::<IncomingReference>())?;
    references.reserve_exact(next_cap - references.len());
    Ok(())
}

fn build_target_summary(
    view: &View,
    plugin_names: &[SharedName],
    target_row: usize,
    budget: &mut ResultBudget,
) -> Result<IncomingTargetSummary, Error> {
    let reg = view.registry();
    let form = view.forms().get(target_row).ok_or(Error::StaleHandle)?;
    let entry = reg.form(form.handle).map_err(|_| Error::StaleHandle)?;
    let form_type = form_type_summary(&entry.type_state, budget)?;
    let editor_id = proven_edid_for_form(reg, form.winner, budget)?;
    Ok(IncomingTargetSummary {
        handle: form.handle,
        canonical_row: target_row,
        namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
        namespace_class: entry.target_class,
        local_id: entry.stable_key.local().raw(),
        form_type,
        scope: form.scope,
        winner: form.winner,
        usage: map_usage(&form.usage),
        editor_id,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_incoming_reference(
    view: &View,
    plugin_names: &[SharedName],
    source_row: usize,
    form: &Form,
    slot_index: usize,
    original: Slot,
    effective: Slot,
    is_modified: bool,
    target_version: VersionHandle,
    budget: &mut ResultBudget,
) -> Result<IncomingReference, Error> {
    let reg = view.registry();
    let entry = reg.form(form.handle).map_err(|_| Error::StaleHandle)?;
    let source_winner_plugin = form
        .winner
        .active_version()
        .and_then(|vh| reg.version(vh).ok())
        .map(|v| shared_plugin_name(plugin_names, v.plugin_idx));
    let source_editor_id = proven_edid_for_form(reg, form.winner, budget)?;
    Ok(IncomingReference {
        source_canonical_row: source_row,
        source_handle: form.handle,
        source_namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
        source_namespace_class: entry.target_class,
        source_local_id: entry.stable_key.local().raw(),
        source_scope: form.scope,
        source_winner_plugin,
        source_editor_id,
        slot_index,
        original_raw: original.raw,
        effective_raw: effective.raw,
        is_modified,
        target_version,
    })
}
