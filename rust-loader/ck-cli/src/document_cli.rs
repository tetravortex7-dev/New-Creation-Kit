use crate::catalog_cli::{self, CatalogScriptState};
use crate::error_cli::format_error;
use crate::history_cli;
use crate::incoming_cli::{self, IncomingScriptState};
use crate::outgoing_cli::{self, OutgoingState};
use crate::pending_changes_cli::{self, PendingChangesScriptState};
use ck_document::{
    CancelControl, Command, CommandOutput, Document, DocumentConfig, DocumentRevision, Error,
    FormHandle, OpenRequest, Phase, PluginInput, SaveAsRequest, Scope, UnsupportedFeature,
};
use ck_session::Reader;
use std::fs;
use std::path::{Path, PathBuf};

pub fn run_script(path: &Path, config: DocumentConfig) -> Result<(), String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("phase=DocumentScript file={path:?} reason={e}"))?;
    let limits = config.stage_limits;
    println!(
        "cmd=config profile={} session_budget={} max_generations={} registry_bytes={} structural_bytes={} forms={} compact_opaque={} ck_1_11_246={} workers={} batch={}",
        config.profile.as_str(),
        config.session_budget,
        config.max_generations,
        limits.registry_bytes,
        limits.structural_bytes,
        limits.forms,
        limits.compact_opaque_records,
        limits.ck_1_11_246,
        limits.prep_workers,
        limits.prep_batch_size
    );
    let mut doc = Document::new(config);
    let reader = doc.reader();
    let mut catalog_state = CatalogScriptState::default();
    let mut compare_state = crate::compare_cli::CompareState::default();
    let mut outgoing_state = OutgoingState::default();
    let mut incoming_state = IncomingScriptState::default();
    let mut pending_changes_state = PendingChangesScriptState::default();
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens = split_tokens(line)
            .map_err(|e| format!("phase=DocumentScript line={line_no} reason={e}"))?;
        if tokens.is_empty() {
            continue;
        }
        let (expect_err, cmd_tokens) = if tokens[0] == "expect_err" {
            if tokens.len() < 2 {
                return Err(format!(
                    "phase=DocumentScript line={line_no} reason=missing_command_after_expect_err"
                ));
            }
            (true, &tokens[1..])
        } else {
            (false, tokens.as_slice())
        };
        let result = dispatch(
            &mut doc,
            &reader,
            &mut catalog_state,
            &mut incoming_state,
            &mut outgoing_state,
            &mut compare_state,
            &mut pending_changes_state,
            cmd_tokens,
        );
        match (expect_err, result) {
            (false, Ok(line_out)) => {
                for out in line_out {
                    println!("line={line_no} {out}");
                }
            }
            (false, Err(err)) => {
                return Err(format!(
                    "phase=DocumentScript line={line_no} {}",
                    format_error(&err)
                ));
            }
            (true, Err(err)) => {
                let status = doc.status();
                println!(
                    "line={line_no} expect_err=ok {} retained_open={} retained_generation={} retained_edit_sequence={} retained_dirty={} retained_changes={} retained_active={:?} retained_undo_depth={} retained_redo_depth={}",
                    format_error(&err),
                    status.is_open,
                    status.generation,
                    status.edit_sequence,
                    status.is_dirty,
                    status.change_count,
                    status.active_plugin,
                    status.undo_depth,
                    status.redo_depth
                );
            }
            (true, Ok(line_out)) => {
                return Err(format!(
                    "phase=DocumentScript line={line_no} reason=expected_error_but_succeeded output={line_out:?}"
                ));
            }
        }
    }
    Ok(())
}

