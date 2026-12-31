use crate::command::Error;
use crate::types::{
    CancelControl, CandidateDiagnostics, PluginInput, PluginSource, PluginSummary, ScopeCounts,
    ValidationDiagnostic, MAX_DIAGNOSTIC_SAMPLES,
};
use ck_io::{
    snapshot_coherent_within_budget, ByteSource, FileSource, MemorySource, SourceGeneration,
};
use ck_masters::SourceRevision;
use ck_session::{Phase, Plugin, Progress, Session, View};
use ck_validate::{Scope, UsageEvidence};
use std::path::PathBuf;

pub(crate) struct PinnedPlugin {
    pub(crate) name: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) source: MemorySource,
    pub(crate) revision: SourceRevision,
    pub(crate) active: bool,
}

impl PinnedPlugin {
    pub(crate) fn as_save_input(&self) -> ck_save::Input<'_> {
        ck_save::Input {
            name: self.name.as_bytes(),
            revision: self.revision,
            active: self.active,
            source: &self.source,
        }
    }

    pub(crate) fn as_session_plugin(&self) -> Plugin<'_> {
        Plugin {
            name: self.name.as_bytes(),
            revision: Some(self.revision),
            active: self.active,
            source: &self.source,
        }
    }
}

pub(crate) struct CandidateOutcome {
    pub(crate) view: View,
    pub(crate) pinned: Vec<PinnedPlugin>,
    pub(crate) plugins: Vec<PluginSummary>,
    pub(crate) diagnostics: CandidateDiagnostics,
    pub(crate) has_usage: bool,
}

fn load_pinned_sources(
    inputs: &[PluginInput],
    source_budget: u64,
    alloc_generation: &mut impl FnMut() -> Result<SourceGeneration, Error>,
    alloc_revision: &mut impl FnMut() -> Result<SourceRevision, Error>,
) -> Result<Vec<PinnedPlugin>, Error> {
    if inputs.is_empty() {
        return Err(Error::InvalidSelection(
            "at least one plugin must be selected".into(),
        ));
    }
    let active_count = inputs.iter().filter(|item| item.active).count();
    if active_count > 1 {
        return Err(Error::InvalidSelection(
            "at most one active plugin may be selected".into(),
        ));
    }
    let mut remaining = source_budget;
    let mut pinned = Vec::with_capacity(inputs.len());
    for item in inputs {
        if item.name.is_empty() {
            return Err(Error::InvalidSelection(
                "plugin name cannot be empty".into(),
            ));
        }
        let generation = alloc_generation()?;
        let revision = alloc_revision()?;
        let (source, path) = match &item.source {
            PluginSource::File(path) => {
                let abs_path = std::fs::canonicalize(path).map_err(|e| Error::SourceLoad {
                    plugin: item.name.clone(),
                    detail: format!("canonicalize {e}"),
                })?;
                let file = FileSource::open_autonomous(&abs_path, generation).map_err(|e| {
                    Error::SourceLoad {
                        plugin: item.name.clone(),
                        detail: format!("open {e:?}"),
                    }
                })?;
                let snapshot = snapshot_coherent_within_budget(&file, remaining, generation, None)
                    .map_err(|e| Error::SourceLoad {
                        plugin: item.name.clone(),
                        detail: format!("snapshot {e:?}"),
                    })?;
                let Some(file_id) = snapshot.identity().file_identity() else {
                    return Err(Error::SourceLoad {
                        plugin: item.name.clone(),
                        detail: "missing pinned file identity".into(),
                    });
                };
                if !abs_path.is_absolute()
                    || file_id.path.as_deref() != Some(abs_path.as_path())
                    || !file_id.snapshot.identity.has_strong_file_id()
                {
                    return Err(Error::SourceLoad {
                        plugin: item.name.clone(),
                        detail: "unverifiable pinned file identity".into(),
                    });
                }
                (snapshot, Some(abs_path))
            }
            PluginSource::Memory(bytes) => {
                let size = bytes.len() as u64;
                if size > remaining {
                    return Err(Error::SourceBudgetExceeded {
                        plugin: item.name.clone(),
                        size,
                        remaining,
                    });
                }
                (MemorySource::from_vec(bytes.clone(), generation), None)
            }
        };
        let used = source.as_slice().len() as u64;
        remaining = remaining
            .checked_sub(used)
            .ok_or_else(|| Error::SourceBudgetExceeded {
                plugin: item.name.clone(),
                size: used,
                remaining,
            })?;
        pinned.push(PinnedPlugin {
            name: item.name.clone(),
            path,
            source,
            revision,
            active: item.active,
        });
    }
    Ok(pinned)
}

pub(crate) enum CandidateMode {
    Open,
    VerifySaved,
    Reload,
}

