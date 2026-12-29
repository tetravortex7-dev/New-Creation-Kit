use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{AvifField, Command, Document, Error};

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = tokens[0].as_str();
    let (field, field_tag, set) = match action {
        "avif-nam0" => (AvifField::Nam0, "NAM0", false),
        "avif-nam1" => (AvifField::Nam1, "NAM1", false),
        "set-avif-nam0" => (AvifField::Nam0, "NAM0", true),
        "set-avif-nam1" => (AvifField::Nam1, "NAM1", true),
        "avif-avfl" => (AvifField::Avfl, "AVFL", false),
        "set-avif-avfl" => (AvifField::Avfl, "AVFL", true),
        _ => unreachable!(),
    };
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection(
            "usage: avif-nam0|avif-nam1|avif-avfl <gen>:<seq> <ns>:<hex> or set-avif-nam0|set-avif-nam1|set-avif-avfl <gen>:<seq> <ns>:<hex> <8hex>"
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
        doc.execute(Command::SetAvifScalar {
            revision,
            form,
            field,
            value,
        })?;
        value
    } else {
        doc.projected_avif_scalar(&revision, form, field)?
    };
    let pending = doc
        .avif_changes()
        .iter()
        .find(|c| c.form == form && c.field == field);
    let original = pending.map_or(value, |c| c.before);
    let status = doc.status();
    let line = format!(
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
    Ok(vec![line])
}
