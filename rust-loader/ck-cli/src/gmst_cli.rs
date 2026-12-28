use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{Document, Error, GmstData, GmstNumericKind, TypedInspectionPayload};

fn format_kind(kind: GmstNumericKind) -> &'static str {
    match kind {
        GmstNumericKind::Float => "float",
        GmstNumericKind::IntegerI => "integer_i",
        GmstNumericKind::IntegerU => "integer_u",
    }
}

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = tokens[0].as_str();
    let set = action == "set-gmst-data";
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection(
            "usage: gmst-data <gen>:<seq> <ns>:<hex> or set-gmst-data <gen>:<seq> <ns>:<hex> <8hex>"
                .into(),
        ));
    }
    let revision = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&tokens[2])?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let form = selection.handle();
    let (bits, kind, pending) = if set {
        let raw = &tokens[3];
        if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidSelection(
                "expected eight hexadecimal digits".into(),
            ));
        }
        let bits = u32::from_str_radix(raw, 16).unwrap();
        let (_, kind) = doc.set_gmst_data(&revision, form, bits)?;
        let pending = doc.gmst_changes().iter().find(|c| c.form == form);
        (bits, format_kind(kind), pending)
    } else {
        let bits = doc.projected_gmst_data(&revision, form)?;
        let pending = doc.gmst_changes().iter().find(|c| c.form == form);
        let kind = if let Some(c) = pending {
            format_kind(c.kind)
        } else {
            match doc.inspect_typed_form(&revision, form)?.payload {
                TypedInspectionPayload::GmstV131 { fields, .. } => match fields.data {
                    Some(GmstData::Float(_)) => "float",
                    Some(GmstData::IntegerI(_)) => "integer_i",
                    Some(GmstData::IntegerU(_)) => "integer_u",
                    _ => return Err(ck_edit::Error::IncompleteSchema.into()),
                },
                _ => return Err(ck_edit::Error::IncompleteSchema.into()),
            }
        };
        (bits, kind, pending)
    };
    let original = pending.map_or(bits, |c| c.before);
    let status = doc.status();
    let line = format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} kind={kind} original_u32={original:08X} effective_u32={bits:08X} pending={} dirty={} changes={} changed_slots={} changed_globs={} changed_kywds={} changed_gmsts={} undo_depth={} redo_depth={}",
        status.generation,
        status.edit_sequence,
        selection.namespace(),
        selection.local_id(),
        pending.is_some(),
        status.is_dirty,
        status.change_count,
        doc.changes().len(),
        doc.glob_changes().len(),
        doc.kywd_changes().len(),
        doc.gmst_changes().len(),
        status.undo_depth,
        status.redo_depth,
    );
    Ok(vec![line])
}
