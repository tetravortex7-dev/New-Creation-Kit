use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{Command, Document, Error, KywdField};

pub fn saved_scalars(
    globs: usize,
    kywds: usize,
    gmsts: usize,
    avifs: usize,
    facts: usize,
    miscs: usize,
) -> String {
    let mut out = crate::glob_cli::saved(globs);
    if kywds != 0 {
        out.push_str(&format!(" changed_kywds={kywds}"));
    }
    if gmsts != 0 {
        out.push_str(&format!(" changed_gmsts={gmsts}"));
    }
    if avifs != 0 {
        out.push_str(&format!(" changed_avifs={avifs}"));
    }
    if facts != 0 {
        out.push_str(&format!(" changed_facts={facts}"));
    }
    if miscs != 0 {
        out.push_str(&format!(" changed_miscs={miscs}"));
    }
    out
}

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = tokens[0].as_str();
    let (field, field_tag, set) = match action {
        "kywd-cnam" => (KywdField::Cnam, "CNAM", false),
        "kywd-tnam" => (KywdField::Tnam, "TNAM", false),
        "set-kywd-cnam" => (KywdField::Cnam, "CNAM", true),
        "set-kywd-tnam" => (KywdField::Tnam, "TNAM", true),
        _ => unreachable!(),
    };
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection(
            "usage: kywd-cnam|kywd-tnam <gen>:<seq> <ns>:<hex> or set-kywd-cnam|set-kywd-tnam <gen>:<seq> <ns>:<hex> <8hex>"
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
        doc.execute(Command::SetKywdScalar {
            revision,
            form,
            field,
            value,
        })?;
        value
    } else {
        doc.projected_kywd_scalar(&revision, form, field)?
    };
    let pending = doc
        .kywd_changes()
        .iter()
        .find(|c| c.form == form && c.field == field);
    let original = pending.map_or(value, |c| c.before);
    let status = doc.status();
    let line = format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} field={field_tag} original_u32={original:08X} effective_u32={value:08X} pending={} dirty={} changes={} changed_slots={} changed_globs={} changed_kywds={} undo_depth={} redo_depth={}",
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
        status.undo_depth,
        status.redo_depth,
    );
    Ok(vec![line])
}
