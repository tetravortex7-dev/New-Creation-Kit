use crate::profile::{
    apply_stage_overrides, validate_max_generations, validate_session_budget, LoadProfile,
    FULL_SINGLE_GEN_SESSION_BUDGET, STRICT_SESSION_BUDGET, STRICT_SOURCE_BUDGET,
};
use ck_masters::SourceRevision;
use ck_session::{Phase, StageLimits, TableCoverage};
use ck_store::FormHandle;
use ck_validate::Scope;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const DEFAULT_SOURCE_BUDGET: u64 = STRICT_SOURCE_BUDGET;
pub const DEFAULT_SESSION_BUDGET: u64 = STRICT_SESSION_BUDGET;
pub const DEFAULT_SAVE_BYTE_LIMIT: usize = 512 << 20;
pub const DEFAULT_HISTORY_LIMIT: usize = 64;
pub const DEFAULT_MAX_GENERATIONS: usize = 2;
pub const MAX_DIAGNOSTIC_SAMPLES: usize = 32;

#[derive(Clone, Copy, Debug)]
pub struct DocumentConfig {
    pub profile: LoadProfile,
    pub max_generations: usize,
    pub source_budget: u64,
    pub session_budget: u64,
    pub save_byte_limit: usize,
    pub history_limit: usize,
    pub stage_limits: StageLimits,
}

impl Default for DocumentConfig {
    fn default() -> Self {
        LoadProfile::StrictDefault.document_config()
    }
}

impl DocumentConfig {
    pub fn from_profile(profile: LoadProfile) -> Self {
        profile.document_config()
    }

    pub fn with_stage_overrides(
        mut self,
        ck_1_11_246: Option<bool>,
        workers: Option<usize>,
        batch: Option<usize>,
    ) -> Result<Self, String> {
        self.stage_limits = apply_stage_overrides(self.stage_limits, ck_1_11_246, workers, batch)?;
        Ok(self)
    }

    pub fn with_session_budget(mut self, bytes: u64) -> Result<Self, String> {
        self.session_budget = validate_session_budget(bytes)?;
        Ok(self)
    }

    pub fn with_max_generations(mut self, max_generations: usize) -> Result<Self, String> {
        self.max_generations = validate_max_generations(max_generations)?;
        Ok(self)
    }

    pub fn save_verifier_session_budget(&self) -> u64 {
        self.session_budget.min(FULL_SINGLE_GEN_SESSION_BUDGET)
    }
}

#[derive(Debug, Clone)]
pub struct DocumentRevision {
    owner: Arc<()>,
    generation: u64,
    edit_sequence: u64,
}

impl DocumentRevision {
    pub(crate) fn new(owner: Arc<()>, generation: u64, edit_sequence: u64) -> Self {
        Self {
            owner,
            generation,
            edit_sequence,
        }
    }

