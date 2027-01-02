use crate::catalog_cli::{
    format_edid_status, format_form_type, format_namespace_class, format_origin, parse_usize,
    take_optional_revision,
};
use crate::document_cli::format_scope;
use crate::incoming_cli::format_usage_status;
use ck_document::{
    AllPendingChangesCursor, AllPendingChangesQuery, Document, Error, KywdField, PendingChange,
    PendingChangesCoverage, PendingChangesCursor, PendingChangesPage, PendingChangesQuery,
    PendingScope, PendingSlotChange, Scope, UsageEvidenceStatus,
};

#[derive(Default)]
pub struct PendingChangesScriptState {
    last_query: Option<PendingChangesQuery>,
    last_cursor: Option<PendingChangesCursor>,
    all: Option<(AllPendingChangesQuery, AllPendingChangesCursor)>,
}

pub fn dispatch(
    doc: &Document,
    state: &mut PendingChangesScriptState,
    tokens: &[String],
) -> Option<Result<Vec<String>, Error>> {
    match tokens[0].as_str() {
        "changes-all" | "changes-all-next" => Some(run_all(doc, state, tokens)),
        "changes" => Some(run_changes(doc, state, &tokens[1..])),
        "changes-next" => Some(run_changes_next(doc, state, &tokens[1..])),
        _ => None,
    }
}

fn run_changes(
    doc: &Document,
    state: &mut PendingChangesScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    let mut query = PendingChangesQuery::default();
    apply_pending_changes_query_args(&mut query, rest)?;
    let page = doc.pending_changes(&rev, &query, None)?;
    state.last_query = Some(query);
    state.last_cursor = page.next_cursor.clone();
    Ok(format_pending_changes_page("changes", &page))
}

fn run_changes_next(
    doc: &Document,
    state: &mut PendingChangesScriptState,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let cursor = state
        .last_cursor
        .clone()
        .ok_or_else(|| Error::InvalidSelection("no active pending changes cursor".into()))?;
    let mut query = state.last_query.clone().unwrap_or_default();
    apply_pending_changes_query_args(&mut query, rest)?;
    let page = doc.pending_changes(&rev, &query, Some(&cursor))?;
    state.last_cursor = page.next_cursor.clone();
    Ok(format_pending_changes_page("changes-next", &page))
}

fn apply_pending_changes_query_args(
    query: &mut PendingChangesQuery,
    args: &[String],
) -> Result<(), Error> {
    for arg in args {
        let (key, value) = arg
            .split_once('=')
            .ok_or_else(|| Error::InvalidQuery(format!("unexpected changes arg {arg}")))?;
        match key {
            "ns" => query.namespace = Some(value.to_owned()),
            "limit" => query.page_size = parse_usize(value, "limit")?,
            _ => return Err(Error::InvalidQuery(format!("unknown changes option {key}"))),
        }
    }
    Ok(())
}

fn format_pending_changes_page(cmd: &str, page: &PendingChangesPage) -> Vec<String> {
    let mut lines = Vec::with_capacity(page.changes.len() + 1);
    let active_plugin = page.active_plugin.as_deref().unwrap_or("-");
    lines.push(format!(
        "cmd={cmd} status=ok coverage={} generation={} edit_sequence={} dirty={} active_plugin={} changed_forms={} changed_slots={} start={} next={} returned={} cumulative_returned={} has_more={}",
        format_coverage(page.coverage),
        page.revision.generation(),
        page.revision.edit_sequence(),
        page.is_dirty,
        active_plugin,
        page.total_changed_forms,
        page.total_changed_slots,
        page.start_index,
        page.next_index,
        page.changes.len(),
        page.cumulative_returned,
        !page.exhausted
    ));
    for change in &page.changes {
        lines.push(format_pending_slot_change("change_row", change));
    }
    lines
}

