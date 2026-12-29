#![forbid(unsafe_code)]

mod verify;

use ck_edit::Editor;
use ck_io::{validate_for_publication, ByteSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session, TableCoverage};
use ck_validate::UsageEvidence;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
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
    let dir = workspace.canonicalize()?.join(directory);
    fs::create_dir(&dir)?;
    let tmp = dir.join(".ck-save-part");
    let dest = dir.join(name);
    let mut own_tmp = false;
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        own_tmp = true;
        let mut cursor = 0;
        for &(offset, value) in &patches {
            f.write_all(&original[cursor..offset])?;
            f.write_all(&value.to_le_bytes())?;
            cursor = offset + 4;
        }
        f.write_all(&original[cursor..])?;
        f.sync_all()?;
        drop(f);
        let written = fs::read(&tmp)?;
        if written.len() != original.len() {
            return Err(Error::Mismatch);
        }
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
        let source = MemorySource::from_vec(written, SourceGeneration::new(1));
        let mut reload: Vec<_> = inputs.iter().map(Input::plugin).collect();
        reload[active].source = &source;
        let view = Session::new(1, session_budget)
            .with_stage_limits(base.stage_limits())
            .load(&reload)
            .map_err(Error::Reload)?;
        verify::projection(editor, &view, &source)?;
        fs::hard_link(&tmp, &dest)?;
        Ok(Report {
            output: dest,
            bytes: original.len(),
            changed_slots: editor.changes().len(),
            changed_globs: editor.glob_changes().len(),
            changed_avifs: editor.avif_changes().len(),
            changed_facts: editor.fact_changes().len(),
            changed_kywds: editor.kywd_changes().len(),
            changed_gmsts: editor.gmst_changes().len(),
            edit_sequence: editor.revision().sequence(),
        })
    })();
    if own_tmp {
        let _ = fs::remove_file(tmp);
    }
    if result.is_err() {
        let _ = fs::remove_dir(dir);
    }
    result
}
