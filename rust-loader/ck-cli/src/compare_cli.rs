use crate::catalog_cli::{
    format_edid_status, parse_form_spec, parse_usize, take_optional_revision,
};
use ck_document::{
    CompareLimits, ComparedCell, Document, Error, FormSelection, VersionCompareCursor,
    VersionComparison, VersionSelector,
};

#[derive(Default)]
pub struct CompareState {
    next: Option<(
        FormSelection,
        [VersionSelector; 2],
        CompareLimits,
        VersionCompareCursor,
    )>,
}

pub fn dispatch(
    doc: &Document,
    state: &mut CompareState,
    tokens: &[String],
) -> Option<Result<Vec<String>, Error>> {
    let cmd = tokens[0].as_str();
    matches!(cmd, "compare-versions" | "compare-versions-next")
        .then(|| run(doc, state, cmd, &tokens[1..]))
}

fn run(
    doc: &Document,
    state: &mut CompareState,
    cmd: &str,
    args: &[String],
) -> Result<Vec<String>, Error> {
    let (rev, args) = take_optional_revision(doc, args)?;
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let (source, pair, mut limits, cursor, options) = if cmd == "compare-versions-next" {
        let (s, p, l, c) = state
            .next
            .as_ref()
            .ok_or_else(|| Error::InvalidSelection("no active version comparison".into()))?;
        (s.clone(), *p, *l, Some(c), args)
    } else {
        let [key, left, right, options @ ..] = args else {
            return Err(Error::InvalidSelection(
                "compare-versions requires a form key and two version indices".into(),
            ));
        };
        let (ns, id) = parse_form_spec(key)?;
        let source = doc.resolve_selection_by_key(&rev, ns, id)?;
        (
            source,
            [
                VersionSelector::Index(parse_usize(left, "left version index")?),
                VersionSelector::Index(parse_usize(right, "right version index")?),
            ],
            CompareLimits::default(),
            None,
            options,
        )
    };
    for opt in options {
        let (name, value) = opt
            .split_once('=')
            .ok_or_else(|| Error::InvalidQuery("expected limit=N or fields=N".into()))?;
        match name {
            "limit" => limits.rows = parse_usize(value, name)?,
            "fields" => limits.fields_per_side = parse_usize(value, name)?,
            _ => {
                return Err(Error::InvalidQuery(format!(
                    "unknown comparison option {name}"
                )))
            }
        }
    }
    let mut page = doc.compare_form_versions(&rev, &source, pair, limits, cursor)?;
    let out = render(cmd, &page);
    state.next = page.next_cursor.take().map(|c| (source, pair, limits, c));
    Ok(out)
}

fn render(cmd: &str, p: &VersionComparison) -> Vec<String> {
    let s = &p.source;
    let d = p.differences;
    let mut out=vec![format!("cmd={cmd} status=ok source={}:{:06X} generation={} edit_sequence={} versions={} draft=excluded body_equality=unknown fields={}:{}..{}:{} rows={} has_more={}",s.namespace(),s.local_id(),s.generation(),s.edit_sequence(),p.total_versions,p.start_fields[0],p.start_fields[1],p.next_fields[0],p.next_fields[1],p.rows.len(),p.next_cursor.is_some()),
    format!("cmd=version_diff plugin_changed={} type_changed={} internal_version_changed={} flags_changed={} parse_changed={} retention_changed={} first_edid={:?}",d.contributing_plugin,d.record_type,d.internal_version,d.flags,d.parse_state,d.retention,d.first_editor_id)];
    for (side, v) in ["left", "right"].into_iter().zip(&p.sides) {
        let m = &v.metadata;
        out.push(format!("cmd=version_side side={side} plugin={} load_order={} kind={:?} winner={} tombstone={} raw_form={:08X} type={} internal_version={} flags={:08X} compressed={} retained={} coverage={:?} parse={:?} first_edid={} edids={} record_seq={} header_offset={} payload_len={}",m.plugin_name,m.load_order_index,m.contribution_kind,m.is_winner,m.is_tombstone,m.raw_form_id,m.record_type,m.internal_version,m.flags.raw,m.is_compressed,v.fields_retained,v.coverage,m.parse_state,format_edid_status(&m.editor_id),v.editor_id_count,m.record_seq,m.header_offset,m.payload_len));
    }
    for r in &p.rows {
        let cell = |cell: &ComparedCell| match cell {
            ComparedCell::Absent => "absent".into(),
            ComparedCell::Unavailable => "unavailable".into(),
            ComparedCell::Present(c) => {
                let key = c
                    .mapped_key
                    .as_ref()
                    .map_or_else(|| "unknown".into(), |(ns, id)| format!("{ns}:{id:06X}"));
                let binding = c.bound_target.as_ref().map_or_else(
                    || "unknown".into(),
                    |b| {
                        let origin = match b.target {
                            ck_session::Target::Physical(h) => {
                                format!("physical_version:{}", h.slot_index())
                            }
                            ck_session::Target::Builtin(_) => "builtin".into(),
                        };
                        format!("{origin}@{}:{:06X}", b.namespace, b.local_id)
                    },
                );
                format!(
                    "field:{},raw:{:08X},key:{key},binding:{binding}",
                    c.field_index, c.raw
                )
            }
        };
        out.push(format!(
            "cmd=version_lnam occurrence={} left={} right={} raw={:?} mapped_key={:?}",
            r.occurrence,
            cell(&r.cells[0]),
            cell(&r.cells[1]),
            r.raw_difference,
            r.mapped_key_difference
        ));
    }
    out
}
