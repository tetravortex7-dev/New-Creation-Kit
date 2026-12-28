use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{Command, Document, Error};

pub fn saved(count: usize) -> String {
    if count == 0 {
        String::new()
    } else {
        format!(" changed_globs={count}")
    }
}

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = &tokens[0];
    let set = action == "set-glob-fltv";
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection("usage: glob-fltv <gen>:<seq> <ns>:<hex> or set-glob-fltv <gen>:<seq> <ns>:<hex> <8hex>".into()));
    }
    let revision = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&tokens[2])?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let form = selection.handle();
    let bits = if set {
        let raw = &tokens[3];
        if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidSelection(
                "expected eight hexadecimal digits".into(),
            ));
        }
        let bits = u32::from_str_radix(raw, 16).unwrap();
        doc.execute(Command::SetGlobFltv {
            revision,
            form,
            bits,
        })?;
        bits
    } else {
        doc.projected_glob_fltv(&revision, form)?
    };
    let pending = doc.glob_changes().iter().find(|c| c.form == form);
    let original = pending.map_or(bits, |c| c.before);
    let status = doc.status();
    let line = format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} original_bits={original:08X} effective_bits={bits:08X} pending={} dirty={} changes={} changed_slots={} changed_globs={} undo_depth={} redo_depth={}",
        status.generation,
        status.edit_sequence,
        selection.namespace(),
        selection.local_id(),
        pending.is_some(),
        status.is_dirty,
        status.change_count,
        doc.changes().len(),
        doc.glob_changes().len(),
        status.undo_depth,
        status.redo_depth,
    );
    Ok(vec![line])
}
