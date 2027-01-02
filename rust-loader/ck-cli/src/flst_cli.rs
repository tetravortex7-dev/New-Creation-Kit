use crate::{
    catalog_cli::parse_form_spec,
    document_cli::{parse_revision, parse_usize},
};
use ck_document::{CancelControl, Document, Error, Phase};

fn split_cancel(tokens: &[String]) -> Result<(&[String], CancelControl), Error> {
    if let Some((last, rest)) = tokens.split_last() {
        if let Some(phase) = last.strip_prefix("cancel=") {
            if phase == "Publish" {
                return Ok((rest, CancelControl::at_phase(Phase::Publish)));
            }
            return Err(Error::InvalidSelection(format!(
                "unsupported cancel phase {phase}"
            )));
        }
    }
    Ok((tokens, CancelControl::none()))
}

pub(crate) fn run(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = tokens[0].as_str();
    let (args, cancel) = split_cancel(&tokens[1..])?;
    match action {
        "create-flst" => {
            let Some((rev, target_specs)) = args.split_first() else {
                return Err(Error::InvalidSelection(
                    "usage: create-flst <gen>:<seq> <target_ns>:<local_hex>... [cancel=Publish]"
                        .into(),
                ));
            };
            let revision = parse_revision(doc, rev)?;
            doc.check_revision(&revision)?;
            let mut targets = Vec::with_capacity(target_specs.len());
            for spec in target_specs {
                let (ns, local) = parse_form_spec(spec)?;
                targets.push(doc.resolve_selection_by_key(&revision, ns, local)?.handle());
            }
            let result = doc.create_flst(&revision, &targets, cancel)?;
            let current = doc.revision();
            let status = doc.status();
            let selection = doc.resolve_selection_by_handle(&current, result.form)?;
            Ok(vec![format!(
                "cmd=create-flst status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} slots={} dirty={} changes={}",
                current.generation(),
                current.edit_sequence(),
                selection.namespace(),
                selection.local_id(),
                result.raw_form_id,
                result.published_form_id,
                result.slot_count,
                status.is_dirty,
                status.change_count
            )])
        }
        "insert-flst-slot" | "set-flst-slot" => {
            let [rev, source_spec, index_raw, target_spec] = args else {
                return Err(Error::InvalidSelection(format!(
                    "usage: {action} <gen>:<seq> <flst_ns>:<local_hex> <index> <target_ns>:<local_hex> [cancel=Publish]"
                )));
            };
            let revision = parse_revision(doc, rev)?;
            doc.check_revision(&revision)?;
            let (src_ns, src_local) = parse_form_spec(source_spec)?;
            let form = doc
                .resolve_selection_by_key(&revision, src_ns, src_local)?
                .handle();
            let index = parse_usize(index_raw, "slot index")?;
            let (tgt_ns, tgt_local) = parse_form_spec(target_spec)?;
            let target = doc
                .resolve_selection_by_key(&revision, tgt_ns, tgt_local)?
                .handle();
            let result = if action == "insert-flst-slot" {
                doc.insert_flst_slot(&revision, form, index, target, cancel)?
            } else {
                doc.set_flst_slot(&revision, form, index, target, cancel)?
            };
            let current = doc.revision();
            let status = doc.status();
            let selection = doc.resolve_selection_by_handle(&current, result.form)?;
            if action == "set-flst-slot" {
                Ok(vec![format!(
                    "cmd=set-flst-slot status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} index={} slots={} changed={} dirty={} changes={}",
                    current.generation(),
                    current.edit_sequence(),
                    selection.namespace(),
                    selection.local_id(),
                    result.raw_form_id,
                    result.published_form_id,
                    index,
                    result.slot_count,
                    result.changed,
                    status.is_dirty,
                    status.change_count
                )])
            } else {
                Ok(vec![format!(
                    "cmd=insert-flst-slot status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} index={} slots={} dirty={} changes={}",
                    current.generation(),
                    current.edit_sequence(),
                    selection.namespace(),
                    selection.local_id(),
                    result.raw_form_id,
                    result.published_form_id,
                    index,
                    result.slot_count,
                    status.is_dirty,
                    status.change_count
                )])
            }
        }
        "remove-flst-slot" => {
            let [rev, source_spec, index_raw] = args else {
                return Err(Error::InvalidSelection(
                    "usage: remove-flst-slot <gen>:<seq> <flst_ns>:<local_hex> <index> [cancel=Publish]"
                        .into(),
                ));
            };
            let revision = parse_revision(doc, rev)?;
            doc.check_revision(&revision)?;
            let (src_ns, src_local) = parse_form_spec(source_spec)?;
            let form = doc
                .resolve_selection_by_key(&revision, src_ns, src_local)?
                .handle();
            let index = parse_usize(index_raw, "slot index")?;
            let result = doc.remove_flst_slot(&revision, form, index, cancel)?;
            let current = doc.revision();
            let status = doc.status();
            let selection = doc.resolve_selection_by_handle(&current, result.form)?;
            Ok(vec![format!(
                "cmd=remove-flst-slot status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} index={} slots={} dirty={} changes={}",
                current.generation(),
                current.edit_sequence(),
                selection.namespace(),
                selection.local_id(),
                result.raw_form_id,
                result.published_form_id,
                index,
                result.slot_count,
                status.is_dirty,
                status.change_count
            )])
        }
        _ => unreachable!(),
    }
}
