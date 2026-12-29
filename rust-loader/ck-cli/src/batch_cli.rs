use crate::catalog_cli;
use crate::document_cli::{parse_revision, parse_usize};
use ck_document::{Command, CommandOutput, Document, Error, SlotCopies};

pub(crate) fn batch_copy(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    if tokens.len() < 3 {
        return Err(Error::InvalidSelection(
            "usage: batch-copy-slots <gen>:<seq> <ns>:<hex> <dest>:<source> ...".into(),
        ));
    }
    let rev = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&rev)?;
    SlotCopies::check_count(tokens.len() - 3)?;
    let (ns, id) = catalog_cli::parse_form_spec(&tokens[2])?;
    let form = doc.resolve_selection_by_key(&rev, ns, id)?.handle();
    let pairs = tokens[3..]
        .iter()
        .map(|token| {
            let (dest, src) = token
                .split_once(':')
                .ok_or_else(|| Error::InvalidSelection("expected destination:source".into()))?;
            Ok((
                parse_usize(dest, "destination")?,
                parse_usize(src, "source")?,
            ))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let copies = SlotCopies::new(&pairs)?;
    let CommandOutput::BatchEdited {
        revision,
        changed_destinations,
        change_count,
        is_dirty,
    } = doc.execute(Command::BatchCopyListSlots {
        revision: rev,
        form,
        copies,
    })?
    else {
        unreachable!()
    };
    Ok(vec![format!("cmd=batch-copy-slots status=ok generation={} edit_sequence={} changed_destinations={} dirty={} changes={} undo_depth={} redo_depth={}", revision.generation(),revision.edit_sequence(),changed_destinations,is_dirty,change_count,doc.undo_depth(),doc.redo_depth())])
}

pub(crate) fn batch_scalars(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    use ck_document::{KywdField, ScalarEdit, ScalarField, ScalarTarget};
    let usage = || {
        Error::InvalidSelection(
            "usage: batch-set-scalars <gen>:<seq> <ns>:<hex>:<FLTV|CNAM|TNAM|DATA|FACT.DATA|NAM0|AVFL|NAM1>=<8hex> ..."
                .into(),
        )
    };
    let revision = parse_revision(doc, tokens.get(1).ok_or_else(usage)?)?;
    doc.check_revision(&revision)?;
    ScalarEdit::check_count(tokens.len() - 2)?;
    let mut entries = Vec::with_capacity(tokens.len() - 2);
    for token in &tokens[2..] {
        let (key, assignment) = token.rsplit_once(':').ok_or_else(usage)?;
        let (ns, local_id) = catalog_cli::parse_form_spec(key)?;
        if key.rsplit_once(':').is_some_and(|(_, id)| id.contains('+')) {
            return Err(usage());
        }
        let (field, raw) = assignment.split_once('=').ok_or_else(usage)?;
        let field = match field {
            "FLTV" => ScalarField::GlobFltv,
            "CNAM" => ScalarField::Kywd(KywdField::Cnam),
            "TNAM" => ScalarField::Kywd(KywdField::Tnam),
            "DATA" => ScalarField::GmstData,
            "FACT.DATA" => ScalarField::FactData,
            "NAM0" => ScalarField::Avif(ck_document::AvifField::Nam0),
            "AVFL" => ScalarField::Avif(ck_document::AvifField::Avfl),
            "NAM1" => ScalarField::Avif(ck_document::AvifField::Nam1),
            _ => return Err(usage()),
        };
        if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(usage());
        }
        entries.push(ScalarEdit {
            target: ScalarTarget::Key {
                namespace: ns.to_owned(),
                local_id,
            },
            field,
            bits: u32::from_str_radix(raw, 16).map_err(|_| usage())?,
        });
    }
    let CommandOutput::BatchEdited {
        revision,
        changed_destinations,
        change_count,
        is_dirty,
    } = doc.execute(Command::BatchSetScalars { revision, entries })?
    else {
        unreachable!()
    };
    Ok(vec![format!("cmd=batch-set-scalars status=ok generation={} edit_sequence={} changed_destinations={} dirty={} changes={} undo_depth={} redo_depth={}", revision.generation(),revision.edit_sequence(),changed_destinations,is_dirty,change_count,doc.undo_depth(),doc.redo_depth())])
}