fn format_pending_slot_change(label: &str, change: &PendingSlotChange) -> String {
    format!(
        "cmd={label} source_row={} source={}:{:06X} source_class={} source_type={} source_scope={} source_edid={} slot={} offset={} before_raw={:08X} before_origin={} before_target={}:{:06X} before_class={} before_type={} before_scope={} before_usage={} before_edid={} after_raw={:08X} after_origin={} after_target={}:{:06X} after_class={} after_type={} after_scope={} after_usage={} after_edid={}",
        change.source_canonical_row,
        change.source_namespace,
        change.source_local_id,
        format_namespace_class(change.source_namespace_class),
        format_form_type(&change.source_form_type),
        format_scope(change.source_scope),
        format_edid_status(&change.source_editor_id),
        change.slot_index,
        change.file_offset,
        change.before.raw,
        format_origin(change.before.origin),
        change.before.namespace,
        change.before.local_id,
        format_namespace_class(change.before.namespace_class),
        change.before.record_type,
        format_target_scope(change.before.scope),
        format_target_usage(change.before.usage),
        format_edid_status(&change.before.editor_id),
        change.after.raw,
        format_origin(change.after.origin),
        change.after.namespace,
        change.after.local_id,
        format_namespace_class(change.after.namespace_class),
        change.after.record_type,
        format_target_scope(change.after.scope),
        format_target_usage(change.after.usage),
        format_edid_status(&change.after.editor_id)
    )
}

fn format_coverage(coverage: PendingChangesCoverage) -> &'static str {
    match coverage {
        PendingChangesCoverage::PartialActiveOwnFlstLnam => "partial_active_own_flst_lnam",
    }
}

fn format_target_scope(scope: Option<Scope>) -> String {
    match scope {
        Some(s) => format_scope(s),
        None => "builtin_profile".into(),
    }
}

fn format_target_usage(usage: Option<UsageEvidenceStatus>) -> String {
    match usage {
        Some(u) => format_usage_status(u),
        None => "builtin_profile".into(),
    }
}

