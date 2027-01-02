#![forbid(unsafe_code)]

mod avif_cli;
mod batch_cli;
mod catalog_cli;
mod compare_cli;
mod document_cli;
mod english;
mod error_cli;
mod flst_cli;
mod glob_cli;
mod gmst_cli;
mod history_cli;
mod incoming_cli;
mod init_esp_cli;
mod kywd_cli;
mod outgoing_cli;
mod pending_changes_cli;
mod remap_cli;
mod typed_inspect_cli;
mod typed_scalar_cli;
mod typed_version_cli;
mod validation_cli;
use ck_document::{
    build_stage_limits, validate_batch, validate_workers, DocumentConfig, LoadProfile,
    FULL_SINGLE_GEN_SESSION_BUDGET, STRICT_SOURCE_BUDGET,
};
use ck_edit::Editor;
use ck_format::{walk_plugin, Limits, SubrecordPolicy, WalkEvent, WalkSummary};
use ck_io::{snapshot_coherent_within_budget, FileSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_save::{save_copy, Input};
use ck_session::{Progress, Session};
use ck_validate::Scope;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

const SOURCE_LIMIT: u64 = STRICT_SOURCE_BUDGET;
const SESSION_LIMIT: u64 = FULL_SINGLE_GEN_SESSION_BUDGET;

struct File {
    name: String,
    source: MemorySource,
}

fn framing(bytes: &[u8]) -> Result<(WalkSummary, String), String> {
    let mut first_group = None;
    let s = walk_plugin(
        bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |event| {
            if let WalkEvent::BeginGroup(group) = event {
                first_group.get_or_insert(*group);
            }
            Ok(())
        },
    )
    .map_err(|e| format!("format {e:?}"))?;
    let header = s.tes4.header;
    let hedr = s.tes4.hedr;
    let mut details = format!(
        "tes4_size={} tes4_id={:08X} tes4_version={} hedr_bits={:08X} hedr_count={} next_form_id={:08X}",
        header.data_size, header.form_id, header.internal_version,
        hedr.version_bits, hedr.num_records, hedr.next_form_id
    );
    if let (1, Some(group)) = (s.group_count, first_group) {
        details.push_str(&format!(
            " group_offset={} group_size={} group_type={} group_label_hex={:08X}",
            group.header_span.offset,
            group.header.size,
            group.header.group_type_raw,
            u32::from_be_bytes(group.header.label)
        ));
    }
    Ok((s, details))
}

fn read(path: &Path, remaining: u64, index: u64, clock: Instant) -> Result<File, String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid plugin name")?
        .to_owned();
    let generation = SourceGeneration::new(index);
    let file = FileSource::open_autonomous(path, generation).map_err(|e| format!("open {e:?}"))?;
    let source = snapshot_coherent_within_budget(&file, remaining, generation, None)
        .map_err(|e| format!("snapshot {e:?}"))?;
    let bytes = source.as_slice();
    let (s, details) = framing(bytes)?;
    let flags = ck_bridge::extract_first_chunk_flags(bytes);
    if flags.status != ck_bridge::CK_BRIDGE_STATUS_OK
        || flags.is_tes4_tag != 1
        || flags.raw_flags != s.tes4.header.flags
    {
        return Err(format!(
            "bridge flag mismatch status={} raw={:08X}",
            flags.status, flags.raw_flags
        ));
    }
    let mut masters = Vec::new();
    for m in &s.tes4.masters {
        let data = m
            .data_span
            .slice(0, bytes)
            .map_err(|e| format!("master {e:?}"))?;
        masters.push(String::from_utf8_lossy(
            data.strip_suffix(&[0]).unwrap_or(data),
        ));
    }
    println!("phase=Framing elapsed_ms={} input={} file={name:?} flags={:08X} bytes={} records={} groups={} compressed={} decoded_bytes={} depth={} localized={} masters={masters:?} {details}",clock.elapsed().as_millis(),index,flags.raw_flags,s.input_bytes,s.record_count,s.group_count,s.compressed_record_count,s.total_declared_decoded_bytes,s.max_group_depth_seen,s.tes4.is_localized());
    Ok(File { name, source })
}

