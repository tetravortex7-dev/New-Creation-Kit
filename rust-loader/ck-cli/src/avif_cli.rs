use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{AvifField, Command, Document, Error};

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = tokens[0].as_str();
    let (field, field_tag, set) = match action {
        "avif-nam0" => (Some(AvifField::Nam0), "NAM0", false),
        "avif-nam1" => (Some(AvifField::Nam1), "NAM1", false),
        "set-avif-nam0" => (Some(AvifField::Nam0), "NAM0", true),
        "set-avif-nam1" => (Some(AvifField::Nam1), "NAM1", true),
        "avif-avfl" => (Some(AvifField::Avfl), "AVFL", false),
        "set-avif-avfl" => (Some(AvifField::Avfl), "AVFL", true),
        "fact-data" | "set-fact-data" => (None, "DATA", action == "set-fact-data"),
        _ => unreachable!(),
    };
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection(
            "usage: fact-data|avif-nam0|avif-nam1|avif-avfl <gen>:<seq> <ns>:<hex> or set-fact-data|set-avif-nam0|set-avif-nam1|set-avif-avfl <gen>:<seq> <ns>:<hex> <8hex>"
                .into(),
        ));
    }
    let revision = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&tokens[2])?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let form = selection.handle();
    let value = if set {
        let raw = &tokens[3];
        if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidSelection(
                "expected eight hexadecimal digits".into(),
            ));
        }
        let value = u32::from_str_radix(raw, 16).unwrap();
        doc.execute(if let Some(field) = field {
            Command::SetAvifScalar {
                revision,
                form,
                field,
                value,
            }
        } else {
            Command::SetFactData {
                revision,
                form,
                value,
            }
        })?;
        value
    } else if let Some(field) = field {
        doc.projected_avif_scalar(&revision, form, field)?
    } else {
        doc.projected_fact_data(&revision, form)?
    };
    let pending = if let Some(field) = field {
        doc.avif_changes()
            .iter()
            .find(|c| c.form == form && c.field == field)
            .map(|c| c.before)
    } else {
        doc.fact_changes()
            .iter()
            .find(|c| c.form == form)
            .map(|c| c.before)
    };
    let original = pending.unwrap_or(value);
    let status = doc.status();
    let mut line = format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} field={field_tag} original_u32={original:08X} effective_u32={value:08X} pending={} dirty={} changes={} changed_slots={} changed_globs={} changed_kywds={} changed_gmsts={} changed_avifs={} undo_depth={} redo_depth={}",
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
        doc.avif_changes().len(),
        status.undo_depth,
        status.redo_depth,
    );
    if field.is_none() || !doc.fact_changes().is_empty() {
        line.push_str(&format!(" changed_facts={}", doc.fact_changes().len()));
    }
    Ok(vec![line])
}