fn run_all(
    doc: &Document,
    state: &mut PendingChangesScriptState,
    tokens: &[String],
) -> Result<Vec<String>, Error> {
    let cmd = &tokens[0];
    let (rev, args) = take_optional_revision(doc, &tokens[1..])?;
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let (mut query, cursor) = if cmd == "changes-all-next" {
        let (query, cursor) = state
            .all
            .as_ref()
            .ok_or_else(|| Error::InvalidSelection("no active changes-all cursor".into()))?;
        (query.clone(), Some(cursor))
    } else {
        (AllPendingChangesQuery::default(), None)
    };
    let mut seen = std::collections::HashSet::new();
    for arg in args {
        let option = arg.split_once('=');
        if let Some((key, _)) = option {
            if !seen.insert(key) {
                return Err(Error::InvalidQuery(format!(
                    "duplicate changes-all option {key}"
                )));
            }
        }
        match option {
            Some(("ns", value)) => query.namespace = Some(value.to_owned()),
            Some(("limit", value)) => query.page_size = parse_usize(value, "limit")?,
            Some(("scope", value)) => {
                query.scope = match value {
                    "all" => PendingScope::All,
                    "flst" => PendingScope::Flst,
                    "glob" => PendingScope::Glob,
                    "kywd" => PendingScope::Kywd,
                    "gmst" => PendingScope::Gmst,
                    "avif" => PendingScope::Avif,
                    "fact" => PendingScope::Fact,
                    "misc" => PendingScope::Misc,
                    _ => {
                        return Err(Error::InvalidQuery(
                            "scope must be all, flst, glob, kywd, gmst, avif, fact or misc".into(),
                        ))
                    }
                }
            }
            _ => {
                return Err(Error::InvalidQuery(format!(
                    "unexpected changes-all argument {arg}"
                )))
            }
        }
    }
    let page = doc.all_pending_changes(&rev, &query, cursor)?;
    let mut lines = Vec::with_capacity(page.changes.len() + 1);
    lines.push(format!("cmd={cmd} status=ok generation={} edit_sequence={} dirty={} total={} matching={} start={} next={} returned={} has_more={}",
        rev.generation(), rev.edit_sequence(), page.total_changes != 0, page.total_changes, page.matching_changes, page.start_index, page.next_index, page.changes.len(), page.next_cursor.is_some()));
    for row in page.changes {
        let (source, kind, offset, before, after) = match row {
            PendingChange::Flst(slot) => {
                lines.push(format_pending_slot_change(
                    "change_all_row kind=FLST.LNAM",
                    &slot,
                ));
                continue;
            }
            PendingChange::CreatedFlst { source, slot_count } => {
                lines.push(format!(
                    "cmd=change_all_row kind=FLST.CREATE source_row={} source={}:{:06X} slots={slot_count}",
                    source.canonical_row(),
                    source.namespace(),
                    source.local_id()
                ));
                continue;
            }
            PendingChange::FlstStructure { source, slot_count } => {
                lines.push(format!(
                    "cmd=change_all_row kind=FLST.EDIT source_row={} source={}:{:06X} slots={slot_count}",
                    source.canonical_row(),
                    source.namespace(),
                    source.local_id()
                ));
                continue;
            }
            PendingChange::KywdEdid { source } => {
                lines.push(format!(
                    "cmd=change_all_row kind=KYWD.EDID source_row={} source={}:{:06X}",
                    source.canonical_row(),
                    source.namespace(),
                    source.local_id()
                ));
                continue;
            }
            PendingChange::MiscValue { source } => {
                lines.push(format!(
                    "cmd=change_all_row kind=MISC.VALUE source_row={} source={}:{:06X}",
                    source.canonical_row(),
                    source.namespace(),
                    source.local_id()
                ));
                continue;
            }
            PendingChange::MiscEdid { source } => {
                lines.push(format!(
                    "cmd=change_all_row kind=MISC.EDID source_row={} source={}:{:06X}",
                    source.canonical_row(),
                    source.namespace(),
                    source.local_id()
                ));
                continue;
            }
            PendingChange::GlobEdid { source } => {
                lines.push(format!(
                    "cmd=change_all_row kind=GLOB.EDID source_row={} source={}:{:06X}",
                    source.canonical_row(),
                    source.namespace(),
                    source.local_id()
                ));
                continue;
            }
            PendingChange::CreatedGlob { source, bits } => {
                lines.push(format!("cmd=change_all_row kind=GLOB.CREATE source_row={} source={}:{:06X} after_raw={bits:08X}", source.canonical_row(), source.namespace(), source.local_id()));
                continue;
            }
            PendingChange::GlobFltv { source, change } => (
                source,
                "GLOB.FLTV",
                change.file_offset,
                change.before,
                change.after,
            ),
            PendingChange::Kywd { source, change } => {
                let kind = match change.field {
                    KywdField::Cnam => "KYWD.CNAM",
                    KywdField::Tnam => "KYWD.TNAM",
                };
                (
                    source,
                    kind,
                    change.file_offset,
                    change.before,
                    change.after,
                )
            }
            PendingChange::FactData { source, change } => (
                source,
                "FACT.DATA",
                change.file_offset,
                change.before,
                change.after,
            ),
            PendingChange::Avif { source, change } => {
                use ck_document::AvifField;
                let kind = match change.field {
                    AvifField::Nam0 => "AVIF.NAM0",
                    AvifField::Avfl => "AVIF.AVFL",
                    AvifField::Nam1 => "AVIF.NAM1",
                };
                (
                    source,
                    kind,
                    change.file_offset,
                    change.before,
                    change.after,
                )
            }
            PendingChange::GmstData { source, change } => (
                source,
                "GMST.DATA",
                change.file_offset,
                change.before,
                change.after,
            ),
        };
        lines.push(format!("cmd=change_all_row kind={kind} source_row={} source={}:{:06X} source_class={} offset={offset} before_raw={before:08X} after_raw={after:08X}",
            source.canonical_row(), source.namespace(), source.local_id(), format_namespace_class(source.namespace_class())));
    }
    state.all = page.next_cursor.map(|c| (query, c));
    Ok(lines)
}
