use crate::document_cli::{format_scope, parse_revision};
use ck_document::{
    ActiveWinnerKind, CatalogCursor, CatalogPage, CatalogQuery, CatalogRow, CatalogScopeFilter,
    CatalogSearch, Document, EditorIdAvailability, EditorIdMatch, Error, FormInspector,
    FormNamespaceClass, FormSelection, FormTypeSummary, FourCc, InspectorProjection,
    ProvenEditorIdStatus, SemanticActionStatus, SemanticUnsupportedReason, SlotRange,
    SlotTargetOrigin, VersionParseState, WinnerOutcome, WinnerSummary,
    DEFAULT_INSPECTOR_SLOT_LIMIT,
};

#[derive(Default)]
pub struct CatalogScriptState {
    last_query: Option<(CatalogQuery, CatalogSearch)>,
    last_cursor: Option<CatalogCursor>,
    last_selection: Option<FormSelection>,
}

impl CatalogScriptState {
    pub fn last_selection(&self) -> Option<&FormSelection> {
        self.last_selection.as_ref()
    }
}

pub fn dispatch(
    doc: &mut Document,
    state: &mut CatalogScriptState,
    tokens: &[String],
) -> Option<Result<Vec<String>, Error>> {
    match tokens[0].as_str() {
        "catalog" => Some(run_catalog(doc, state, &tokens[1..])),
        "next" => Some(run_next(doc, state, &tokens[1..])),
        "select" => Some(run_select(doc, state, &tokens[1..])),
        "inspect" => Some(run_inspect(doc, state, &tokens[1..])),
        _ => None,
    }
}

fn run_catalog(
    doc: &Document,
    state: &mut CatalogScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    let mut query = CatalogQuery::default();
    let mut search = CatalogSearch::default();
    apply_query_args(&mut query, &mut search, rest)?;
    let page = doc.catalog_page_with_search(&rev, &query, &search, None)?;
    state.last_query = Some((query, search));
    state.last_cursor = page.next_cursor.clone();
    Ok(format_catalog_page("catalog", &page))
}

fn run_next(
    doc: &Document,
    state: &mut CatalogScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    let cursor = state
        .last_cursor
        .clone()
        .ok_or_else(|| Error::InvalidSelection("no active catalog cursor".into()))?;
    let (mut query, mut search) = state.last_query.clone().unwrap_or_default();
    apply_query_args(&mut query, &mut search, rest)?;
    let page = doc.catalog_page_with_search(&rev, &query, &search, Some(&cursor))?;
    state.last_cursor = page.next_cursor.clone();
    Ok(format_catalog_page("next", &page))
}

fn run_select(
    doc: &mut Document,
    state: &mut CatalogScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    if rest.len() != 1 {
        return Err(Error::InvalidSelection(
            "usage: select [<gen>:<seq>] <namespace>:<local_hex>".into(),
        ));
    }
    let (ns, local_id) = parse_form_spec(&rest[0])?;
    let selection = doc.select_form(&rev, ns, local_id)?;
    state.last_selection = Some(selection.clone());
    Ok(vec![format!(
        "cmd=select status=ok generation={} edit_sequence={} row={} form={}:{:06X} class={}",
        selection.generation(),
        selection.edit_sequence(),
        selection.canonical_row(),
        selection.namespace(),
        selection.local_id(),
        format_namespace_class(selection.namespace_class())
    )])
}

fn run_inspect(
    doc: &Document,
    state: &CatalogScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, mut rest) = take_optional_revision(doc, args)?;
    let mut form_spec: Option<&str> = None;
    if let Some(first) = rest.first() {
        if !is_inspect_option(first) && first.contains(':') {
            form_spec = Some(first.as_str());
            rest = &rest[1..];
        }
    }
    let mut offset = 0usize;
    let mut limit = DEFAULT_INSPECTOR_SLOT_LIMIT;
    for arg in rest {
        let (key, value) = arg
            .split_once('=')
            .ok_or_else(|| Error::InvalidQuery(format!("unexpected inspect arg {arg}")))?;
        match key {
            "offset" => offset = parse_usize(value, "offset")?,
            "limit" => limit = parse_usize(value, "limit")?,
            _ => return Err(Error::InvalidQuery(format!("unknown inspect option {key}"))),
        }
    }
    let slot_range = SlotRange::new(offset, limit);
    let inspector = if let Some(spec) = form_spec {
        let (ns, local_id) = parse_form_spec(spec)?;
        let selection = doc.resolve_selection_by_key(&rev, ns, local_id)?;
        doc.inspect_selection(&rev, &selection, slot_range)?
    } else if let Some(selection) = &state.last_selection {
        doc.inspect_selection(&rev, selection, slot_range)?
    } else {
        doc.inspect_selected(&rev, slot_range)?
    };
    Ok(format_inspector(&inspector))
}