impl crate::Document {
    pub(crate) fn prepare_candidate(
        &mut self,
        request: crate::OpenRequest,
        cancel: CancelControl,
        mode: CandidateMode,
    ) -> Result<CandidateOutcome, Error> {
        let mut source_budget = self.config.source_budget;
        let base = if matches!(mode, CandidateMode::Reload) {
            if request.plugins.len() > ck_store::RegistryLimits::default().max_plugins
                || request.plugins.iter().any(|p| p.name.len() > 255)
            {
                return Err(Error::InvalidSelection(
                    "reload selection exceeds session limits".into(),
                ));
            }
            source_budget = source_budget.min(512 << 20);
            Some(&self.state.as_ref().ok_or(Error::NoDocument)?.view)
        } else {
            None
        };
        let mut next_gen = self.next_source_generation;
        let mut next_rev = self.next_source_revision;
        let pinned = load_pinned_sources(
            &request.plugins,
            source_budget,
            &mut || {
                let current = next_gen;
                next_gen = current.checked_add(1).ok_or(Error::RevisionExhausted)?;
                Ok(SourceGeneration::new(current))
            },
            &mut || {
                let current = next_rev;
                next_rev = current.checked_add(1).ok_or(Error::RevisionExhausted)?;
                Ok(SourceRevision(current))
            },
        )?;
        if matches!(mode, CandidateMode::VerifySaved) {
            self.state
                .as_ref()
                .ok_or(Error::NoDocument)?
                .verify_reopen(&pinned)?;
        }
        self.next_source_generation = next_gen;
        self.next_source_revision = next_rev;
        run_candidate(&mut self.session, pinned, &cancel, base)
    }
}

fn run_candidate(
    session: &mut Session,
    pinned: Vec<PinnedPlugin>,
    cancel: &CancelControl,
    base: Option<&View>,
) -> Result<CandidateOutcome, Error> {
    let mut diagnostics = CandidateDiagnostics::default();
    let mut has_usage = false;
    let plugins: Vec<_> = pinned.iter().map(PinnedPlugin::as_session_plugin).collect();
    let observe = |event: Progress<'_>| {
        let phase = match &event {
            Progress::Begin(phase) => {
                diagnostics.phases_started.push(*phase);
                *phase
            }
            Progress::Prepared(data) => {
                let reg = &data.registry;
                diagnostics.prepared_forms = Some(reg.forms_in_encounter_order().len());
                diagnostics.prepared_versions = Some(reg.versions_in_load_order().len());
                diagnostics.unkeyed_records = Some(reg.unkeyed_records_in_load_order().len());
                Phase::PrepareStore
            }
            Progress::Linked(edges) => {
                diagnostics.link_edges = Some(*edges);
                Phase::Links
            }
            Progress::Strings(coverage) => {
                diagnostics.table_coverage = Some(*coverage);
                Phase::Strings
            }
            Progress::Validated(reg, forms) => {
                let mut counts = ScopeCounts {
                    total_forms: forms.len(),
                    ..ScopeCounts::default()
                };
                for form in *forms {
                    if form.usage != UsageEvidence::NotSupplied {
                        has_usage = true;
                    }
                    counts.diagnostics += form.diagnostics.len();
                    if !form.diagnostics.is_empty()
                        && diagnostics.validation_samples.len() < MAX_DIAGNOSTIC_SAMPLES
                    {
                        if let Some(version) = form
                            .winner
                            .active_version()
                            .and_then(|h| reg.version(h).ok())
                        {
                            let file = reg
                                .plugin(version.plugin_idx)
                                .map(|p| p.key.canonical_name().to_owned())
                                .unwrap_or_else(|| "?".to_owned());
                            diagnostics.validation_samples.push(ValidationDiagnostic {
                                file,
                                record_seq: version.record_seq,
                                offset: version.header_span.offset,
                                kind: String::from_utf8_lossy(&version.record_type().0)
                                    .into_owned(),
                                raw_form_id: version.raw_form_id(),
                                count: form.diagnostics.len(),
                                first: ck_session::first_diagnostic(reg, form),
                            });
                        }
                    }
                    match form.scope {
                        Scope::PartialFormList => counts.partial_flst += 1,
                        Scope::NativeOnly { .. } => counts.native_only += 1,
                        Scope::Inactive => counts.inactive += 1,
                        Scope::Blocked => counts.blocked += 1,
                    }
                }
                diagnostics.scope_counts = Some(counts);
                Phase::Validate
            }
        };
        if cancel.should_cancel(phase) {
            diagnostics.cancelled_at = Some(phase);
            false
        } else {
            true
        }
    };
    let result = match base {
        None => session.load_observed(&plugins, None, None, observe),
        Some(view) => session
            .stage_reload_observed(view, &plugins, observe)
            .and_then(ck_session::StagedReload::commit),
    };
    let view = match result {
        Ok(view) => view,
        Err(error) => {
            if let Some(cancelled_phase) = diagnostics.cancelled_at {
                return Err(Error::Cancelled {
                    phase: cancelled_phase,
                    diagnostics,
                });
            }
            return Err(Error::OpenFailed {
                phase: error.phase,
                detail: error.detail,
                diagnostics,
            });
        }
    };
    let summaries = summarize_plugins(&view, &pinned);
    Ok(CandidateOutcome {
        view,
        pinned,
        plugins: summaries,
        diagnostics,
        has_usage,
    })
}

pub(crate) fn summarize_plugins(view: &View, pinned: &[PinnedPlugin]) -> Vec<PluginSummary> {
    view.registry()
        .plugins()
        .iter()
        .map(|record| {
            let path = pinned
                .iter()
                .find(|p| p.name.as_bytes() == record.key.raw_name().as_bytes())
                .and_then(|p| p.path.clone());
            PluginSummary {
                plan_index: record.plan_index,
                canonical_name: record.key.canonical_name().to_owned(),
                raw_name: record.key.raw_name().to_owned(),
                is_active: record.role.is_active,
                is_effective_master: record.role.is_effective_master,
                is_base_master: record.role.is_base_master,
                is_localized: record.file_localized,
                version_count: record.versions.len(),
                group_count: record.all_groups.len(),
                unkeyed_count: record.unkeyed_records.len(),
                revision: record.revision,
                path,
            }
        })
        .collect()
}