fn observe(event: Progress<'_>, clock: Instant) -> bool {
    let elapsed = clock.elapsed().as_millis();
    match event {
        Progress::Begin(phase) => println!("phase={phase:?} status=begin elapsed_ms={elapsed}"),
        Progress::Prepared(data) => {
            let reg = &data.registry;
            println!("phase=PrepareStore status=complete elapsed_ms={elapsed} forms={} versions={} registry_bytes={} structural_bytes={} copied_bytes={} peak_prep={} fields={:?}",reg.forms_in_encounter_order().len(),reg.versions_in_load_order().len(),reg.memory().used_total_bytes(),data.structural_bytes,data.copied_bytes,data.prep_fields.prep.peak_reserved,data.prep_fields.stats);
            for p in reg.plugins() {
                println!(
                    "phase=Registry index={} file={:?} versions={} unkeyed={} groups={}",
                    p.plan_index,
                    p.key.canonical_name(),
                    p.versions.len(),
                    p.unkeyed_records.len(),
                    p.all_groups.len()
                );
            }
            if let Some(&h) = reg.unkeyed_records_in_load_order().first() {
                if let Ok(r) = reg.unkeyed_record(h) {
                    println!("phase=PrepareStore status=warning unkeyed_record={} offset={} kind={} id={:08X} reason={:?}",r.record_seq,r.header_span.offset,r.record_type(),r.raw_header.form_id,r.form_id_fact.resolution);
                }
            }
        }
        Progress::Linked(edges) => println!("phase=Links elapsed_ms={elapsed} edges={edges}"),
        Progress::Strings(coverage) => {
            println!("phase=Strings elapsed_ms={elapsed} coverage={coverage:?}")
        }
        Progress::Validated(reg, forms) => {
            let mut shown = 0;
            let (mut partial, mut native, mut inactive, mut blocked, mut diagnostics) =
                (0, 0, 0, 0, 0usize);
            for f in forms {
                diagnostics += f.diagnostics.len();
                if !f.diagnostics.is_empty() && shown < 8 {
                    shown += 1;
                    if let Some(v) = f.winner.active_version().and_then(|h| reg.version(h).ok()) {
                        let name = reg.plugin(v.plugin_idx).map(|p| p.key.canonical_name());
                        let first = ck_session::first_diagnostic(reg, f);
                        println!("phase=Validate status=error file={} record={} offset={} kind={} id={:08X} diagnostics={} first={first}", name.unwrap_or("?"),v.record_seq,v.header_span.offset,v.record_type(),v.raw_form_id(),f.diagnostics.len());
                    }
                }
                match f.scope {
                    Scope::NativeOnly { .. } => native += 1,
                    Scope::Inactive => inactive += 1,
                    Scope::PartialFormList => {
                        partial += 1;
                    }
                    Scope::Blocked => blocked += 1,
                }
            }
            println!("phase=Validate elapsed_ms={elapsed} forms={} partial_flst={partial} native_only={native} inactive={inactive} blocked={blocked} diagnostics={diagnostics}",forms.len());
        }
    }
    true
}