fn is_inspect_option(token: &str) -> bool {
    !token.contains(':') && (token.starts_with("offset=") || token.starts_with("limit="))
}

pub(crate) fn take_optional_revision<'a>(
    doc: &Document,
    args: &'a [String],
) -> Result<(ck_document::DocumentRevision, &'a [String]), Error> {
    if let Some(first) = args.first() {
        if is_revision_token(first) {
            let rev = parse_revision(doc, first)?;
            return Ok((rev, &args[1..]));
        }
    }
    Ok((doc.revision(), args))
}

fn is_revision_token(token: &str) -> bool {
    if token.contains('=') {
        return false;
    }
    let Some((left, right)) = token.split_once(':') else {
        return false;
    };
    !left.is_empty()
        && !right.is_empty()
        && left.bytes().all(|b| b.is_ascii_digit())
        && right.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn parse_form_spec(spec: &str) -> Result<(&str, u32), Error> {
    let (ns, local_str) = spec
        .split_once(':')
        .ok_or_else(|| Error::InvalidSelection(format!("invalid form spec {spec}")))?;
    let trimmed = local_str
        .strip_prefix("0x")
        .or_else(|| local_str.strip_prefix("0X"))
        .unwrap_or(local_str);
    let local_id = u32::from_str_radix(trimmed, 16)
        .map_err(|_| Error::InvalidSelection(format!("invalid local id {local_str}")))?;
    Ok((ns, local_id))
}

fn apply_query_args(
    query: &mut CatalogQuery,
    search: &mut CatalogSearch,
    args: &[String],
) -> Result<(), Error> {
    for arg in args {
        let (key, value) = arg
            .split_once('=')
            .ok_or_else(|| Error::InvalidQuery(format!("unexpected catalog arg {arg}")))?;
        match key {
            "winner" => search.winner_plugin = Some(value.to_owned()),
            "mode" => {
                search.editor_id_match = Some(match value {
                    "exact" => EditorIdMatch::Exact,
                    "prefix" => EditorIdMatch::Prefix,
                    "contains" => EditorIdMatch::Contains,
                    _ => return Err(Error::InvalidQuery("invalid EDID match mode".into())),
                })
            }
            "ns" => query.namespace = Some(value.to_owned()),
            "type" => query.record_type = Some(parse_fourcc(value)?),
            "scope" => query.scope = Some(parse_scope_filter(value)?),
            "local" => query.local_id = Some(parse_hex_u32(value, "local")?),
            "edid" => query.editor_id = Some(value.to_owned()),
            "limit" => query.page_size = parse_usize(value, "limit")?,
            "candidates" => query.max_candidates = parse_usize(value, "candidates")?,
            _ => return Err(Error::InvalidQuery(format!("unknown catalog option {key}"))),
        }
    }
    Ok(())
}

pub(crate) fn parse_fourcc(value: &str) -> Result<FourCc, Error> {
    let bytes = value.as_bytes();
    if bytes.len() != 4 || !bytes.iter().all(|b| (0x20..=0x7E).contains(b)) {
        return Err(Error::InvalidQuery(format!("invalid FourCC {value:?}")));
    }
    Ok(FourCc([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn parse_scope_filter(value: &str) -> Result<CatalogScopeFilter, Error> {
    match value.to_ascii_lowercase().as_str() {
        "partial_flst" | "partialformlist" => Ok(CatalogScopeFilter::PartialFormList),
        "native_only" | "nativeonly" => Ok(CatalogScopeFilter::NativeOnly),
        "inactive" => Ok(CatalogScopeFilter::Inactive),
        "blocked" => Ok(CatalogScopeFilter::Blocked),
        _ => Err(Error::InvalidQuery(format!(
            "unknown scope filter {value:?}"
        ))),
    }
}

fn parse_hex_u32(value: &str, label: &str) -> Result<u32, Error> {
    let trimmed = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value);
    u32::from_str_radix(trimmed, 16)
        .map_err(|_| Error::InvalidQuery(format!("invalid {label} hex {value:?}")))
}

pub(crate) fn parse_usize(value: &str, label: &str) -> Result<usize, Error> {
    value
        .parse::<usize>()
        .map_err(|_| Error::InvalidQuery(format!("invalid {label} {value:?}")))
}

fn format_catalog_page(cmd: &str, page: &CatalogPage) -> Vec<String> {
    let mut lines = Vec::with_capacity(page.rows.len() + 1);
    lines.push(format!(
        "cmd={cmd} status=ok generation={} edit_sequence={} total_forms={} start={} next={} scanned={} returned={} cumulative={} has_more={} edid_availability={} edid_unavailable_skipped={}",
        page.revision.generation(),
        page.revision.edit_sequence(),
        page.total_forms_in_document,
        page.start_position,
        page.next_position,
        page.candidates_scanned,
        page.rows.len(),
        page.cumulative_returned,
        !page.exhausted,
        format_edid_availability(page.edid_availability),
        page.edid_unavailable_skipped
    ));
    for row in &page.rows {
        lines.push(format_catalog_row(row));
    }
    lines
}

fn format_catalog_row(row: &CatalogRow) -> String {
    let version = row
        .internal_version
        .map_or_else(|| "-".into(), |v| v.to_string());
    let flags = row
        .raw_flags
        .map_or_else(|| "-".into(), |f| format!("{f:08X}"));
    let winner_plugin = row.winner_plugin.as_deref().unwrap_or("-");
    format!(
        "cmd=catalog_row row={} form={}:{:06X} class={} type={} version={} flags={} scope={} winner={} winner_plugin={} versions={} edid={} slots={} active_own={}",
        row.canonical_row,
        row.namespace,
        row.local_id,
        format_namespace_class(row.namespace_class),
        format_form_type(&row.form_type),
        version,
        flags,
        format_scope(row.scope),
        format_winner_summary(row.winner),
        winner_plugin,
        row.version_count,
        format_edid_status(&row.editor_id),
        row.slot_count,
        row.is_active_own
    )
}

fn format_inspector(info: &FormInspector) -> Vec<String> {
    let mut lines = Vec::new();
    let winner_plugin = info.winner_source_plugin.as_deref().unwrap_or("-");
    let raw_id = info
        .winner_raw_form_id
        .map_or_else(|| "-".into(), |id| format!("{id:08X}"));
    let version = info
        .winner_internal_version
        .map_or_else(|| "-".into(), |v| v.to_string());
    let flags = info
        .winner_flags
        .map_or_else(|| "-".into(), |f| format!("{:08X}", f.raw));
    lines.push(format!(
        "cmd=inspect status=ok generation={} edit_sequence={} row={} form={}:{:06X} class={} type={} scope={} winner={} winner_plugin={} raw_id={} internal_version={} flags={} edid={} versions={} projection={} replace_list_slot={} duplicate_form={} delete_form={} remove_override={}",
        info.revision.generation(),
        info.revision.edit_sequence(),
        info.canonical_row,
        info.namespace,
        info.local_id,
        format_namespace_class(info.namespace_class),
        format_form_type(&info.form_type),
        format_scope(info.scope),
        format_winner_outcome(info.winner),
        winner_plugin,
        raw_id,
        version,
        flags,
        format_edid_status(&info.editor_id),
        info.total_versions,
        format_action(info.capabilities.inspect_projection),
        format_action(info.capabilities.replace_list_slot),
        format_action(info.capabilities.duplicate_form),
        format_action(info.capabilities.delete_form),
        format_action(info.capabilities.remove_override)
    ));
    for (idx, ver) in info.versions.iter().enumerate() {
        lines.push(format!(
            "cmd=inspect_version index={} plugin={} load_order={} active_plugin={} winner={} tombstone={} raw_id={:08X} type={} version={} flags={:08X} deleted={} ignored={} compressed={} contribution={:?} parse_state={} edid={}",
            idx,
            ver.plugin_name,
            ver.load_order_index,
            ver.is_active_plugin,
            ver.is_winner,
            ver.is_tombstone,
            ver.raw_form_id,
            ver.record_type,
            ver.internal_version,
            ver.flags.raw,
            ver.flags.deleted,
            ver.flags.ignored,
            ver.is_compressed,
            ver.contribution_kind,
            format_parse_state(ver.parse_state),
            format_edid_status(&ver.editor_id)
        ));
    }
    match &info.projection {
        InspectorProjection::PartialFormList(flst) => {
            lines.push(format!(
                "cmd=inspect_slots total={} offset={} returned={} has_more={} modified={}",
                flst.total_slots,
                flst.offset,
                flst.slots.len(),
                flst.has_more,
                flst.modified_slot_count
            ));
            for slot in &flst.slots {
                lines.push(format!(
                    "cmd=inspect_slot index={} raw={:08X} original_raw={:08X} modified={} target={}:{:06X} type={} origin={} edid={}",
                    slot.index,
                    slot.effective_raw,
                    slot.original_raw,
                    slot.is_modified,
                    slot.target_namespace,
                    slot.target_local_id,
                    slot.target_type,
                    format_origin(slot.target_origin),
                    format_edid_status(&slot.target_editor_id)
                ));
            }
        }
        InspectorProjection::NativeOnlyOpaque {
            record_type,
            internal_version,
            reason,
        } => {
            lines.push(format!(
                "cmd=inspect_projection status=unsupported kind=native_only_opaque type={} version={} reason={}",
                record_type, internal_version, reason
            ));
        }
        InspectorProjection::Inactive { reason, .. } => {
            lines.push(format!(
                "cmd=inspect_projection status=unavailable kind=inactive reason={reason}"
            ));
        }
        InspectorProjection::Blocked { reason } => {
            lines.push(format!(
                "cmd=inspect_projection status=unavailable kind=blocked reason={reason}"
            ));
        }
    }
    lines
}

pub(crate) fn format_namespace_class(class: FormNamespaceClass) -> &'static str {
    match class {
        FormNamespaceClass::Regular => "regular",
        FormNamespaceClass::Light => "light",
    }
}

pub(crate) fn format_form_type(ty: &FormTypeSummary) -> String {
    match ty {
        FormTypeSummary::Uniform(fourcc) => fourcc.to_string(),
        FormTypeSummary::Conflicting {
            first_type,
            distinct_types,
            total_distinct_types,
            truncated,
        } => {
            let names: Vec<String> = distinct_types.iter().map(ToString::to_string).collect();
            if *truncated {
                format!(
                    "Conflicting({first_type};{};total={total_distinct_types},truncated=true)",
                    names.join(",")
                )
            } else {
                format!("Conflicting({first_type};{})", names.join(","))
            }
        }
    }
}

fn format_edid_availability(avail: EditorIdAvailability) -> &'static str {
    match avail {
        EditorIdAvailability::UnavailableNoProvenEditorIds => "unavailable_no_proven_edids",
        EditorIdAvailability::ProvenSchemaOnly => "proven_schema_only",
    }
}

pub(crate) fn format_edid_status(status: &ProvenEditorIdStatus) -> String {
    match status {
        ProvenEditorIdStatus::Proven(text) => format!("proven({text:?})"),
        ProvenEditorIdStatus::BuiltinProfile(text) => format!("builtin_profile({text:?})"),
        ProvenEditorIdStatus::Empty => "empty".into(),
        ProvenEditorIdStatus::Absent => "absent".into(),
        ProvenEditorIdStatus::UnavailableOpaqueRecord => "unavailable(opaque_record)".into(),
        ProvenEditorIdStatus::UnavailableNotInSchema => "unavailable(not_in_schema)".into(),
        ProvenEditorIdStatus::UnavailableNoActiveWinner => "unavailable(no_active_winner)".into(),
    }
}

fn format_winner_summary(winner: WinnerSummary) -> String {
    match winner {
        WinnerSummary::Active { kind, .. } => match kind {
            ActiveWinnerKind::OwnDefinition => "ActiveOwn".into(),
            ActiveWinnerKind::OverrideOfOwnDefinition => "ActiveOverride".into(),
            ActiveWinnerKind::InjectedDefinition => "ActiveInjected".into(),
            ActiveWinnerKind::OverrideOfInjected { .. } => "ActiveOverrideOfInjected".into(),
            ActiveWinnerKind::UnverifiedForeign => "ActiveUnverifiedForeign".into(),
            ActiveWinnerKind::DuplicateInSamePlugin => "ActiveDuplicateInPlugin".into(),
        },
        WinnerSummary::Deleted { .. } => "Deleted".into(),
        WinnerSummary::AllVersionsIgnored { .. } => "AllVersionsIgnored".into(),
        WinnerSummary::Ambiguous { reason, .. } => format!("Ambiguous({reason:?})"),
        WinnerSummary::UnconfirmedPolicy { .. } => "UnconfirmedPolicy".into(),
    }
}

pub(crate) fn format_winner_outcome(winner: WinnerOutcome) -> String {
    match winner {
        WinnerOutcome::ActiveWinner { .. } => "ActiveWinner".into(),
        WinnerOutcome::Deleted { .. } => "Deleted".into(),
        WinnerOutcome::AllVersionsIgnored { .. } => "AllVersionsIgnored".into(),
        WinnerOutcome::Ambiguous { reason, .. } => format!("Ambiguous({reason:?})"),
        WinnerOutcome::UnconfirmedPolicy { .. } => "UnconfirmedPolicy".into(),
    }
}

fn format_parse_state(state: VersionParseState) -> String {
    match state {
        VersionParseState::Parsed {
            known_field_count,
            opaque_field_count,
            ..
        } => format!("Parsed(known={known_field_count},opaque={opaque_field_count})"),
        VersionParseState::OpaqueRecord { reason } => format!("Opaque({reason:?})"),
    }
}

pub(crate) fn format_origin(origin: SlotTargetOrigin) -> &'static str {
    match origin {
        SlotTargetOrigin::Physical => "physical",
        SlotTargetOrigin::Builtin => "builtin",
    }
}

fn format_action(status: SemanticActionStatus) -> String {
    match status {
        SemanticActionStatus::Supported => "supported".into(),
        SemanticActionStatus::Unsupported(reason) => {
            format!("unsupported({})", format_unsupported_reason(reason))
        }
    }
}

fn format_unsupported_reason(reason: SemanticUnsupportedReason) -> &'static str {
    match reason {
        SemanticUnsupportedReason::NativeOnlyOpaqueRecord => "native_only_opaque",
        SemanticUnsupportedReason::InactiveWinner => "inactive_winner",
        SemanticUnsupportedReason::BlockedValidation => "blocked_validation",
        SemanticUnsupportedReason::NoActivePlugin => "no_active_plugin",
        SemanticUnsupportedReason::NotActiveOwnDefinition => "not_active_own_definition",
        SemanticUnsupportedReason::IncompleteSchemaOrFlags => "incomplete_schema_or_flags",
        SemanticUnsupportedReason::NoSlotsToReplace => "no_slots_to_replace",
        SemanticUnsupportedReason::UsageNotRebuildable => "usage_not_rebuildable",
        SemanticUnsupportedReason::UnsupportedRemap => "unsupported_remap",
        SemanticUnsupportedReason::IncompleteDependencies => "incomplete_dependencies",
    }
}

#[cfg(test)]
#[path = "../tests/c29/fixture.rs"]
mod fixture;

#[test]
fn register_c29_memory_script() {
    use ck_document::{CancelControl, OpenRequest, PluginInput};
    let mut d = Document::new(Default::default());
    let inputs = fixture::files()
        .into_iter()
        .map(|(name, data)| PluginInput::from_memory(name, data, name == "M29.esp"))
        .collect();
    d.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    let mut state = CatalogScriptState::default();
    let mut lines = Vec::new();
    for line in fixture::SCRIPT.lines() {
        let (fail, cmd) = line
            .strip_prefix("expect_err ")
            .map_or((false, line), |s| (true, s));
        let tokens = cmd
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let before = d.status();
        let result = dispatch(&mut d, &mut state, &tokens).unwrap();
        if !cmd.starts_with("select ") {
            assert_eq!(before, d.status());
        }
        if fail {
            if cmd.contains("bad") || cmd.starts_with("catalog") {
                assert!(matches!(result, Err(Error::InvalidQuery(_))));
            } else {
                assert!(matches!(result, Err(Error::CursorFilterMismatch)));
            }
        } else {
            lines.extend(result.unwrap());
        }
    }
    fixture::verify(&lines);
}
