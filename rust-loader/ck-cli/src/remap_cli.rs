use crate::{
    catalog_cli::parse_form_spec,
    document_cli::{parse_revision, parse_usize},
};
use ck_document::{CancelControl, CommandOutput, Document, Error};
pub(crate) fn run(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let [_, rev, source, index, target] = tokens else {
        return Err(Error::InvalidSelection(
            "usage: remap <gen>:<seq> <ns>:<local_hex> <index> <target_ns>:<local_hex>".into(),
        ));
    };
    let revision = parse_revision(doc, rev)?;
    doc.check_revision(&revision)?;
    let resolve = |spec: &str| {
        let (name, local) = parse_form_spec(spec)?;
        doc.resolve_selection_by_key(&revision, name, local)
            .map(|s| s.handle())
    };
    let form = resolve(source)?;
    let target = resolve(target)?;
    let index = parse_usize(index, "slot index")?;
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc.remap_list_slot(&revision, form, index, target, CancelControl::none())?
    else {
        unreachable!()
    };
    Ok(vec![format!(
        "cmd=remap status=ok generation={} edit_sequence={} dirty={} changes={}",
        revision.generation(),
        revision.edit_sequence(),
        is_dirty,
        change_count
    )])
}