fn dispatch(
    doc: &mut Document,
    reader: &Reader,
    catalog_state: &mut CatalogScriptState,
    incoming_state: &mut IncomingScriptState,
    outgoing_state: &mut OutgoingState,
    compare_state: &mut crate::compare_cli::CompareState,
    pending_changes_state: &mut PendingChangesScriptState,
    tokens: &[String],
) -> Result<Vec<String>, Error> {
    if let Some(result) = crate::compare_cli::dispatch(doc, compare_state, tokens) {
        return result;
    }
    if let Some(result) = catalog_cli::dispatch(doc, catalog_state, tokens) {
        return result;
    }
    if let Some(result) =
        incoming_cli::dispatch(doc, incoming_state, catalog_state.last_selection(), tokens)
    {
        return result;
    }
    if let Some(result) =
        outgoing_cli::dispatch(doc, outgoing_state, catalog_state.last_selection(), tokens)
    {
        return result;
    }
    if let Some(result) = pending_changes_cli::dispatch(doc, pending_changes_state, tokens) {
        return result;
    }
    if let Some(result) = history_cli::dispatch(doc, tokens) {
        return result;
    }
    if let Some(result) = crate::typed_inspect_cli::dispatch(doc, tokens) {
        return result;
    }
    if let Some(result) = crate::typed_version_cli::dispatch(doc, tokens) {
        return result;
    }
    match tokens[0].as_str() {
        "reader_status" => {
            if tokens.len() != 1 {
                return Err(Error::InvalidSelection(
                    "reader_status takes no arguments".into(),
                ));
            }
            match reader.current() {
                Some(view) => Ok(vec![format!(
                    "cmd=reader_status has_view=true generation={}",
                    view.generation()
                )]),
                None => Ok(vec!["cmd=reader_status has_view=false generation=0".into()]),
            }
        }
        "status" => {
            if tokens.len() != 1 {
                return Err(Error::InvalidSelection("status takes no arguments".into()));
            }
            let s = doc.status();
            let plugins: Vec<&str> = doc
                .load_order()
                .iter()
                .map(|p| p.canonical_name.as_str())
                .collect();
            Ok(vec![format!(
                "cmd=status open={} generation={} edit_sequence={} dirty={} changes={} undo_depth={} active={:?} plugins={plugins:?} forms={} redo_depth={}",
                s.is_open,
                s.generation,
                s.edit_sequence,
                s.is_dirty,
                s.change_count,
                s.undo_depth,
                s.active_plugin,
                s.form_count,
                s.redo_depth
            )])
        }
        "plan-own-form" => {
            let [_, rev] = tokens else {
                return Err(Error::InvalidSelection(
                    "usage: plan-own-form <gen>:<seq>".into(),
                ));
            };
            let ticket = doc.reserve_own_form(&parse_revision(doc, rev)?)?;
            let p = ticket.plan();
            Ok(vec![format!("cmd=plan-own-form owner={:?} cursor={:06X} local={:06X} raw={:08X} published={:08X}", p.key.namespace().raw_name(), p.cursor, p.key.local().raw(), p.raw_form_id, p.published_form_id)])
        }
        "active-masters" => {
            let [_, rev] = tokens else {
                return Err(Error::InvalidSelection(
                    "usage: active-masters <gen>:<seq>".into(),
                ));
            };
            let list = doc.active_master_list(&parse_revision(doc, rev)?)?;
            let selected: Vec<_> = list.selected.iter().map(|p| p.raw_name.as_str()).collect();
            let active = list.active.map(|p| p.raw_name.as_str());
            Ok(vec![format!(
                "cmd=active-masters selected={selected:?} active={active:?} masters={:?}",
                list.declared_masters
            )])
        }
        "open" => run_open(doc, &tokens[1..], None),
        "reload" => {
            let text = tokens.get(1).ok_or_else(|| {
                Error::InvalidSelection("reload requires generation:sequence and paths".into())
            })?;
            let revision = parse_revision(doc, text)?;
            doc.check_revision(&revision)?;
            run_open(doc, &tokens[2..], Some(revision))
        }
        "close" => {
            let discard = match tokens.len() {
                1 => false,
                2 if tokens[1] == "discard" => true,
                _ => return Err(Error::InvalidSelection("usage: close [discard]".into())),
            };
            let CommandOutput::Closed(rev) = doc.execute(Command::Close {
                discard_unsaved: discard,
            })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=close status=ok generation={} edit_sequence={}",
                rev.generation(),
                rev.edit_sequence()
            )])
        }
        "forms" => {
            if !doc.is_open() {
                return Err(Error::NoDocument);
            }
            let mut lines = Vec::new();
            for form in doc.forms() {
                lines.push(format!(
                    "cmd=forms form={}:{:06X} scope={} slots={} active_own={}",
                    form.namespace,
                    form.local_id,
                    format_scope(form.scope),
                    form.slot_count,
                    form.is_active_own
                ));
            }
            if lines.is_empty() {
                lines.push("cmd=forms count=0".into());
            }
            Ok(lines)
        }
        "slots" => {
            if tokens.len() != 2 {
                return Err(Error::InvalidSelection(
                    "usage: slots <namespace>:<local_hex>".into(),
                ));
            }
            let handle = resolve_form(doc, &tokens[1])?;
            let slots = doc.projected_slots(handle)?;
            let raw: Vec<String> = slots.iter().map(|s| format!("{:08X}", s.raw)).collect();
            Ok(vec![format!(
                "cmd=slots form={} count={} raw=[{}]",
                tokens[1],
                raw.len(),
                raw.join(",")
            )])
        }
        "diagnose" | "validate" => crate::validation_cli::run(doc, tokens),
        "remap" => crate::remap_cli::run(doc, tokens),
        "create-flst" | "insert-flst-slot" | "remove-flst-slot" | "set-flst-slot" => {
            crate::flst_cli::run(doc, tokens)
        }
        "replace" => {
            if tokens.len() != 5 {
                return Err(Error::InvalidSelection(
                    "usage: replace <gen>:<seq> <ns>:<local_hex> <index> <from_index>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let form = resolve_form(doc, &tokens[2])?;
            let index = parse_usize(&tokens[3], "slot index")?;
            let from = parse_usize(&tokens[4], "source slot index")?;
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(Command::ReplaceListSlot {
                revision: rev,
                form,
                index,
                original_value_from: from,
            })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=replace status=ok generation={} edit_sequence={} dirty={} changes={}",
                revision.generation(),
                revision.edit_sequence(),
                is_dirty,
                change_count
            )])
        }
        "batch-set-scalars" => crate::batch_cli::batch_scalars(doc, tokens),
        "scalar" | "set-scalar" => crate::typed_scalar_cli::dispatch(doc, tokens),
        "batch-copy-slots" => crate::batch_cli::batch_copy(doc, tokens),
        "swap-slots" => {
            if tokens.len() != 5 {
                return Err(Error::InvalidSelection(
                    "usage: swap-slots <gen>:<seq> <namespace>:<local_hex> <index-a> <index-b>"
                        .into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let (ns, local_id) = catalog_cli::parse_form_spec(&tokens[2])?;
            let selection = doc.resolve_selection_by_key(&rev, ns, local_id)?;
            let index_a = parse_usize(&tokens[3], "index-a")?;
            let index_b = parse_usize(&tokens[4], "index-b")?;
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(Command::SwapListSlots {
                revision: rev,
                form: selection.handle(),
                index_a,
                index_b,
            })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=swap-slots status=ok generation={} edit_sequence={} form={}:{:06X} index_a={} index_b={} dirty={} changes={} undo_depth={} redo_depth={}",
                revision.generation(),
                revision.edit_sequence(),
                selection.namespace(),
                selection.local_id(),
                index_a,
                index_b,
                is_dirty,
                change_count,
                doc.undo_depth(),
                doc.redo_depth()
            )])
        }
        "init-esp" => crate::init_esp_cli::run(doc, &tokens[1..]),
        "new-esp" => crate::glob_cli::new_esp(doc, &tokens[1..]),
        "create-glob" => crate::glob_cli::create(doc, &tokens[1..]),
        "set-edid" | "set-glob-edid" | "set-glob-edid-pair" => crate::glob_cli::rename(doc, tokens),
        "duplicate-glob" | "override-glob" => crate::glob_cli::copy(doc, tokens),
        "validate-glob" => crate::glob_cli::validate(doc, &tokens[1..]),
        "set-glob-fltv" | "glob-fltv" => crate::glob_cli::dispatch(doc, tokens),
        "lookup-gmst-string" => crate::gmst_cli::lookup(doc, tokens),
        "set-gmst-data" | "gmst-data" => crate::gmst_cli::dispatch(doc, tokens),
        "fact-data" | "set-fact-data" | "avif-nam0" | "avif-avfl" | "avif-nam1"
        | "set-avif-nam0" | "set-avif-avfl" | "set-avif-nam1" => {
            crate::avif_cli::dispatch(doc, tokens)
        }
        "set-kywd-cnam" | "set-kywd-tnam" | "kywd-cnam" | "kywd-tnam" => {
            crate::kywd_cli::dispatch(doc, tokens)
        }
        action @ ("move-slot" | "copy-current-slot") => {
            if tokens.len() != 5 {
                return Err(Error::InvalidSelection(format!(
                    "usage: {action} <gen>:<seq> <namespace>:<local_hex> <from> <to>"
                )));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let (ns, local_id) = catalog_cli::parse_form_spec(&tokens[2])?;
            let selection = doc.resolve_selection_by_key(&rev, ns, local_id)?;
            let from_index = parse_usize(&tokens[3], "from")?;
            let to_index = parse_usize(&tokens[4], "to")?;
            let form = selection.handle();
            let command = if action == "copy-current-slot" {
                Command::CopyCurrentListSlot {
                    revision: rev,
                    form,
                    from_index,
                    to_index,
                }
            } else {
                Command::MoveListSlot {
                    revision: rev,
                    form,
                    from_index,
                    to_index,
                }
            };
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(command)?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} from={} to={} dirty={} changes={} undo_depth={} redo_depth={}",
                revision.generation(),
                revision.edit_sequence(),
                selection.namespace(),
                selection.local_id(),
                from_index,
                to_index,
                is_dirty,
                change_count,
                doc.undo_depth(),
                doc.redo_depth()
            )])
        }
        "revert-form" => {
            if tokens.len() != 3 {
                return Err(Error::InvalidSelection(
                    "usage: revert-form <gen>:<seq> <namespace>:<local_hex>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let (ns, local_id) = catalog_cli::parse_form_spec(&tokens[2])?;
            let selection = doc.resolve_selection_by_key(&rev, ns, local_id)?;
            let before_changes = doc.changes().len();
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(Command::RevertFormChanges {
                revision: rev,
                form: selection.handle(),
            })?
            else {
                unreachable!()
            };
            let reverted_slots = before_changes.saturating_sub(doc.changes().len());
            Ok(vec![format!(
                "cmd=revert-form status=ok generation={} edit_sequence={} form={}:{:06X} reverted_slots={} dirty={} changes={} undo_depth={} redo_depth={}",
                revision.generation(),
                revision.edit_sequence(),
                selection.namespace(),
                selection.local_id(),
                reverted_slots,
                is_dirty,
                change_count,
                doc.undo_depth(),
                doc.redo_depth()
            )])
        }
        "revert-all" => {
            if tokens.len() != 2 {
                return Err(Error::InvalidSelection(
                    "usage: revert-all <gen>:<seq>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            let before_changes = doc.changes().len();
            let CommandOutput::Edited {
                revision,
                is_dirty,
                change_count,
            } = doc.execute(Command::RevertAllChanges { revision: rev })?
            else {
                unreachable!()
            };
            let reverted_slots = before_changes.saturating_sub(doc.changes().len());
            Ok(vec![format!(
                "cmd=revert-all status=ok generation={} edit_sequence={} reverted_slots={} dirty={} changes={} undo_depth={} redo_depth={}",
                revision.generation(),
                revision.edit_sequence(),
                reverted_slots,
                is_dirty,
                change_count,
                doc.undo_depth(),
                doc.redo_depth()
            )])
        }
        "create_form" => {
            if tokens.len() != 2 {
                return Err(Error::InvalidSelection(
                    "usage: create_form <gen>:<seq>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.execute(Command::CreateForm { revision: rev })?;
            unreachable!()
        }
        "duplicate_form" => {
            if tokens.len() != 3 {
                return Err(Error::InvalidSelection(
                    "usage: duplicate_form <gen>:<seq> <ns>:<local_hex>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let form = resolve_form(doc, &tokens[2])?;
            doc.execute(Command::DuplicateForm {
                revision: rev,
                form,
            })?;
            unreachable!()
        }
        "delete_form" => {
            if tokens.len() != 3 {
                return Err(Error::InvalidSelection(
                    "usage: delete_form <gen>:<seq> <ns>:<local_hex>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let form = resolve_form(doc, &tokens[2])?;
            doc.execute(Command::DeleteForm {
                revision: rev,
                form,
            })?;
            unreachable!()
        }
        "remove_override" => {
            if tokens.len() != 3 {
                return Err(Error::InvalidSelection(
                    "usage: remove_override <gen>:<seq> <ns>:<local_hex>".into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            doc.check_revision(&rev)?;
            let form = resolve_form(doc, &tokens[2])?;
            doc.execute(Command::RemoveOverride {
                revision: rev,
                form,
            })?;
            unreachable!()
        }
        "save_as" => {
            let cancel = match tokens.get(4..) {
                Some([]) => CancelControl::none(),
                Some([arg]) if arg == "cancel=Publish" => CancelControl::at_phase(Phase::Publish),
                _ => {
                    return Err(Error::InvalidSelection(
                        "usage: save_as <gen>:<seq> <workspace> <directory> [cancel=Publish]"
                            .into(),
                    ))
                }
            };
            let rev = parse_revision(doc, &tokens[1])?;
            let request = SaveAsRequest::new(PathBuf::from(&tokens[2]), tokens[3].clone());
            let report = doc.save_as_cancellable(&rev, &request, cancel)?;
            Ok(vec![format!(
                "cmd=save_as status=ok output={:?} bytes={} changed_slots={} edit_sequence={}{}",
                report.output,
                report.bytes,
                report.changed_slots,
                report.edit_sequence,
                crate::kywd_cli::saved_scalars(
                    report.changed_globs,
                    report.changed_kywds,
                    report.changed_gmsts,
                    report.changed_avifs,
                    report.changed_facts,
                )
            )])
        }
        "save_as_reopen" => {
            if tokens.len() != 4 && tokens.len() != 5 {
                return Err(Error::InvalidSelection(
                    "usage: save_as_reopen <gen>:<seq> <workspace> <directory> [cancel=<Phase>]"
                        .into(),
                ));
            }
            let rev = parse_revision(doc, &tokens[1])?;
            let cancel = if let Some(arg) = tokens.get(4) {
                let phase_name = arg
                    .strip_prefix("cancel=")
                    .ok_or_else(|| Error::InvalidSelection(format!("unexpected arg {arg}")))?;
                CancelControl::at_phase(parse_phase(phase_name)?)
            } else {
                CancelControl::none()
            };
            let request = SaveAsRequest::new(PathBuf::from(&tokens[2]), tokens[3].clone());
            let CommandOutput::SavedAndReopened(report) =
                doc.execute(Command::SaveAsAndReopen {
                    revision: rev,
                    request,
                    cancel,
                })?
            else {
                unreachable!()
            };
            Ok(vec![format!(
                "cmd=save_as_reopen status=ok output={:?} bytes={} changed_slots={} generation={} edit_sequence={} dirty={} active={:?}{}",
                report.save.output,
                report.save.bytes,
                report.save.changed_slots,
                report.open.generation,
                report.open.revision.edit_sequence(),
                doc.is_dirty(),
                report.open.active_plugin,
                crate::kywd_cli::saved_scalars(
                    report.save.changed_globs,
                    report.save.changed_kywds,
                    report.save.changed_gmsts,
                    report.save.changed_avifs,
                    report.save.changed_facts,
                )
            )])
        }
        "unsupported" => {
            if tokens.len() != 2 {
                return Err(Error::InvalidSelection(
                    "usage: unsupported <feature>".into(),
                ));
            }
            let feature = match tokens[1].as_str() {
                "save_in_place" => UnsupportedFeature::SaveInPlace,
                "version_control" => UnsupportedFeature::VersionControl,
                "compact_form_ids" => UnsupportedFeature::CompactFormIds,
                "convert_light_master" => UnsupportedFeature::ConvertToLightMaster,
                "native_preferences" => UnsupportedFeature::NativePreferences,
                other => {
                    return Err(Error::InvalidSelection(format!(
                        "unknown unsupported feature {other}"
                    )))
                }
            };
            doc.execute(Command::Unsupported(feature))?;
            unreachable!()
        }
        other => Err(Error::InvalidSelection(format!("unknown command {other}"))),
    }
}

fn run_open(
    doc: &mut Document,
    args: &[String],
    revision: Option<DocumentRevision>,
) -> Result<Vec<String>, Error> {
    let mut discard = false;
    let mut cancel = CancelControl::none();
    let mut active_names: Vec<String> = Vec::new();
    let mut paths: Vec<PathBuf> = Vec::new();
    for token in args {
        if token == "discard" {
            discard = true;
        } else if let Some(phase_name) = token.strip_prefix("cancel=") {
            cancel = CancelControl::at_phase(parse_phase(phase_name)?);
        } else if let Some(name) = token.strip_prefix("active=") {
            active_names.push(name.to_owned());
        } else {
            paths.push(PathBuf::from(token));
        }
    }
    let mut plugins = Vec::with_capacity(paths.len());
    let mut matched = vec![false; active_names.len()];
    for path in paths {
        let mut item = PluginInput::from_file(path, false).map_err(Error::InvalidSelection)?;
        for (i, target) in active_names.iter().enumerate() {
            if item.name.eq_ignore_ascii_case(target) {
                item.active = true;
                matched[i] = true;
            }
        }
        plugins.push(item);
    }
    for (i, found) in matched.iter().enumerate() {
        if !found {
            return Err(Error::InvalidSelection(format!(
                "active plugin not in selection: {}",
                active_names[i]
            )));
        }
    }
    if active_names.len() > 1 {
        return Err(Error::InvalidSelection(
            "at most one active plugin may be selected".into(),
        ));
    }
    let request = OpenRequest {
        plugins,
        discard_unsaved: discard,
    };
    let command = match revision {
        Some(revision) => Command::Reload {
            revision,
            request,
            cancel,
        },
        None => Command::Open { request, cancel },
    };
    let (action, report) = match doc.execute(command)? {
        CommandOutput::Opened(report) => ("open", report),
        CommandOutput::Reloaded(report) => ("reload", report),
        _ => unreachable!(),
    };
    let plugin_names: Vec<&str> = report
        .plugins
        .iter()
        .map(|p| p.canonical_name.as_str())
        .collect();
    let counts = report.diagnostics.scope_counts.unwrap_or_default();
    Ok(vec![format!(
        "cmd={action} status=ok generation={} edit_sequence={} active={:?} plugins={plugin_names:?} forms={} partial_flst={} native_only={} inactive={} blocked={} diagnostics={} retained_bytes={}",
        report.generation,
        report.revision.edit_sequence(),
        report.active_plugin,
        report.form_count,
        counts.partial_flst,
        counts.native_only,
        counts.inactive,
        counts.blocked,
        counts.diagnostics,
        report.retained_bytes
    )])
}

pub(crate) fn parse_revision(doc: &Document, text: &str) -> Result<DocumentRevision, Error> {
    let (g, s) = text
        .split_once(':')
        .ok_or_else(|| Error::InvalidSelection(format!("invalid revision {text}")))?;
    let generation = g
        .parse::<u64>()
        .map_err(|_| Error::InvalidSelection(format!("invalid generation {g}")))?;
    let edit_sequence = s
        .parse::<u64>()
        .map_err(|_| Error::InvalidSelection(format!("invalid edit sequence {s}")))?;
    Ok(doc.revision_for_coordinates(generation, edit_sequence))
}

fn resolve_form(doc: &Document, spec: &str) -> Result<FormHandle, Error> {
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let (ns, local_str) = spec
        .split_once(':')
        .ok_or_else(|| Error::InvalidSelection(format!("invalid form spec {spec}")))?;
    let local = u32::from_str_radix(local_str, 16)
        .map_err(|_| Error::InvalidSelection(format!("invalid local id {local_str}")))?;
    doc.find_form(ns, local)
        .ok_or(Error::Edit(ck_edit::Error::UnknownForm))
}

pub(crate) fn parse_usize(text: &str, label: &str) -> Result<usize, Error> {
    text.parse::<usize>()
        .map_err(|_| Error::InvalidSelection(format!("invalid {label} {text}")))
}

fn parse_phase(name: &str) -> Result<Phase, Error> {
    match name {
        "Admission" => Ok(Phase::Admission),
        "Sources" => Ok(Phase::Sources),
        "Masters" => Ok(Phase::Masters),
        "Keys" => Ok(Phase::Keys),
        "PrepareStore" => Ok(Phase::PrepareStore),
        "Resources" => Ok(Phase::Resources),
        "Strings" => Ok(Phase::Strings),
        "Links" => Ok(Phase::Links),
        "Usage" => Ok(Phase::Usage),
        "Init" => Ok(Phase::Init),
        "Validate" => Ok(Phase::Validate),
        "Publish" => Ok(Phase::Publish),
        other => Err(Error::InvalidSelection(format!("unknown phase {other}"))),
    }
}

pub(crate) fn format_scope(scope: Scope) -> String {
    match scope {
        Scope::PartialFormList => "PartialFormList".into(),
        Scope::Blocked => "Blocked".into(),
        Scope::Inactive => "Inactive".into(),
        Scope::NativeOnly { kind, version } => {
            format!(
                "NativeOnly({}:v{version})",
                String::from_utf8_lossy(&kind.0)
            )
        }
    }
}

fn split_tokens(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if in_quotes {
        return Err("unterminated quote".into());
    }
    if !current.is_empty() {
        out.push(current);
    }
    Ok(out)
}
