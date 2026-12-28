use crate::command::Error;
use crate::types::DocumentRevision;
use ck_fields::SchemaCoverage;
use ck_format::FourCc;
use ck_keys::{FormNamespaceClass, LocalFormNumber, StableFormKey, REGULAR_LOCAL_MAX};
use ck_masters::parse_plugin_key;
use ck_session::{Form, View};
use ck_store::{
    AmbiguityReason, ContributionKind, FormEntry, FormHandle, FormRegistry, FormTypeState,
    PluginIdx, VersionParseState, VersionRecord, WinnerOutcome,
};
use ck_validate::Scope;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvenEditorIdStatus {
    Proven(String),
    BuiltinProfile(String),
    Empty,
    Absent,
    UnavailableOpaqueRecord,
    UnavailableNotInSchema,
    UnavailableNoActiveWinner,
}

impl ProvenEditorIdStatus {
    pub fn as_proven_text(&self) -> Option<&str> {
        match self {
            Self::Proven(text) => Some(text.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormTypeSummary {
    Uniform(FourCc),
    Conflicting {
        first_type: FourCc,
        distinct_types: Vec<FourCc>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinnerSummary {
    Active {
        plugin_idx: u16,
        is_override: bool,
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedCatalogFilter {
    namespace: Option<String>,
    record_type: Option<FourCc>,
    scope: Option<CatalogScopeFilter>,
    local_id: Option<u32>,
    editor_id_lower: Option<Vec<u8>>,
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
    pub namespace: String,
    pub namespace_class: FormNamespaceClass,
    pub local_id: u32,
    pub form_type: FormTypeSummary,
    pub internal_version: Option<u16>,
    pub raw_flags: Option<u32>,
    pub scope: Scope,
    pub winner: WinnerSummary,
    pub winner_plugin: Option<String>,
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
}

#[derive(Debug, Clone)]
pub struct FormSelection {
    revision: DocumentRevision,
    handle: FormHandle,
    canonical_row: usize,
    namespace: String,
    namespace_class: FormNamespaceClass,
    local_id: u32,
}

impl FormSelection {
    pub fn revision(&self) -> &DocumentRevision {
        &self.revision
    }

    pub fn generation(&self) -> u64 {
        self.revision.generation()
    }

    pub fn edit_sequence(&self) -> u64 {
        self.revision.edit_sequence()
    }

    pub fn handle(&self) -> FormHandle {
        self.handle
    }

    pub fn canonical_row(&self) -> usize {
        self.canonical_row
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn namespace_class(&self) -> FormNamespaceClass {
        self.namespace_class
    }

    pub fn local_id(&self) -> u32 {
        self.local_id
    }
}

fn validate_filter_text<'a>(
    raw: &'a str,
    label: &str,
    printable_ascii_only: bool,
) -> Result<&'a str, Error> {
    if raw.len() > MAX_FILTER_INPUT_LEN {
        return Err(Error::InvalidQuery(format!(
            "{label} filter exceeds {MAX_FILTER_INPUT_LEN} bytes"
        )));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidQuery(format!(
            "{label} filter cannot be empty"
        )));
    }
    if printable_ascii_only {
        if trimmed.bytes().any(|b| b == 0 || b < 0x20 || b >= 0x7F) {
            return Err(Error::InvalidQuery(format!(
                "{label} filter contains invalid bytes"
            )));
        }
    } else if trimmed.as_bytes().contains(&0) {
        return Err(Error::InvalidQuery(format!(
            "{label} filter cannot contain NUL bytes"
        )));
    }
    Ok(trimmed)
}

fn normalize_query(query: &CatalogQuery) -> Result<NormalizedCatalogQuery, Error> {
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
        .map(|raw| validate_filter_text(raw, "namespace", true).map(str::to_ascii_lowercase))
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
        .map(|raw| {
            validate_filter_text(raw, "editor_id", false)
                .map(|s| s.as_bytes().iter().map(u8::to_ascii_lowercase).collect())
        })
        .transpose()?;
    Ok(NormalizedCatalogQuery {
        filter: NormalizedCatalogFilter {
            namespace,
            record_type: query.record_type,
            scope: query.scope,
            local_id: query.local_id,
            editor_id_lower,
        },
        page_size: query.page_size,
        max_candidates: query.max_candidates,
    })
}

pub(crate) fn form_type_summary(type_state: &FormTypeState) -> FormTypeSummary {
    match type_state {
        FormTypeState::Uniform(ty) => FormTypeSummary::Uniform(*ty),
        FormTypeState::Conflicting {
            first_type,
            distinct_types,
        } => FormTypeSummary::Conflicting {
            first_type: *first_type,
            distinct_types: distinct_types.clone(),
        },
    }
}

pub(crate) fn proven_edid_for_version(ver: &VersionRecord) -> ProvenEditorIdStatus {
    if let Some(edid) = ver.editor_id() {
        if edid.is_empty_text() {
            ProvenEditorIdStatus::Empty
        } else {
            ProvenEditorIdStatus::Proven(String::from_utf8_lossy(edid.text_bytes()).into_owned())
        }
    } else {
        match ver.parse_state {
            VersionParseState::OpaqueRecord { .. } => ProvenEditorIdStatus::UnavailableOpaqueRecord,
            VersionParseState::Parsed {
                schema_coverage: SchemaCoverage::Partial,
                ..
            } => ProvenEditorIdStatus::UnavailableNotInSchema,
            VersionParseState::Parsed {
                schema_coverage: SchemaCoverage::Complete,
                ..
            } => ProvenEditorIdStatus::Absent,
        }
    }
}

pub(crate) fn proven_edid_for_form(
    reg: &FormRegistry,
    winner: WinnerOutcome,
) -> ProvenEditorIdStatus {
    match winner.active_version().and_then(|vh| reg.version(vh).ok()) {
        Some(ver) => proven_edid_for_version(ver),
        None => ProvenEditorIdStatus::UnavailableNoActiveWinner,
    }
}

pub(crate) fn lookup_handle_by_key(
    reg: &FormRegistry,
    namespace: &str,
    local_id: u32,
) -> Result<Option<(FormHandle, PluginIdx, StableFormKey)>, Error> {
    if namespace.len() > MAX_FILTER_INPUT_LEN {
        return Err(Error::InvalidSelection(format!(
            "namespace exceeds {MAX_FILTER_INPUT_LEN} bytes"
        )));
    }
    let trimmed = namespace.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidSelection("namespace cannot be empty".into()));
    }
    if local_id == 0 || local_id > REGULAR_LOCAL_MAX {
        return Err(Error::InvalidSelection(
            "local_id must be in 0x000001..=0xFFFFFF".into(),
        ));
    }
    let plugin_key = parse_plugin_key(trimmed.as_bytes(), reg.name_policy())
        .map_err(|e| Error::InvalidSelection(format!("invalid namespace {trimmed:?}: {e}")))?;
    let Some(plugin) = reg.plugin_by_key(&plugin_key) else {
        return Ok(None);
    };
    let Ok(local) = LocalFormNumber::new(local_id, plugin.slot.class(), reg.key_profile()) else {
        return Ok(None);
    };
    let stable_key = StableFormKey::new(plugin.key.clone(), local);
    let Some(handle) = reg.form_handle_by_stable_key(&stable_key) else {
        return Ok(None);
    };
    Ok(Some((handle, plugin.idx, stable_key)))
}

pub(crate) fn canonical_row_for_key(view: &View, target_key: &StableFormKey) -> Option<usize> {
    let reg = view.registry();
    view.forms()
        .binary_search_by(|form| {
            let entry = reg.form(form.handle).expect("published view form handle");
            entry.stable_key.cmp(target_key)
        })
        .ok()
}

pub(crate) fn canonical_row_for_handle(view: &View, handle: FormHandle) -> Result<usize, Error> {
    let reg = view.registry();
    let entry = reg.form(handle).map_err(|_| Error::StaleHandle)?;
    let row = canonical_row_for_key(view, &entry.stable_key).ok_or(Error::StaleHandle)?;
    if view.forms().get(row).is_some_and(|f| f.handle == handle) {
        Ok(row)
    } else {
        Err(Error::StaleHandle)
    }
}

pub(crate) fn resolve_selection_by_key(
    view: &View,
    revision: DocumentRevision,
    namespace: &str,
    local_id: u32,
) -> Result<FormSelection, Error> {
    let reg = view.registry();
    let (handle, plugin_idx, stable_key) =
        lookup_handle_by_key(reg, namespace, local_id)?.ok_or(Error::FormNotFound)?;
    let canonical_row = canonical_row_for_key(view, &stable_key).ok_or(Error::FormNotFound)?;
    if !view
        .forms()
        .get(canonical_row)
        .is_some_and(|f| f.handle == handle)
    {
        return Err(Error::FormNotFound);
    }
    let plugin = reg.plugin(plugin_idx).ok_or(Error::FormNotFound)?;
    Ok(FormSelection {
        revision,
        handle,
        canonical_row,
        namespace: plugin.key.canonical_name().to_owned(),
        namespace_class: plugin.slot.class(),
        local_id,
    })
}

pub(crate) fn resolve_selection_by_handle(
    view: &View,
    revision: DocumentRevision,
    handle: FormHandle,
) -> Result<FormSelection, Error> {
    let reg = view.registry();
    let canonical_row = canonical_row_for_handle(view, handle)?;
    let entry = reg.form(handle).map_err(|_| Error::StaleHandle)?;
    Ok(FormSelection {
        revision,
        handle,
        canonical_row,
        namespace: entry.stable_key.namespace().canonical_name().to_owned(),
        namespace_class: entry.target_class,
        local_id: entry.stable_key.local().raw(),
    })
}

pub(crate) fn validate_selection_in_view(
    view: &View,
    current_revision: &DocumentRevision,
    selection: &FormSelection,
) -> Result<usize, Error> {
    if !current_revision.matches(&selection.revision) {
        return Err(Error::StaleHandle);
    }
    let row = canonical_row_for_handle(view, selection.handle)?;
    if row != selection.canonical_row {
        return Err(Error::StaleHandle);
    }
    Ok(row)
}

pub(crate) fn query_catalog_page(
    view: &View,
    current_revision: DocumentRevision,
    query: &CatalogQuery,
    cursor: Option<&CatalogCursor>,
) -> Result<CatalogPage, Error> {
    let normalized = normalize_query(query)?;
    let reg = view.registry();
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
    let edid_availability =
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
    let mut rows = Vec::new();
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
        if let Some(needle) = normalized.filter.editor_id_lower.as_deref() {
            let active_ver = form
                .winner
                .active_version()
                .and_then(|vh| reg.version(vh).ok());
            match active_ver.and_then(|v| v.editor_id()) {
                Some(edid) => {
                    if !contains_ascii_ci(edid.text_bytes(), needle) {
                        continue;
                    }
                }
                None => {
                    edid_unavailable_skipped += 1;
                    continue;
                }
            }
        }
        rows.push(build_catalog_row(view, row_index, form, entry));
    }
    let exhausted = pos >= window_end;
    let cumulative_returned = prev_cumulative + rows.len();
    let next_cursor = if exhausted {
        None
    } else {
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
    })
}

fn resolve_scan_window(
    view: &View,
    filter: &NormalizedCatalogFilter,
    edid_availability: EditorIdAvailability,
) -> (usize, usize) {
    let forms = view.forms();
    if filter.editor_id_lower.is_some()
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

fn build_catalog_row(view: &View, row_index: usize, form: &Form, entry: &FormEntry) -> CatalogRow {
    let reg = view.registry();
    let active_idx = reg.active_plugin_idx();
    let structural = match form.winner {
        WinnerOutcome::ActiveWinner { version, .. } => reg.version(version).ok(),
        WinnerOutcome::Deleted { tombstone, .. } => reg.version(tombstone).ok(),
        WinnerOutcome::AllVersionsIgnored { .. }
        | WinnerOutcome::Ambiguous { .. }
        | WinnerOutcome::UnconfirmedPolicy { .. } => None,
    };
    let winner_plugin = structural
        .and_then(|v| reg.plugin(v.plugin_idx))
        .map(|p| p.key.canonical_name().to_owned());
    let (winner, is_active_own) = match form.winner {
        WinnerOutcome::ActiveWinner { .. } => {
            let ver = structural.expect("published view version handle");
            let is_override = !matches!(
                ver.contribution_kind,
                ContributionKind::InitialOwnDefinition
            );
            let is_active_plugin = active_idx == Some(ver.plugin_idx);
            let is_active_own = is_active_plugin
                && ver.namespace_idx == ver.plugin_idx
                && !is_override
                && entry.versions.len() == 1;
            (
                WinnerSummary::Active {
                    plugin_idx: ver.plugin_idx.0,
                    is_override,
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
    CatalogRow {
        canonical_row: row_index,
        handle: form.handle,
        namespace: entry.stable_key.namespace().canonical_name().to_owned(),
        namespace_class: entry.target_class,
        local_id: entry.stable_key.local().raw(),
        form_type: form_type_summary(&entry.type_state),
        internal_version: structural.map(|v| v.raw_header.internal_version),
        raw_flags: structural.map(|v| v.raw_header.flags),
        scope: form.scope,
        winner,
        winner_plugin,
        version_count: entry.versions.len(),
        editor_id: proven_edid_for_form(reg, form.winner),
        slot_count: view.slots_at(row_index).map_or(0, |s| s.len()),
        is_active_own,
    }
}
