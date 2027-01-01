#![forbid(unsafe_code)]

mod stage;
mod verify;

use ck_edit::Editor;
use ck_io::{validate_for_publication, ByteSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session, TableCoverage};
use ck_validate::UsageEvidence;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    Cancelled,
    Binding,
    Unsupported,
    InvalidChange,
    Budget,
    Output,
    Io(io::Error),
    Reload(ck_session::Error),
    Mismatch,
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct Input<'a> {
    pub name: &'a [u8],
    pub revision: SourceRevision,
    pub active: bool,
    pub source: &'a MemorySource,
}

impl Input<'_> {
    pub fn plugin(&self) -> Plugin<'_> {
        Plugin {
            name: self.name,
            revision: Some(self.revision),
            active: self.active,
            source: self.source,
        }
    }
}

pub struct Report {
    pub output: PathBuf,
    pub bytes: usize,
    pub changed_slots: usize,
    pub changed_globs: usize,
    pub changed_avifs: usize,
    pub changed_facts: usize,
    pub changed_kywds: usize,
    pub changed_gmsts: usize,
    pub edit_sequence: u64,
}

fn leaf(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    !stem.is_empty()
        && name.len() <= 128
        && !name.ends_with('.')
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

pub fn save_copy(
    editor: &Editor<'_>,
    inputs: &[Input<'_>],
    workspace: &Path,
    directory: &str,
    byte_limit: usize,
    session_budget: u64,
) -> Result<Report, Error> {
    save_copy_checked(
        editor,
        inputs,
        workspace,
        directory,
        byte_limit,
        session_budget,
        || true,
    )
}

pub fn save_copy_checked(
    editor: &Editor<'_>,
    inputs: &[Input<'_>],
    workspace: &Path,
    directory: &str,
    byte_limit: usize,
    session_budget: u64,
    continue_after_stage: impl FnOnce() -> bool,
) -> Result<Report, Error> {
    save_with_writer(
        editor,
        inputs,
        workspace,
        directory,
        byte_limit,
        session_budget,
        continue_after_stage,
        stage::Stage::write,
    )
}

fn save_with_writer(
    editor: &Editor<'_>,
    inputs: &[Input<'_>],
    workspace: &Path,
    directory: &str,
    byte_limit: usize,
    session_budget: u64,
    continue_after_stage: impl FnOnce() -> bool,
    write: impl FnOnce(&mut stage::Stage, &[u8], &[(usize, u32)]) -> Result<(), Error>,
) -> Result<Report, Error> {
    let base = editor.base();
    let reg = base.registry();
    if !leaf(directory) || !workspace.is_dir() {
        return Err(Error::Output);
    }
    if inputs.len() != reg.plugins().len() {
        return Err(Error::Binding);
    }
    if base.tables() != TableCoverage::NotRequested
        || base
            .forms()
            .iter()
            .any(|f| f.usage != UsageEvidence::NotSupplied)
    {
        return Err(Error::Unsupported);
    }
    let mut active = None;
    for record in reg.plugins() {
        let (i, input) = inputs
            .iter()
            .enumerate()
            .find(|(_, input)| input.name == record.key.raw_name().as_bytes())
            .ok_or(Error::Binding)?;
        if record.revision != Some(input.revision)
            || &record.source_identity != input.source.identity()
            || validate_for_publication(input.source).is_err()
            || input.active != (editor.active_file() == record.idx)
        {
            return Err(Error::Binding);
        }
        if record.file_localized
            && !(base.stage_limits().ck_1_11_246
                && !input.active
                && record.role.is_effective_master
                && editor.change_count() == 0)
        {
            return Err(Error::Unsupported);
        }
        if input.active {
            if record.role.is_effective_master
                || record.key.extension() != ck_masters::PluginExtension::Esp
                || record.file_localized
                || (editor.change_count() != 0 && record.header_flags.raw != 0)
            {
                return Err(Error::Unsupported);
            }
            active = Some(i);
        }
    }
    let active = active.ok_or(Error::Binding)?;
    let input = &inputs[active];
    let original = input.source.as_slice();
    if original.len() > byte_limit {
        return Err(Error::Budget);
    }
    let name = std::str::from_utf8(input.name).map_err(|_| Error::Output)?;
    if !leaf(name) {
        return Err(Error::Output);
    }
    let patches = verify::patches(editor, input.source)?;
    stage::transaction(workspace, directory, name, |stage| {
        write(stage, original, &patches)?;
        stage.cleanable = false;
        let proceed = continue_after_stage();
        let checked = (|| {
            let written = stage.readback(original.len())?;
            let mut cursor = 0;
            for &(offset, value) in &patches {
                if original[cursor..offset] != written[cursor..offset]
                    || written[offset..offset + 4] != value.to_le_bytes()
                {
                    return Err(Error::Mismatch);
                }
                cursor = offset + 4;
            }
            if original[cursor..] != written[cursor..] {
                return Err(Error::Mismatch);
            }
            Ok(written)
        })();
        stage.cleanable = checked.is_ok();
        if !proceed {
            return Err(Error::Cancelled);
        }
        let written = checked?;
        let source = MemorySource::from_vec(written, SourceGeneration::new(1));
        let mut reload: Vec<_> = inputs.iter().map(Input::plugin).collect();
        reload[active].source = &source;
        let view = Session::new(1, session_budget)
            .with_stage_limits(base.stage_limits())
            .load(&reload)
            .map_err(Error::Reload)?;
        verify::projection(editor, &view, &source)?;
        stage.publish()?;
        Ok(Report {
            output: stage.dest.clone(),
            bytes: original.len(),
            changed_slots: editor.changes().len(),
            changed_globs: editor.glob_changes().len(),
            changed_avifs: editor.avif_changes().len(),
            changed_facts: editor.fact_changes().len(),
            changed_kywds: editor.kywd_changes().len(),
            changed_gmsts: editor.gmst_changes().len(),
            edit_sequence: editor.revision().sequence(),
        })
    })
}

#[derive(Debug)]
pub enum SingleGlobExportError {
    Build(ck_fields::SingleGlobEspError),
    Load(ck_session::Error),
    Edit(ck_edit::Error),
    Mismatch,
    Save(Error),
}

pub fn export_single_glob_esp(
    workspace: &Path,
    directory: &str,
    destination: &str,
    edid: &str,
    fltv: f32,
    byte_limit: usize,
    session_budget: u64,
) -> Result<Report, SingleGlobExportError> {
    use SingleGlobExportError::*;

    let esp =
        ck_fields::build_single_glob_esp(destination, edid, fltv, byte_limit).map_err(Build)?;
    let source = MemorySource::from_vec(esp.bytes, SourceGeneration::new(1));
    let input = Input {
        name: destination.as_bytes(),
        revision: SourceRevision(1),
        active: true,
        source: &source,
    };
    let mut session = Session::new(1, session_budget);
    let view = session.load(&[input.plugin()]).map_err(Load)?;
    let [form] = view.forms() else {
        return Err(Mismatch);
    };
    let record = view.registry().form(form.handle).map_err(|_| Mismatch)?;
    let proof =
        ck_edit::prove_glob(&view, 0, form.handle, &source, input.revision).map_err(Edit)?;
    if record.stable_key != esp.key || proof.original() != fltv.to_bits() {
        return Err(Mismatch);
    }
    let editor = Editor::new(&mut session, 0).map_err(Edit)?;
    save_copy(
        &editor,
        &[input],
        workspace,
        directory,
        byte_limit,
        session_budget,
    )
    .map_err(Save)
}
