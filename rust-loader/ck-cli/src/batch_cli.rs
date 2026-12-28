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
