use crate::document_cli::parse_revision;
use ck_document::{CancelControl, Document, Error, Phase, SaveAsRequest};

pub fn run(doc: &Document, args: &[String]) -> Result<Vec<String>, Error> {
    let [coordinates, workspace, directory, destination, rest @ ..] = args else {
        return Err(Error::InvalidSelection("usage: init-esp <gen>:<seq> <workspace> <directory> <destination.esp> [cancel=Publish] <master.esm>...".into()));
    };
    let revision = parse_revision(doc, coordinates)?;
    doc.check_revision(&revision)?;
    let (cancel, names) = match rest {
        [first, names @ ..] if first == "cancel=Publish" => {
            (CancelControl::at_phase(Phase::Publish), names)
        }
        _ => (CancelControl::none(), rest),
    };
    if names.len() > ck_masters::DEFAULT_MAX_MASTERS_PER_PLUGIN {
        return Err(Error::InvalidSelection("init-esp master count".into()));
    }
    let masters: Vec<_> = names.iter().map(String::as_str).collect();
    let request = SaveAsRequest::new(workspace.into(), directory.clone());
    let report = doc.initialize_esp(&revision, destination, &masters, &request, cancel)?;
    Ok(vec![format!("cmd=init-esp status=ok generation={} edit_sequence={} destination={destination:?} masters={masters:?} bytes={} output={:?}",revision.generation(),revision.edit_sequence(),report.bytes,report.output)])
}
