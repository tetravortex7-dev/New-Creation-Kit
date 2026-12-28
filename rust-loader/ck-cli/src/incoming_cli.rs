use crate::catalog_cli::{
    format_edid_status, format_form_type, format_namespace_class, format_winner_outcome,
    parse_form_spec, parse_usize, take_optional_revision,
};
use crate::document_cli::format_scope;
use ck_document::{
    Document, Error, FormSelection, IncomingCursor, IncomingQuery, IncomingReference,
    IncomingReferenceCoverage, IncomingReferencesPage, IncomingScanStatus, UsageEvidenceStatus,
};

#[derive(Default)]
pub struct IncomingScriptState {
    last_target: Option<FormSelection>,
    last_query: Option<IncomingQuery>,
    last_cursor: Option<IncomingCursor>,
}

pub fn dispatch(
    doc: &Document,
    state: &mut IncomingScriptState,
    last_selection: Option<&FormSelection>,
    tokens: &[String],
) -> Option<Result<Vec<String>, Error>> {
    match tokens[0].as_str() {
        "incoming" => Some(run_incoming(doc, state, last_selection, &tokens[1..])),
        "incoming-next" => Some(run_incoming_next(doc, state, &tokens[1..])),
        _ => None,
    }
}

fn run_incoming(
    doc: &Document,
    state: &mut IncomingScriptState,
    last_selection: Option<&FormSelection>,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, mut rest) = take_optional_revision(doc, args)?;
    let mut form_spec: Option<&str> = None;
    if let Some(first) = rest.first() {
        if !is_incoming_option(first) && first.contains(':') {
            form_spec = Some(first.as_str());
            rest = &rest[1..];
        }
    }
    let mut query = IncomingQuery::default();
    apply_incoming_query_args(&mut query, rest)?;
    let (page, target_selection) = if let Some(spec) = form_spec {
        let (ns, local_id) = parse_form_spec(spec)?;
        let page = doc.incoming_references_by_key(&rev, ns, local_id, &query, None)?;
        let target_sel = doc.resolve_selection_by_key(&rev, ns, local_id)?;
        (page, target_sel)
    } else if let Some(sel) = last_selection {
        let page = doc.incoming_references_for_selection(&rev, sel, &query, None)?;
        (page, sel.clone())
    } else {
        let page = doc.incoming_references_for_selected(&rev, &query, None)?;
        let target_sel = doc
            .current_selection()?
            .cloned()
            .ok_or(Error::NoSelection)?;
        (page, target_sel)
    };
    state.last_target = Some(target_selection);
    state.last_query = Some(query);
    state.last_cursor = page.next_cursor.clone();
    Ok(format_incoming_page("incoming", &page))
}

fn run_incoming_next(
    doc: &Document,
    state: &mut IncomingScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, mut rest) = take_optional_revision(doc, args)?;
    let mut form_spec: Option<&str> = None;
    if let Some(first) = rest.first() {
        if !is_incoming_option(first) && first.contains(':') {
            form_spec = Some(first.as_str());
            rest = &rest[1..];
        }
    }
    let cursor = state
        .last_cursor
        .clone()
        .ok_or_else(|| Error::InvalidSelection("no active incoming cursor".into()))?;
    let mut query = state.last_query.clone().unwrap_or_default();
    apply_incoming_query_args(&mut query, rest)?;
    let page = if let Some(spec) = form_spec {
        let (ns, local_id) = parse_form_spec(spec)?;
        doc.incoming_references_by_key(&rev, ns, local_id, &query, Some(&cursor))?
    } else if let Some(sel) = &state.last_target {
        doc.incoming_references_for_selection(&rev, sel, &query, Some(&cursor))?
    } else {
        doc.incoming_references_for_selected(&rev, &query, Some(&cursor))?
    };
    state.last_cursor = page.next_cursor.clone();
    Ok(format_incoming_page("incoming-next", &page))
}

fn is_incoming_option(token: &str) -> bool {
    !token.contains(':')
        && (token.starts_with("ns=")
            || token.starts_with("limit=")
            || token.starts_with("forms=")
            || token.starts_with("slots="))
}

