#![forbid(unsafe_code)]

use ck_edit::Editor;
use ck_format::{walk_plugin, Limits, SubrecordPolicy};
use ck_io::{snapshot_coherent_within_budget, FileSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_save::{save_copy, Input};
use ck_session::{Session, View};
use ck_validate::Scope;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

const SOURCE_LIMIT: u64 = 512 << 20;
const SESSION_LIMIT: u64 = 512 << 20;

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
    println!("phase=Framing elapsed_ms={} input={} file={name:?} bytes={} records={} groups={} compressed={} decoded_bytes={} depth={} localized={} masters={masters:?}",clock.elapsed().as_millis(),index,s.input_bytes,s.record_count,s.group_count,s.compressed_record_count,s.total_declared_decoded_bytes,s.max_group_depth_seen,s.tes4.is_localized());
    Ok(File { name, source })
}

fn report(view: &View, clock: Instant) {
    let reg = view.registry();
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
    let (mut partial, mut native, mut inactive, mut blocked, mut slots) = (0, 0, 0, 0, 0);
    for (i, f) in view.forms().iter().enumerate() {
        match f.scope {
            Scope::NativeOnly { .. } => native += 1,
            Scope::Inactive => inactive += 1,
            Scope::PartialFormList => {
                partial += 1;
                slots += view.slots_at(i).unwrap().len();
            }
            Scope::Blocked => blocked += 1,
        }
    }
    println!("phase=Publish status=published elapsed_ms={} forms={} partial_flst={partial} slots={slots} native_only={native} inactive={inactive} blocked={blocked} registry_bytes={} retained_bytes={} tables={:?}",clock.elapsed().as_millis(),view.forms().len(),reg.memory().used_total_bytes(),view.retained_charge(),view.tables());
}

fn run(clock: Instant) -> Result<(), String> {
    let mut paths = Vec::new();
    let mut save = false;
    for arg in env::args_os().skip(1) {
        if arg == "--save-copy" && !save {
            save = true
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!("phase=Arguments unsupported={arg:?}"));
        } else {
            paths.push(PathBuf::from(arg))
        }
    }
    if paths.is_empty() || paths.len() > 4096 {
        return Err("phase=Arguments usage=ck-cli [--save-copy] <masters...> <last-plugin>".into());
    }
    println!("mode=standalone native_ck=unsupported bridge=not_invoked usage=not_supplied tables=not_requested source_limit={SOURCE_LIMIT} session_limit={SESSION_LIMIT}");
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
    let mut session = Session::new(1, SESSION_LIMIT);
    let view = session
        .load_with(&plugins, None, None, |phase| {
            println!(
                "phase={phase:?} status=begin elapsed_ms={}",
                clock.elapsed().as_millis()
            );
            true
        })
        .map_err(|e| format!("phase={:?} reason={}", e.phase, e.detail))?;
    report(&view, clock);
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
