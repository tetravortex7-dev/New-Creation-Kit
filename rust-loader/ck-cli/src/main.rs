#![forbid(unsafe_code)]

mod english;
use ck_edit::Editor;
use ck_format::{walk_plugin, Limits, SubrecordPolicy};
use ck_io::{snapshot_coherent_within_budget, FileSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_save::{save_copy, Input};
use ck_session::{Progress, Session, StageLimits};
use ck_validate::Scope;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

const SOURCE_LIMIT: u64 = 512 << 20;
const SESSION_LIMIT: u64 = 3584 << 20;

struct File {
    name: String,
    source: MemorySource,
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
    let s = walk_plugin(
        bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |_| Ok(()),
    )
    .map_err(|e| format!("format {e:?}"))?;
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
    println!("phase=Framing elapsed_ms={} input={} file={name:?} flags={:08X} bytes={} records={} groups={} compressed={} decoded_bytes={} depth={} localized={} masters={masters:?}",clock.elapsed().as_millis(),index,flags.raw_flags,s.input_bytes,s.record_count,s.group_count,s.compressed_record_count,s.total_declared_decoded_bytes,s.max_group_depth_seen,s.tes4.is_localized());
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
    let mut args = env::args_os().skip(1);
    let mut data = None;
    while let Some(arg) = args.next() {
        if arg == "--english-tables" && data.is_none() {
            data = Some(PathBuf::from(
                args.next().ok_or("phase=Arguments missing Data path")?,
            ));
        } else if arg == "--workers" && workers.is_none() {
            let w = args
                .next()
                .and_then(|a| a.to_str()?.parse::<usize>().ok())
                .filter(|w| matches!(w, 1 | 2 | 4 | 6))
                .ok_or("phase=Arguments workers must be 1, 2, 4 or 6")?;
            workers = Some(w);
        } else if arg == "--batch" && batch.is_none() {
            batch = Some(
                args.next()
                    .and_then(|a| a.to_str()?.parse::<usize>().ok())
                    .filter(|n| matches!(n, 1 | 8 | 32 | 64 | 128 | 256))
                    .ok_or("phase=Arguments invalid batch size")?,
            );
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
    if save && data.is_some() {
        return Err("phase=Arguments unsupported=Save_with_external_tables".into());
    }
    if paths.is_empty() || paths.len() > 4096 {
        return Err(
            "phase=Arguments usage=ck-cli [--full] [--workers 1|2|4|6] [--batch 1|8|32|64|128|256] [--save-copy | --english-tables DATA] <masters...> <last-plugin>".into(),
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
    let mut limits = if full {
        StageLimits {
            registry_bytes: 3072 << 20,
            structural_bytes: 64 << 20,
            forms: 2_200_000,
            compact_opaque_records: true,
            ..Default::default()
        }
    } else {
        StageLimits::default()
    };
    limits.ck_1_11_246 = native;
    limits.prep_workers = workers.unwrap_or(1);
    limits.prep_batch_size = batch.unwrap_or(1);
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