fn run(clock: Instant) -> Result<(), String> {
    let mut paths = Vec::new();
    let mut save = false;
    let mut full = false;
    let mut native = false;
    let mut bindings = false;
    let mut workers = None;
    let mut batch = None;
    let mut profile = None;
    let mut session_budget_mib = None;
    let mut max_generations = None;
    let mut args = env::args_os().skip(1);
    let mut data = None;
    let mut script = None;
    while let Some(arg) = args.next() {
        if arg == "--document-script" && script.is_none() {
            script = Some(PathBuf::from(
                args.next().ok_or("phase=Arguments missing script path")?,
            ));
        } else if arg == "--profile" && profile.is_none() {
            let name = args.next().ok_or("phase=Arguments missing profile name")?;
            let parsed = name
                .to_str()
                .and_then(LoadProfile::parse)
                .ok_or("phase=Arguments profile must be strict, full, or full-ck-1.11.246")?;
            profile = Some(parsed);
        } else if arg == "--session-budget-mib" && session_budget_mib.is_none() {
            let mib = args
                .next()
                .and_then(|a| a.to_str()?.parse::<u64>().ok())
                .ok_or("phase=Arguments invalid session budget MiB")?;
            session_budget_mib = Some(mib);
        } else if arg == "--max-generations" && max_generations.is_none() {
            let gens = args
                .next()
                .and_then(|a| a.to_str()?.parse::<usize>().ok())
                .ok_or("phase=Arguments invalid max generations")?;
            max_generations = Some(gens);
        } else if arg == "--english-tables" && data.is_none() {
            data = Some(PathBuf::from(
                args.next().ok_or("phase=Arguments missing Data path")?,
            ));
        } else if arg == "--workers" && workers.is_none() {
            let w = args
                .next()
                .and_then(|a| a.to_str()?.parse::<usize>().ok())
                .ok_or("phase=Arguments workers must be 1, 2, 4 or 6")?;
            workers = Some(validate_workers(w).map_err(|e| format!("phase=Arguments {e}"))?);
        } else if arg == "--batch" && batch.is_none() {
            let b = args
                .next()
                .and_then(|a| a.to_str()?.parse::<usize>().ok())
                .ok_or("phase=Arguments invalid batch size")?;
            batch = Some(validate_batch(b).map_err(|e| format!("phase=Arguments {e}"))?);
        } else if arg == "--list-bindings" && !bindings {
            bindings = true;
        } else if arg == "--ck-1.11.246" && !native {
            native = true;
        } else if arg == "--full" && !full {
            full = true;
        } else if arg == "--save-copy" && !save {
            save = true
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!("phase=Arguments unsupported={arg:?}"));
        } else {
            paths.push(PathBuf::from(arg))
        }
    }
    if profile.is_some() && full {
        return Err("phase=Arguments conflicting=profile_and_full".into());
    }
    let base_profile = match profile {
        Some(p) => p,
        None if full => LoadProfile::FullStandalone,
        None => LoadProfile::StrictDefault,
    };
    let native_override = if native { Some(true) } else { None };
    if let Some(script_path) = script {
        if save || bindings || data.is_some() || !paths.is_empty() {
            return Err("phase=Arguments unsupported=DocumentScript_with_other_flags".into());
        }
        let mut config = DocumentConfig::from_profile(base_profile)
            .with_stage_overrides(native_override, workers, batch)
            .map_err(|e| format!("phase=Arguments {e}"))?;
        if let Some(mib) = session_budget_mib {
            let bytes = mib
                .checked_mul(1 << 20)
                .ok_or("phase=Arguments session budget overflow")?;
            config = config
                .with_session_budget(bytes)
                .map_err(|e| format!("phase=Arguments {e}"))?;
        }
        if let Some(gens) = max_generations {
            config = config
                .with_max_generations(gens)
                .map_err(|e| format!("phase=Arguments {e}"))?;
        }
        return document_cli::run_script(&script_path, config);
    }
    if session_budget_mib.is_some() || max_generations.is_some() {
        return Err("phase=Arguments unsupported=DocumentOption_without_DocumentScript".into());
    }
    if save && data.is_some() {
        return Err("phase=Arguments unsupported=Save_with_external_tables".into());
    }
    if paths.is_empty() || paths.len() > 4096 {
        return Err(
            "phase=Arguments usage=ck-cli [--profile strict|full|full-ck-1.11.246] [--full] [--workers 1|2|4|6] [--batch 1|8|32|64|128|256] [--save-copy | --english-tables DATA] <masters...> <last-plugin> | ck-cli [--profile strict|full|full-ck-1.11.246] [--full] [--ck-1.11.246] [--workers ...] [--batch ...] [--session-budget-mib N] [--max-generations N] --document-script <path>".into(),
        );
    }
    let requested = data.is_some();
    println!("mode=standalone native_ck=unsupported bridge=rust_flags_only usage=not_supplied english_tables={requested} source_limit={SOURCE_LIMIT} session_limit={SESSION_LIMIT}");
    println!(
        "status=warning coverage=partial projection=FLST_v131_LNAM usage_evidence=unavailable"
    );
    let mut remaining = SOURCE_LIMIT;
    let mut files = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let file = read(path, remaining, i as u64 + 1, clock)
            .map_err(|e| format!("phase=Input file={path:?} reason={e}"))?;
        remaining -= file.source.as_slice().len() as u64;
        files.push(file);
    }
    let inputs: Vec<_> = files
        .iter()
        .enumerate()
        .map(|(i, f)| Input {
            name: f.name.as_bytes(),
            revision: SourceRevision(i as u64 + 1),
            active: save && i + 1 == files.len(),
            source: &f.source,
        })
        .collect();
    let plugins: Vec<_> = inputs.iter().map(Input::plugin).collect();
    let english = data
        .as_deref()
        .map(|dir| english::English::open(dir, &plugins))
        .transpose()?;
    let limits = build_stage_limits(base_profile, native_override, workers, batch)
        .map_err(|e| format!("phase=Arguments {e}"))?;
    println!("limits={limits:?}");
    let mut session = Session::new(1, SESSION_LIMIT).with_stage_limits(limits);
    let view = session
        .load_observed(
            &plugins,
            english.as_ref().map(english::English::tables),
            None,
            |event| observe(event, clock),
        )
        .map_err(|e| format!("phase={:?} reason={}", e.phase, e.detail))?;
    println!(
        "phase=Publish status=published elapsed_ms={} forms={} retained_bytes={} tables={:?}",
        clock.elapsed().as_millis(),
        view.forms().len(),
        view.retained_charge(),
        view.tables()
    );
    if bindings {
        let reg = view.registry();
        for (i, f) in view.forms().iter().enumerate() {
            let slots = view.slots_at(i).unwrap();
            if slots.is_empty() {
                continue;
            }
            let owner = reg.form(f.handle).unwrap();
            for (idx, slot) in slots.iter().enumerate() {
                let (source, kind, id, ns) = match slot.target {
                    ck_session::Target::Builtin(b) => {
                        ("builtin", b.kind(), b.numeric_id(), "fallout4.esm")
                    }
                    ck_session::Target::Physical(h) => {
                        let v = reg.version(h).unwrap();
                        let form = reg.form(v.form_handle).unwrap();
                        (
                            "physical",
                            v.record_type(),
                            form.stable_key.local().raw(),
                            form.stable_key.namespace().canonical_name(),
                        )
                    }
                };
                println!(
                    "binding {}:{:06X} {idx} {:08X} {ns}:{id:06X} {} {source}",
                    owner.stable_key.namespace().canonical_name(),
                    owner.stable_key.local().raw(),
                    slot.raw,
                    String::from_utf8_lossy(&kind.0)
                );
            }
        }
    }
    if save {
        let editor =
            Editor::new(&mut session, 1).map_err(|e| format!("phase=Edit reason={e:?}"))?;
        let dir = format!("ck-cli-{}", std::process::id());
        let r = save_copy(
            &editor,
            &inputs,
            &env::temp_dir(),
            &dir,
            SOURCE_LIMIT as usize,
            SESSION_LIMIT,
        )
        .map_err(|e| format!("phase=Save reason={e:?}"))?;
        println!(
            "phase=Save status=verified output={:?} bytes={} changed_slots={}",
            r.output, r.bytes, r.changed_slots
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let clock = Instant::now();
    match run(clock) {
        Ok(()) => {
            println!(
                "status=complete coverage=partial elapsed_ms={}",
                clock.elapsed().as_millis()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!(
                "status=error elapsed_ms={} {e}",
                clock.elapsed().as_millis()
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "../tests/support/c02.rs"]
mod c02;

#[test]
fn c02_framing_reports_only_complete_input() {
    let (summary, details) = framing(c02::EXPECTED).unwrap();
    assert_eq!(details, c02::DETAILS);
    assert_eq!((summary.record_count, summary.group_count), (2, 1));
    assert_eq!(summary.total_declared_decoded_bytes, 44);
    assert_eq!(summary.max_group_depth_seen, 1);
    let mut pair = c02::EXPECTED.to_vec();
    pair.extend_from_slice(&c02::EXPECTED[42..]);
    for bytes in [&pair[..42], &pair[..]] {
        let (_, details) = framing(bytes).unwrap();
        assert_eq!(
            details,
            c02::DETAILS.split_once(" group_offset=").unwrap().0
        );
    }
    for (offset, size, reason) in c02::CORRUPTIONS {
        let mut bytes = *c02::EXPECTED;
        bytes[offset..offset + 4].copy_from_slice(&size.to_le_bytes());
        let error = framing(&bytes).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn c02_typed_fields_from_independent_wire_record() {
    use ck_document::{CancelControl, Document, OpenRequest, PluginInput};
    let mut doc = Document::new(DocumentConfig::default());
    let plugin = PluginInput::from_memory("Probe.esp", c02::EXPECTED.to_vec(), true);
    doc.open(OpenRequest::new(vec![plugin]), CancelControl::none())
        .unwrap();
    let tokens = ["inspect-typed", "1:0", "Probe.esp:800"].map(str::to_owned);
    let output = typed_inspect_cli::dispatch(&doc, &tokens).unwrap().unwrap();
    assert_eq!(output, c02::TYPED);
}