fn apply_incoming_query_args(query: &mut IncomingQuery, args: &[String]) -> Result<(), Error> {
    for arg in args {
        let (key, value) = arg
            .split_once('=')
            .ok_or_else(|| Error::InvalidQuery(format!("unexpected incoming arg {arg}")))?;
        match key {
            "ns" => query.source_namespace = Some(value.to_owned()),
            "limit" => query.page_size = parse_usize(value, "limit")?,
            "forms" => query.max_form_candidates = parse_usize(value, "forms")?,
            "slots" => query.max_slots_scanned = parse_usize(value, "slots")?,
            _ => {
                return Err(Error::InvalidQuery(format!(
                    "unknown incoming option {key}"
                )))
            }
        }
    }
    Ok(())
}

fn format_incoming_page(cmd: &str, page: &IncomingReferencesPage) -> Vec<String> {
    let mut lines = Vec::with_capacity(page.references.len() + 1);
    lines.push(format!(
        "cmd={cmd} status=ok coverage={} scan_status={} generation={} edit_sequence={} target={}:{:06X} target_row={} target_class={} target_type={} target_scope={} target_winner={} target_usage={} target_edid={} total_forms={} start={}:{} next={}:{} forms_scanned={} slots_scanned={} returned={} cumulative_returned={} cumulative_forms_scanned={} cumulative_slots_scanned={} has_more={}",
        format_coverage(page.coverage),
        format_scan_status(page.scan_status),
        page.revision.generation(),
        page.revision.edit_sequence(),
        page.target.namespace,
        page.target.local_id,
        page.target.canonical_row,
        format_namespace_class(page.target.namespace_class),
        format_form_type(&page.target.form_type),
        format_scope(page.target.scope),
        format_winner_outcome(page.target.winner),
        format_usage_status(page.target.usage),
        format_edid_status(&page.target.editor_id),
        page.total_forms_in_document,
        page.start_row,
        page.start_slot_index,
        page.next_row,
        page.next_slot_index,
        page.forms_scanned,
        page.slots_scanned,
        page.references.len(),
        page.cumulative_returned,
        page.cumulative_forms_scanned,
        page.cumulative_slots_scanned,
        !page.exhausted
    ));
    for reference in &page.references {
        lines.push(format_incoming_reference(reference));
    }
    lines
}

fn format_incoming_reference(reference: &IncomingReference) -> String {
    let winner_plugin = reference.source_winner_plugin.as_deref().unwrap_or("-");
    format!(
        "cmd=incoming_ref source_row={} source={}:{:06X} source_class={} source_scope={} source_winner_plugin={} source_edid={} slot={} raw={:08X} original_raw={:08X} modified={}",
        reference.source_canonical_row,
        reference.source_namespace,
        reference.source_local_id,
        format_namespace_class(reference.source_namespace_class),
        format_scope(reference.source_scope),
        winner_plugin,
        format_edid_status(&reference.source_editor_id),
        reference.slot_index,
        reference.effective_raw,
        reference.original_raw,
        reference.is_modified
    )
}

fn format_coverage(coverage: IncomingReferenceCoverage) -> &'static str {
    match coverage {
        IncomingReferenceCoverage::PartialPhysicalFlst => "partial_physical_flst",
    }
}

fn format_scan_status(status: IncomingScanStatus) -> &'static str {
    match status {
        IncomingScanStatus::Complete => "complete",
        IncomingScanStatus::Incomplete => "incomplete",
    }
}

pub(crate) fn format_usage_status(usage: UsageEvidenceStatus) -> String {
    match usage {
        UsageEvidenceStatus::NotSupplied => "not_supplied".into(),
        UsageEvidenceStatus::NoIdentity => "no_identity".into(),
        UsageEvidenceStatus::Unavailable => "unavailable".into(),
        UsageEvidenceStatus::Partial => "partial".into(),
        UsageEvidenceStatus::KnownRows(n) => format!("known_rows({n})"),
        UsageEvidenceStatus::Deleted => "deleted".into(),
        UsageEvidenceStatus::Destroyed => "destroyed".into(),
    }
}
