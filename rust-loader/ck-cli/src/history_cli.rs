use crate::document_cli::{parse_revision, parse_usize};
use ck_document::{Command, CommandOutput, Document, Error};

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Option<Result<Vec<String>, Error>> {
    match tokens[0].as_str() {
        "undo" => Some(run_undo(doc, &tokens[1..])),
        "redo" => Some(run_redo(doc, &tokens[1..])),
        _ => None,
    }
}

fn run_undo(doc: &mut Document, args: &[String]) -> Result<Vec<String>, Error> {
    match args.len() {
        1 => {
            let rev = parse_revision(doc, &args[0])?;
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(Command::Undo { revision: rev })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=undo status=ok generation={} edit_sequence={} dirty={} changes={}",
                revision.generation(),
                revision.edit_sequence(),
                is_dirty,
                change_count
            )])
        }
        2 => {
            let rev = parse_revision(doc, &args[0])?;
            let steps = parse_usize(&args[1], "steps")?;
            let CommandOutput::HistoryStepped(report) = doc.execute(Command::UndoSteps {
                revision: rev,
                steps,
            })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=undo status=ok generation={} edit_sequence={} steps={} dirty={} changes={} undo_depth={} redo_depth={}",
                report.revision.generation(),
                report.revision.edit_sequence(),
                report.applied_steps,
                report.is_dirty,
                report.change_count,
                report.undo_depth,
                report.redo_depth
            )])
        }
        _ => Err(Error::InvalidSelection(
            "usage: undo <gen>:<seq> [<steps>]".into(),
        )),
    }
}

fn run_redo(doc: &mut Document, args: &[String]) -> Result<Vec<String>, Error> {
    match args.len() {
        1 => {
            let rev = parse_revision(doc, &args[0])?;
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(Command::Redo { revision: rev })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=redo status=ok generation={} edit_sequence={} dirty={} changes={} undo_depth={} redo_depth={}",
                revision.generation(),
                revision.edit_sequence(),
                is_dirty,
                change_count,
                doc.undo_depth(),
                doc.redo_depth()
            )])
        }
        2 => {
            let rev = parse_revision(doc, &args[0])?;
            let steps = parse_usize(&args[1], "steps")?;
            let CommandOutput::HistoryStepped(report) = doc.execute(Command::RedoSteps {
                revision: rev,
                steps,
            })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=redo status=ok generation={} edit_sequence={} steps={} dirty={} changes={} undo_depth={} redo_depth={}",
                report.revision.generation(),
                report.revision.edit_sequence(),
                report.applied_steps,
                report.is_dirty,
                report.change_count,
                report.undo_depth,
                report.redo_depth
            )])
        }
        _ => Err(Error::InvalidSelection(
            "usage: redo <gen>:<seq> [<steps>]".into(),
        )),
    }
}