    pub(crate) fn matches(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.owner, &other.owner)
            && self.generation == other.generation
            && self.edit_sequence == other.edit_sequence
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn edit_sequence(&self) -> u64 {
        self.edit_sequence
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginSource {
    File(PathBuf),
    Memory(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInput {
    pub name: String,
    pub source: PluginSource,
    pub active: bool,
}

impl PluginInput {
    pub fn from_file(path: PathBuf, active: bool) -> Result<Self, String> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("invalid plugin path {path:?}"))?
            .to_owned();
        Ok(Self {
            name,
            source: PluginSource::File(path),
            active,
        })
    }

    pub fn from_memory(name: impl Into<String>, bytes: Vec<u8>, active: bool) -> Self {
        Self {
            name: name.into(),
            source: PluginSource::Memory(bytes),
            active,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRequest {
    pub plugins: Vec<PluginInput>,
    pub discard_unsaved: bool,
}

impl OpenRequest {
    pub fn new(plugins: Vec<PluginInput>) -> Self {
        Self {
            plugins,
            discard_unsaved: false,
        }
    }

    pub fn from_paths(
        paths: Vec<PathBuf>,
        active_name: Option<&str>,
        discard_unsaved: bool,
    ) -> Result<Self, String> {
        let mut plugins = Vec::with_capacity(paths.len());
        let mut matched = false;
        for path in paths {
            let mut item = PluginInput::from_file(path, false)?;
            if let Some(target) = active_name {
                if item.name.eq_ignore_ascii_case(target) {
                    item.active = true;
                    matched = true;
                }
            }
            plugins.push(item);
        }
        if let Some(target) = active_name {
            if !matched {
                return Err(format!("active plugin not in selection: {target}"));
            }
        }
        Ok(Self {
            plugins,
            discard_unsaved,
        })
    }

    pub fn with_discard_unsaved(mut self, discard: bool) -> Self {
        self.discard_unsaved = discard;
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct CancelControl {
    flag: Arc<AtomicBool>,
    cancel_at: Option<Phase>,
}

impl CancelControl {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn from_flag(flag: Arc<AtomicBool>) -> Self {
        Self {
            flag,
            cancel_at: None,
        }
    }

    pub fn at_phase(phase: Phase) -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            cancel_at: Some(phase),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.flag)
    }

    pub(crate) fn should_cancel(&self, phase: Phase) -> bool {
        self.flag.load(Ordering::SeqCst) || self.cancel_at == Some(phase)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScopeCounts {
    pub total_forms: usize,
    pub partial_flst: usize,
    pub native_only: usize,
    pub inactive: usize,
    pub blocked: usize,
    pub diagnostics: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationDiagnostic {
    pub file: String,
    pub record_seq: u64,
    pub offset: u64,
    pub kind: String,
    pub raw_form_id: u32,
    pub count: usize,
    pub first: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidateDiagnostics {
    pub phases_started: Vec<Phase>,
    pub prepared_forms: Option<usize>,
    pub prepared_versions: Option<usize>,
    pub unkeyed_records: Option<usize>,
    pub link_edges: Option<usize>,
    pub table_coverage: Option<TableCoverage>,
    pub scope_counts: Option<ScopeCounts>,
    pub validation_samples: Vec<ValidationDiagnostic>,
    pub cancelled_at: Option<Phase>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSummary {
    pub plan_index: usize,
    pub canonical_name: String,
    pub raw_name: String,
    pub is_active: bool,
    pub is_effective_master: bool,
    pub is_base_master: bool,
    pub is_localized: bool,
    pub version_count: usize,
    pub group_count: usize,
    pub unkeyed_count: usize,
    pub revision: Option<SourceRevision>,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormSummary {
    pub handle: FormHandle,
    pub namespace: String,
    pub local_id: u32,
    pub scope: Scope,
    pub slot_count: usize,
    pub is_active_own: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentStatus {
    pub is_open: bool,
    pub generation: u64,
    pub edit_sequence: u64,
    pub is_dirty: bool,
    pub change_count: usize,
    pub undo_depth: usize,
    pub redo_depth: usize,
    pub active_plugin: Option<String>,
    pub plugin_count: usize,
    pub form_count: usize,
}

#[derive(Debug, Clone)]
pub struct OpenReport {
    pub revision: DocumentRevision,
    pub generation: u64,
    pub plugins: Vec<PluginSummary>,
    pub active_plugin: Option<String>,
    pub form_count: usize,
    pub retained_bytes: u64,
    pub diagnostics: CandidateDiagnostics,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveAsRequest {
    pub workspace: PathBuf,
    pub directory: String,
    pub byte_limit: Option<usize>,
}

impl SaveAsRequest {
    pub fn new(workspace: PathBuf, directory: impl Into<String>) -> Self {
        Self {
            workspace,
            directory: directory.into(),
            byte_limit: None,
        }
    }

    pub fn with_byte_limit(mut self, byte_limit: usize) -> Self {
        self.byte_limit = Some(byte_limit);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveAsReport {
    pub output: PathBuf,
    pub bytes: usize,
    pub changed_slots: usize,
    pub changed_globs: usize,
    pub changed_avifs: usize,
    pub changed_facts: usize,
    pub changed_kywds: usize,
    pub changed_gmsts: usize,
    pub changed_miscs: usize,
    pub edit_sequence: u64,
}

#[derive(Debug, Clone)]
pub struct HistoryStepReport {
    pub revision: DocumentRevision,
    pub applied_steps: usize,
    pub is_dirty: bool,
    pub change_count: usize,
    pub undo_depth: usize,
    pub redo_depth: usize,
}

#[derive(Debug, Clone)]
pub struct SaveReopenReport {
    pub save: SaveAsReport,
    pub open: OpenReport,
}
