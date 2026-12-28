use crate::catalog_cli::{
    format_edid_status, format_namespace_class, format_origin, format_winner_outcome,
    parse_form_spec, parse_fourcc, parse_usize, take_optional_revision,
};
use crate::document_cli::format_scope;
use ck_document::{
    Document, Error, FormSelection, OutgoingCursor, OutgoingQuery, OutgoingReferencesPage,
    OutgoingScanStatus, OutgoingSource, ReferenceOffset, SlotTargetOrigin,
};

#[derive(Default)]
pub struct OutgoingState {
    next: Option<(FormSelection, OutgoingQuery, OutgoingCursor)>,
}

pub fn dispatch(
    doc: &Document,
    state: &mut OutgoingState,
    selected: Option<&FormSelection>,
    tokens: &[String],
) -> Option<Result<Vec<String>, Error>> {
    let cmd = tokens[0].as_str();
    matches!(cmd, "outgoing" | "outgoing-next")
        .then(|| run(doc, state, selected, cmd, &tokens[1..]))
}

fn run(
    doc: &Document,
    state: &mut OutgoingState,
    selected: Option<&FormSelection>,
    cmd: &str,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, args) = take_optional_revision(doc, args)?;
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let saved = if cmd == "outgoing-next" {
        Some(
            state
                .next
                .as_ref()
                .ok_or_else(|| Error::InvalidSelection("no active outgoing cursor".into()))?,
        )
    } else {
        None
    };
    let mut query = saved.map(|(_, q, _)| q.clone()).unwrap_or_default();
    let mut source = saved
        .map(|(s, _, _)| s)
        .or(selected)
        .map(OutgoingSource::Selection)
        .unwrap_or(OutgoingSource::Selected);
    let mut options = args;
    if let Some(first) = args.first() {
        let spec = first.strip_prefix("source=").or_else(|| {
            (first.contains(':')
                && !["ns=", "origin=", "type=", "limit=", "fields="]
                    .iter()
                    .any(|p| first.starts_with(p)))
            .then_some(first.as_str())
        });
        if let Some(spec) = spec {
            let (namespace, local_id) = parse_form_spec(spec)?;
            source = OutgoingSource::Key {
                namespace,
                local_id,
            };
            options = &args[1..];
        }
    }
    for token in options {
        let (k, v) = token
            .split_once('=')
            .ok_or_else(|| Error::InvalidQuery(format!("unexpected outgoing argument {token}")))?;
        match k {
            "ns" => query.filter.target_namespace = Some(v.to_owned()),
            "type" => query.filter.target_type = Some(parse_fourcc(v)?),
            "origin" => {
                query.filter.target_origin = Some(match v {
                    "physical" => SlotTargetOrigin::Physical,
                    "builtin" => SlotTargetOrigin::Builtin,
                    _ => {
                        return Err(Error::InvalidQuery(
                            "origin must be physical or builtin".into(),
                        ))
                    }
                })
            }
            "limit" => query.page_size = parse_usize(v, "limit")?,
            "fields" => query.max_fields_scanned = parse_usize(v, "fields")?,
            _ => return Err(Error::InvalidQuery(format!("unknown outgoing option {k}"))),
        }
    }
    let mut page = doc.outgoing_references(&rev, source, &query, saved.map(|(_, _, c)| c))?;
    let output = format_page(cmd, &page);
    state.next = page.next_cursor.take().map(|c| (page.source, query, c));
    Ok(output)
}

fn format_page(cmd: &str, page: &OutgoingReferencesPage) -> Vec<String> {
    let scan = match page.scan_status {
        OutgoingScanStatus::CompleteProjectedLnam => "complete_projected_lnam",
        OutgoingScanStatus::Incomplete => "incomplete",
        OutgoingScanStatus::Unavailable => "unavailable",
    };
    let source = &page.source;
    let mut out = Vec::with_capacity(page.references.len() + 1);
    out.push(format!("cmd={cmd} status=ok scan_status={scan} coverage={} generation={} edit_sequence={} source={}:{:06X} source_class={} source_row={} winner={} winner_plugin={} projected_slots={} fields={}:{} slots={}:{} returned={} cumulative_returned={} has_more={}",
        format_scope(page.coverage),source.generation(),source.edit_sequence(),source.namespace(),source.local_id(),format_namespace_class(source.namespace_class()),source.canonical_row(),format_winner_outcome(page.winner),
        page.winner_plugin.as_deref().unwrap_or("-"),page.total_projected_slots.map_or_else(||"unknown".into(),|n|n.to_string()),page.start_field,page.next_field,page.start_slot,page.next_slot,page.references.len(),page.cumulative_returned,page.next_cursor.is_some()));
    for r in &page.references {
        let t = &r.target;
        let (space, offset) = match r.offset {
            ReferenceOffset::SourceFile(n) => ("file", n),
            ReferenceOffset::DecodedBody(n) => ("decoded", n),
        };
        out.push(format!("cmd=outgoing_ref field={} slot={} space={space} offset={offset} original_raw={:08X} raw={:08X} modified={} origin={} target={}:{:06X} target_class={} target_type={} target_row={} target_version_slot={} target_edid={}",
            r.field_index,r.slot_index,r.original_raw,t.raw,r.is_modified,format_origin(t.origin),t.namespace,t.local_id,format_namespace_class(t.namespace_class),t.record_type,t.canonical_row.map_or_else(||"-".into(),|r|r.to_string()),t.version.map_or_else(||"-".into(),|v|v.slot_index().to_string()),format_edid_status(&t.editor_id)));
    }
    out
}
