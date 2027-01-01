use crate::command::Error;
use crate::document::{Document, OpenState};
use crate::read_model::MAX_RESULT_ALLOCATION_BYTES;
use crate::read_model::{
    form_type_summary, proven_edid_for_form, FormTypeSummary, ProvenEditorIdStatus, ResultBudget,
    SharedName,
};
use crate::selection::{canonical_row_for_key, shared_plugin_name};
use crate::typed_inspector::decode_version_typed_output;
use crate::types::DocumentRevision;
use ck_fields::{TypedEditorId, TypedRecordKind};
use ck_format::FourCc;
use ck_keys::{FormNamespaceClass, LocalFormNumber, StableFormKey, REGULAR_LOCAL_MAX};
use ck_masters::NamePolicyVersion;
use ck_session::{Form, View};
use ck_store::{
    AmbiguityReason, ContributionKind, FormEntry, FormHandle, FormTypeState, WinnerOutcome,
};
use ck_validate::Scope;
use std::mem::size_of;

pub const DEFAULT_CATALOG_PAGE_SIZE: usize = 100;
pub const MAX_CATALOG_PAGE_SIZE: usize = 256;
pub const MAX_CATALOG_CANDIDATES_PER_CALL: usize = 8_192;
pub const MAX_FILTER_INPUT_LEN: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogScopeFilter {
    PartialFormList,
    NativeOnly,
    Inactive,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorIdAvailability {
    UnavailableNoProvenEditorIds,
    ProvenSchemaOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveWinnerKind {
    OwnDefinition,
    OverrideOfOwnDefinition,
    InjectedDefinition,
    OverrideOfInjected { injector_plugin_idx: u16 },
    UnverifiedForeign,
    DuplicateInSamePlugin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinnerSummary {
    Active {
        plugin_idx: u16,
        kind: ActiveWinnerKind,
        is_active_plugin: bool,
    },
    Deleted {
        plugin_idx: u16,
    },
    AllVersionsIgnored {
        contribution_count: usize,
    },
    Ambiguous {
        reason: AmbiguityReason,
        contribution_count: usize,
    },
    UnconfirmedPolicy {
        contribution_count: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogQuery {
    pub namespace: Option<String>,
    pub record_type: Option<FourCc>,
    pub scope: Option<CatalogScopeFilter>,
    pub local_id: Option<u32>,
    pub editor_id: Option<String>,
    pub page_size: usize,
    pub max_candidates: usize,
}

impl Default for CatalogQuery {
    fn default() -> Self {
        Self {
            namespace: None,
            record_type: None,
            scope: None,
            local_id: None,
            editor_id: None,
            page_size: DEFAULT_CATALOG_PAGE_SIZE,
            max_candidates: MAX_CATALOG_CANDIDATES_PER_CALL,
        }
    }
}

impl CatalogQuery {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    pub fn with_record_type(mut self, record_type: FourCc) -> Self {
        self.record_type = Some(record_type);
        self
    }

    pub fn with_scope(mut self, scope: CatalogScopeFilter) -> Self {
        self.scope = Some(scope);
        self
    }

    pub fn with_local_id(mut self, local_id: u32) -> Self {
        self.local_id = Some(local_id);
        self
    }

    pub fn with_editor_id(mut self, editor_id: impl Into<String>) -> Self {
        self.editor_id = Some(editor_id.into());
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size;
        self
    }

    pub fn with_max_candidates(mut self, max_candidates: usize) -> Self {
        self.max_candidates = max_candidates;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorIdMatch {
    Contains,
    Exact,
    Prefix,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogSearch {
    pub winner_plugin: Option<String>,
    pub editor_id_match: Option<EditorIdMatch>,
}

impl Document {
    pub fn catalog_page_with_search(
        &self,
        revision: &DocumentRevision,
        query: &CatalogQuery,
        search: &CatalogSearch,
        cursor: Option<&CatalogCursor>,
    ) -> Result<CatalogPage, Error> {
        self.search_catalog_with_budget(
            revision,
            query,
            search,
            cursor,
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }

    pub(crate) fn search_catalog_with_budget(
        &self,
        revision: &DocumentRevision,
        query: &CatalogQuery,
        search: &CatalogSearch,
        cursor: Option<&CatalogCursor>,
        budget_limit: usize,
    ) -> Result<CatalogPage, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        query_catalog_page(state, self.revision(), query, search, cursor, budget_limit)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedCatalogFilter {
    namespace: Option<String>,
    record_type: Option<FourCc>,
    scope: Option<CatalogScopeFilter>,
    local_id: Option<u32>,
    editor_id_lower: Option<Vec<u8>>,
    search: CatalogSearch,
}

struct NormalizedCatalogQuery {
    filter: NormalizedCatalogFilter,
    page_size: usize,
    max_candidates: usize,
}

#[derive(Debug, Clone)]
pub struct CatalogCursor {
    revision: DocumentRevision,
    filter: NormalizedCatalogFilter,
    next_position: usize,
    cumulative_returned: usize,
}

impl CatalogCursor {
    pub fn generation(&self) -> u64 {
        self.revision.generation()
    }

    pub fn edit_sequence(&self) -> u64 {
        self.revision.edit_sequence()
    }

    pub fn next_position(&self) -> usize {
        self.next_position
    }

    pub fn cumulative_returned(&self) -> usize {
        self.cumulative_returned
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRow {
    pub canonical_row: usize,
    pub handle: FormHandle,
    pub namespace: SharedName,
    pub namespace_class: FormNamespaceClass,
    pub local_id: u32,
    pub form_type: FormTypeSummary,
    pub internal_version: Option<u16>,
    pub raw_flags: Option<u32>,
    pub scope: Scope,
    pub winner: WinnerSummary,
    pub winner_plugin: Option<SharedName>,
    pub version_count: usize,
    pub editor_id: ProvenEditorIdStatus,
    pub slot_count: usize,
    pub is_active_own: bool,
}

#[derive(Debug, Clone)]
pub struct CatalogPage {
    pub revision: DocumentRevision,
    pub rows: Vec<CatalogRow>,
    pub total_forms_in_document: usize,
    pub start_position: usize,
    pub next_position: usize,
    pub candidates_scanned: usize,
    pub cumulative_returned: usize,
    pub edid_availability: EditorIdAvailability,
    pub edid_unavailable_skipped: usize,
    pub exhausted: bool,
    pub next_cursor: Option<CatalogCursor>,
    pub result_bytes: usize,
}

pub(crate) fn normalize_namespace_filter(
    raw: &str,
    name_policy: NamePolicyVersion,
) -> Result<String, Error> {
    if raw.len() > MAX_FILTER_INPUT_LEN {
        return Err(Error::InvalidQuery(format!(
            "namespace filter exceeds {MAX_FILTER_INPUT_LEN} bytes"
        )));
    }
    if raw.is_empty() {
        return Err(Error::InvalidQuery(
            "namespace filter cannot be empty".into(),
        ));
    }
    if raw.bytes().any(|b| b == 0 || b < 0x20 || b >= 0x7F) {
        return Err(Error::InvalidQuery(
            "namespace filter contains invalid bytes".into(),
        ));
    }
    Ok(match name_policy {
        NamePolicyVersion::AsciiCaseInsensitiveV1 => raw.to_ascii_lowercase(),
        NamePolicyVersion::ExactAsciiV1 => raw.to_owned(),
    })
}

fn normalize_editor_id_filter(raw: &str) -> Result<Vec<u8>, Error> {
    if raw.len() > MAX_FILTER_INPUT_LEN {
        return Err(Error::InvalidQuery(format!(
            "editor_id filter exceeds {MAX_FILTER_INPUT_LEN} bytes"
        )));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidQuery(
            "editor_id filter cannot be empty".into(),
        ));
    }
    if trimmed.as_bytes().contains(&0) {
        return Err(Error::InvalidQuery(
            "editor_id filter cannot contain NUL bytes".into(),
        ));
    }
    Ok(trimmed
        .as_bytes()
        .iter()
        .map(u8::to_ascii_lowercase)
        .collect())
}

fn normalize_query(
    search: &CatalogSearch,
    query: &CatalogQuery,
    name_policy: NamePolicyVersion,
) -> Result<NormalizedCatalogQuery, Error> {
    if query.page_size == 0 || query.page_size > MAX_CATALOG_PAGE_SIZE {
        return Err(Error::InvalidQuery(format!(
            "page_size must be in 1..={MAX_CATALOG_PAGE_SIZE}"
        )));
    }
    if query.max_candidates == 0 || query.max_candidates > MAX_CATALOG_CANDIDATES_PER_CALL {
        return Err(Error::InvalidQuery(format!(
            "max_candidates must be in 1..={MAX_CATALOG_CANDIDATES_PER_CALL}"
        )));
    }
    let namespace = query
        .namespace
        .as_deref()
        .map(|raw| normalize_namespace_filter(raw, name_policy))
        .transpose()?;
    if let Some(local_id) = query.local_id {
        if local_id == 0 || local_id > REGULAR_LOCAL_MAX {
            return Err(Error::InvalidQuery(
                "local_id filter must be in 0x000001..=0xFFFFFF".into(),
            ));
        }
    }
    let editor_id_lower = query
        .editor_id
        .as_deref()
        .map(normalize_editor_id_filter)
        .transpose()?;
    if search.editor_id_match.is_some() && editor_id_lower.is_none() {
        return Err(Error::InvalidQuery("EDID match mode requires edid".into()));
    }
    let winner_plugin = search
        .winner_plugin
        .as_deref()
        .map(|name| {
            normalize_namespace_filter(name, name_policy)
                .map_err(|_| Error::InvalidQuery("invalid winner plugin name".into()))
        })
        .transpose()?;
    Ok(NormalizedCatalogQuery {
        filter: NormalizedCatalogFilter {
            namespace,
            record_type: query.record_type,
            scope: query.scope,
            local_id: query.local_id,
            editor_id_lower,
            search: CatalogSearch {
                winner_plugin,
                editor_id_match: search.editor_id_match,
            },
        },
        page_size: query.page_size,
        max_candidates: query.max_candidates,
    })
}

fn query_catalog_page(
    state: &OpenState,
    current_revision: DocumentRevision,
    query: &CatalogQuery,
    search: &CatalogSearch,
    cursor: Option<&CatalogCursor>,
    budget_limit: usize,
) -> Result<CatalogPage, Error> {
    let view = &state.view;
    let plugin_names = &state.plugin_names;
    let reg = view.registry();
    let normalized = normalize_query(search, query, reg.name_policy())?;
    let forms = view.forms();
    if let Some(c) = cursor {
        if !current_revision.matches(&c.revision) {
            return Err(Error::StaleCursor);
        }
        if c.filter != normalized.filter {
            return Err(Error::CursorFilterMismatch);
        }
        if c.next_position > forms.len() {
            return Err(Error::StaleCursor);
        }
    }
    let mut budget = ResultBudget::new(budget_limit);
    budget.charge(size_of::<CatalogPage>())?;
    let mut edid_availability =
        if reg.edid_exact_keys_sorted().is_empty() && reg.empty_edid_versions().is_empty() {
            EditorIdAvailability::UnavailableNoProvenEditorIds
        } else {
            EditorIdAvailability::ProvenSchemaOnly
        };
    let (window_start, window_end) =
        resolve_scan_window(view, &normalized.filter, edid_availability);
    let (start_position, prev_cumulative) = match cursor {
        Some(c) => (
            c.next_position.max(window_start).min(window_end),
            c.cumulative_returned,
        ),
        None => (window_start, 0),
    };
    let mut pos = start_position;
    let mut candidates_scanned = 0usize;
    let mut edid_unavailable_skipped = 0usize;
    let mut rows: Vec<CatalogRow> = Vec::new();
    while pos < window_end
        && rows.len() < normalized.page_size
        && candidates_scanned < normalized.max_candidates
    {
        let form = &forms[pos];
        let row_index = pos;
        pos += 1;
        candidates_scanned += 1;
        if let Some(wanted_scope) = normalized.filter.scope {
            if !scope_matches(form.scope, wanted_scope) {
                continue;
            }
        }
        let entry = reg.form(form.handle).expect("published view form handle");
        if let Some(wanted_local) = normalized.filter.local_id {
            if entry.stable_key.local().raw() != wanted_local {
                continue;
            }
        }
        if let Some(wanted_type) = normalized.filter.record_type {
            if !type_matches(&entry.type_state, wanted_type) {
                continue;
            }
        }
        let active = form
            .winner
            .active_version()
            .and_then(|vh| reg.version(vh).ok());
        if let Some(name) = normalized.filter.search.winner_plugin.as_deref() {
            if matches!(form.scope, Scope::Inactive)
                || active
                    .and_then(|v| reg.plugin(v.plugin_idx))
                    .map(|p| p.key.canonical_name())
                    != Some(name)
            {
                continue;
            }
        }
        let mut typed = None;
        if let Some(needle) = normalized.filter.editor_id_lower.as_deref() {
            let mode = search.editor_id_match;
            let registered = active.and_then(|v| v.editor_id());
            if registered.is_none()
                && mode.is_some()
                && !matches!(form.scope, Scope::Inactive | Scope::Blocked)
            {
                if let Some(ver) = active {
                    typed = typed_editor_id(state, ver)?;
                }
            }
            let Some(bytes) = registered
                .map(|id| id.text_bytes())
                .or_else(|| typed.as_ref().map(TypedEditorId::text_bytes))
            else {
                edid_unavailable_skipped += 1;
                continue;
            };
            edid_availability = EditorIdAvailability::ProvenSchemaOnly;
            let matches = match mode.unwrap_or(EditorIdMatch::Contains) {
                EditorIdMatch::Contains => contains_ascii_ci(bytes, needle),
                EditorIdMatch::Exact => bytes.eq_ignore_ascii_case(needle),
                EditorIdMatch::Prefix => bytes
                    .get(..needle.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(needle)),
            };
            if !matches {
                continue;
            }
        }
        reserve_row_slot(&mut rows, normalized.page_size, &mut budget)?;
        let mut row = build_catalog_row(view, plugin_names, row_index, form, entry, &mut budget)?;
        if let Some(id) = typed {
            budget.charge(id.text_len())?;
            row.editor_id = ProvenEditorIdStatus::Proven(id.text_utf8().unwrap().to_owned());
        }
        rows.push(row);
    }
    let exhausted = pos >= window_end;
    let cumulative_returned = prev_cumulative + rows.len();
    let next_cursor = if exhausted {
        None
    } else {
        budget.charge(normalized.filter.namespace.as_ref().map_or(0, String::len))?;
        budget.charge(
            normalized
                .filter
                .editor_id_lower
                .as_ref()
                .map_or(0, Vec::len),
        )?;
        budget.charge(
            normalized
                .filter
                .search
                .winner_plugin
                .as_ref()
                .map_or(0, String::len),
        )?;
        Some(CatalogCursor {
            revision: current_revision.clone(),
            filter: normalized.filter,
            next_position: pos,
            cumulative_returned,
        })
    };
    Ok(CatalogPage {
        revision: current_revision,
        rows,
        total_forms_in_document: forms.len(),
        start_position,
        next_position: pos,
        candidates_scanned,
        cumulative_returned,
        edid_availability,
        edid_unavailable_skipped,
        exhausted,
        next_cursor,
        result_bytes: budget.used(),
    })
}

fn reserve_row_slot(
    rows: &mut Vec<CatalogRow>,
    page_size: usize,
    budget: &mut ResultBudget,
) -> Result<(), Error> {
    if rows.len() < rows.capacity() {
        return Ok(());
    }
    let next_cap = if rows.capacity() == 0 {
        4.min(page_size)
    } else {
        (rows.capacity() * 2).min(page_size)
    };
    let extra = next_cap.saturating_sub(rows.capacity());
    budget.charge(extra * size_of::<CatalogRow>())?;
    rows.reserve_exact(next_cap - rows.len());
    Ok(())
}

fn resolve_scan_window(
    view: &View,
    filter: &NormalizedCatalogFilter,
    edid_availability: EditorIdAvailability,
) -> (usize, usize) {
    let forms = view.forms();
    if filter.search.editor_id_match.is_none()
        && filter.editor_id_lower.is_some()
        && edid_availability == EditorIdAvailability::UnavailableNoProvenEditorIds
    {
        return (forms.len(), forms.len());
    }
    let Some(ns_canon) = filter.namespace.as_deref() else {
        return (0, forms.len());
    };
    let reg = view.registry();
    let Some(plugin) = reg
        .plugins()
        .iter()
        .find(|p| p.key.canonical_name() == ns_canon)
    else {
        return (forms.len(), forms.len());
    };
    if let Some(local_id) = filter.local_id {
        let Ok(local) = LocalFormNumber::new(local_id, plugin.slot.class(), reg.key_profile())
        else {
            return (forms.len(), forms.len());
        };
        let stable_key = StableFormKey::new(plugin.key.clone(), local);
        if reg.form_handle_by_stable_key(&stable_key).is_none() {
            return (forms.len(), forms.len());
        }
        return match canonical_row_for_key(view, &stable_key) {
            Some(row) => (row, row + 1),
            None => (forms.len(), forms.len()),
        };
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

fn scope_matches(scope: Scope, filter: CatalogScopeFilter) -> bool {
    match filter {
        CatalogScopeFilter::PartialFormList => matches!(scope, Scope::PartialFormList),
        CatalogScopeFilter::NativeOnly => matches!(scope, Scope::NativeOnly { .. }),
        CatalogScopeFilter::Inactive => matches!(scope, Scope::Inactive),
        CatalogScopeFilter::Blocked => matches!(scope, Scope::Blocked),
    }
}

fn type_matches(type_state: &FormTypeState, wanted: FourCc) -> bool {
    match type_state {
        FormTypeState::Uniform(ty) => *ty == wanted,
        FormTypeState::Conflicting { distinct_types, .. } => distinct_types.contains(&wanted),
    }
}

fn contains_ascii_ci(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if needle_lower.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle_lower.len()).any(|window| {
        window
            .iter()
            .zip(needle_lower.iter())
            .all(|(&h, &n)| h.to_ascii_lowercase() == n)
    })
}

fn classify_active_winner_kind(kind: ContributionKind) -> ActiveWinnerKind {
    match kind {
        ContributionKind::InitialOwnDefinition => ActiveWinnerKind::OwnDefinition,
        ContributionKind::OverrideOfOwnDefinition => ActiveWinnerKind::OverrideOfOwnDefinition,
        ContributionKind::InjectedDefinition => ActiveWinnerKind::InjectedDefinition,
        ContributionKind::OverrideOfInjected { injector } => ActiveWinnerKind::OverrideOfInjected {
            injector_plugin_idx: injector.0,
        },
        ContributionKind::UnverifiedForeignContribution => ActiveWinnerKind::UnverifiedForeign,
        ContributionKind::DuplicateInSamePlugin { .. } => ActiveWinnerKind::DuplicateInSamePlugin,
    }
}

fn build_catalog_row(
    view: &View,
    plugin_names: &[SharedName],
    row_index: usize,
    form: &Form,
    entry: &FormEntry,
    budget: &mut ResultBudget,
) -> Result<CatalogRow, Error> {
    let reg = view.registry();
    let active_idx = reg.active_plugin_idx();
    let structural = match form.winner {
        WinnerOutcome::ActiveWinner { version, .. } => reg.version(version).ok(),
        WinnerOutcome::Deleted { tombstone, .. } => reg.version(tombstone).ok(),
        WinnerOutcome::AllVersionsIgnored { .. }
        | WinnerOutcome::Ambiguous { .. }
        | WinnerOutcome::UnconfirmedPolicy { .. } => None,
    };
    let winner_plugin = structural.map(|v| shared_plugin_name(plugin_names, v.plugin_idx));
    let (winner, is_active_own) = match form.winner {
        WinnerOutcome::ActiveWinner { .. } => {
            let ver = structural.expect("published view version handle");
            let kind = classify_active_winner_kind(ver.contribution_kind);
            let is_active_plugin = active_idx == Some(ver.plugin_idx);
            let is_active_own = is_active_plugin
                && ver.namespace_idx == ver.plugin_idx
                && kind == ActiveWinnerKind::OwnDefinition
                && entry.versions.len() == 1;
            (
                WinnerSummary::Active {
                    plugin_idx: ver.plugin_idx.0,
                    kind,
                    is_active_plugin,
                },
                is_active_own,
            )
        }
        WinnerOutcome::Deleted { .. } => {
            let ver = structural.expect("published view tombstone handle");
            (
                WinnerSummary::Deleted {
                    plugin_idx: ver.plugin_idx.0,
                },
                false,
            )
        }
        WinnerOutcome::AllVersionsIgnored {
            contribution_count, ..
        } => (
            WinnerSummary::AllVersionsIgnored { contribution_count },
            false,
        ),
        WinnerOutcome::Ambiguous {
            reason,
            contribution_count,
            ..
        } => (
            WinnerSummary::Ambiguous {
                reason,
                contribution_count,
            },
            false,
        ),
        WinnerOutcome::UnconfirmedPolicy {
            contribution_count, ..
        } => (
            WinnerSummary::UnconfirmedPolicy { contribution_count },
            false,
        ),
    };
    let form_type = form_type_summary(&entry.type_state, budget)?;
    let editor_id = proven_edid_for_form(reg, form.winner, budget)?;
    Ok(CatalogRow {
        canonical_row: row_index,
        handle: form.handle,
        namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
        namespace_class: entry.target_class,
        local_id: entry.stable_key.local().raw(),
        form_type,
        internal_version: structural.map(|v| v.raw_header.internal_version),
        raw_flags: structural.map(|v| v.raw_header.flags),
        scope: form.scope,
        winner,
        winner_plugin,
        version_count: entry.versions.len(),
        editor_id,
        slot_count: view.slots_at(row_index).map_or(0, |s| s.len()),
        is_active_own,
    })
}

fn typed_editor_id(
    state: &OpenState,
    ver: &ck_store::VersionRecord,
) -> Result<Option<TypedEditorId>, Error> {
    if !matches!(
        ver.record_type(),
        ck_fields::FOURCC_GLOB | ck_fields::FOURCC_KYWD
    ) || ver.raw_header.internal_version != 131
        || ver.is_compressed
        || ver.payload_span.len > 4096
    {
        return Ok(None);
    }
    let mut scratch = ResultBudget::new(MAX_RESULT_ALLOCATION_BYTES);
    let output = match decode_version_typed_output(
        state,
        ver,
        MAX_RESULT_ALLOCATION_BYTES,
        &mut scratch,
        "missing catalog winner pin",
    ) {
        Ok(value) => value,
        Err(Error::MalformedRecord(e))
            if !matches!(e.kind, crate::TypedRecordErrorKind::SourceBindingMismatch) =>
        {
            return Ok(None)
        }
        Err(e) => return Err(e),
    };
    let name = match output.fields {
        TypedRecordKind::GlobV131(fields) => fields.edid,
        TypedRecordKind::KywdV131(fields) => fields.edid,
        _ => None,
    };
    Ok(name.filter(|id| id.nul_terminated() && !id.has_interior_nul() && id.is_utf8_valid()))
}
