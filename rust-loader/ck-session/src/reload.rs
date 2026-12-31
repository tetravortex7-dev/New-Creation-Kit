use super::{pipeline, Error, Phase, Plugin, Progress, Session, Snapshot, View};
use ck_io::{concrete_memory_source, validate_for_publication};
use ck_masters::{parse_plugin_key, SourceRevision};
use std::sync::Arc;

const MAX_SOURCE_BYTES: u64 = 512 << 20;
const MAX_NAME_BYTES: usize = 255;

#[must_use]
pub struct StagedReload<'a> {
    writer: &'a mut Session,
    plugins: &'a [Plugin<'a>],
    candidate: Snapshot,
}

impl StagedReload<'_> {
    pub fn generation(&self) -> u64 {
        self.candidate.generation()
    }

    pub fn cancel(self) {}

    pub fn commit(self) -> Result<View, Error> {
        for (source, record) in self.plugins.iter().zip(self.candidate.registry().plugins()) {
            if source.source.identity() != &record.source_identity {
                return Err(Error::new(Phase::Publish, "staged source identity changed"));
            }
            verify_source(source, Phase::Publish)?;
        }
        Ok(self
            .writer
            .publish(self.candidate, Some(self.plugins.len())))
    }
}

fn verify_source(plugin: &Plugin<'_>, phase: Phase) -> Result<(), Error> {
    let source = concrete_memory_source(plugin.source)
        .ok_or_else(|| Error::new(phase, "reload requires a concrete memory source"))?;
    validate_for_publication(source).map_err(|e| Error::new(phase, format!("{e:?}")))?;
    if let Some(origin) = plugin.source.identity().file_identity() {
        if !origin.path.as_ref().is_some_and(|p| p.is_absolute()) {
            return Err(Error::new(phase, "reload requires an absolute origin path"));
        }
        source
            .validate_origin_path()
            .map_err(|e| Error::new(phase, format!("{e:?}")))?;
    }
    Ok(())
}

fn positive(revision: Option<SourceRevision>) -> Result<SourceRevision, Error> {
    revision
        .filter(|r| r.0 > 0)
        .ok_or_else(|| Error::new(Phase::Sources, "positive source revision required"))
}

fn check_request(base: &View, plugins: &[Plugin<'_>], append: bool) -> Result<(), Error> {
    let current = base.registry();
    if plugins.is_empty() || plugins.len() > ck_store::RegistryLimits::default().max_plugins {
        return Err(Error::new(
            Phase::Sources,
            "plugin count is outside the supported range",
        ));
    }
    if append && plugins.len() <= current.plugins().len() {
        return Err(Error::new(
            Phase::Admission,
            "incremental load requires an addition",
        ));
    }
    for record in current.plugins() {
        positive(record.revision)?;
    }
    let mut remaining = MAX_SOURCE_BYTES;
    for (i, p) in plugins.iter().enumerate() {
        if p.name.len() > MAX_NAME_BYTES {
            return Err(Error::new(Phase::Sources, "reload plugin name too long"));
        }
        verify_source(p, Phase::Sources)?;
        remaining = remaining
            .checked_sub(p.source.len())
            .ok_or_else(|| Error::new(Phase::Sources, "reload source budget exceeded"))?;
        let revision = positive(p.revision)?;
        let key = parse_plugin_key(p.name, current.name_policy())
            .map_err(|e| Error::new(Phase::Sources, format!("{e:?}")))?;
        if append {
            if let Some(old) = current.plugins().get(i) {
                if old.key.raw_name().as_bytes() != p.name
                    || old.role.is_active != p.active
                    || old.revision != p.revision
                    || &old.source_identity != p.source.identity()
                {
                    return Err(Error::new(Phase::Sources, "incremental prefix changed"));
                }
            }
        }
        if let Some(old) = current.plugin_by_key(&key) {
            let previous = positive(old.revision)?;
            let identity = p.source.identity();
            let stale = if identity == &old.source_identity {
                revision != previous
            } else {
                revision <= previous || identity.generation() <= old.source_identity.generation()
            };
            if stale {
                return Err(Error::new(
                    Phase::Sources,
                    format!(
                        "stale or inconsistent revision for {}",
                        key.canonical_name()
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn phase_only(mut proceed: impl FnMut(Phase) -> bool) -> impl FnMut(Progress<'_>) -> bool {
    move |event| match event {
        Progress::Begin(phase) => proceed(phase),
        _ => true,
    }
}

impl Session {
    pub fn stage_incremental<'a>(
        &'a mut self,
        base: &View,
        plugins: &'a [Plugin<'a>],
        proceed: impl FnMut(Phase) -> bool,
    ) -> Result<StagedReload<'a>, Error> {
        self.stage_change(base, plugins, true, phase_only(proceed))
    }

    pub fn stage_reload<'a>(
        &'a mut self,
        base: &View,
        plugins: &'a [Plugin<'a>],
        proceed: impl FnMut(Phase) -> bool,
    ) -> Result<StagedReload<'a>, Error> {
        self.stage_reload_observed(base, plugins, phase_only(proceed))
    }

    pub fn stage_reload_observed<'a>(
        &'a mut self,
        base: &View,
        plugins: &'a [Plugin<'a>],
        proceed: impl FnMut(Progress<'_>) -> bool,
    ) -> Result<StagedReload<'a>, Error> {
        self.stage_change(base, plugins, false, proceed)
    }

    fn stage_change<'a>(
        &'a mut self,
        base: &View,
        plugins: &'a [Plugin<'a>],
        append: bool,
        mut proceed: impl FnMut(Progress<'_>) -> bool,
    ) -> Result<StagedReload<'a>, Error> {
        if !self
            .reader
            .current()
            .is_some_and(|v| Arc::ptr_eq(&v.0, &base.0))
        {
            return Err(Error::new(
                Phase::Admission,
                "expected the current published view",
            ));
        }
        if self.plain_memory_count.is_none() {
            return Err(Error::new(
                Phase::Admission,
                "reload requires a plain memory publication",
            ));
        }
        let mut gate = |event: Progress<'_>| {
            let phase = event.phase();
            let sources = matches!(event, Progress::Begin(Phase::Sources));
            if !proceed(event) {
                return Err(Error::new(phase, "cancelled at phase boundary"));
            }
            if sources {
                check_request(base, plugins, append)?;
            }
            Ok(())
        };
        gate(Progress::Begin(Phase::Admission))?;
        let admission = self.admit()?;
        let candidate = pipeline::build(
            admission,
            pipeline::Order::Exact,
            plugins,
            None,
            None,
            self.limits,
            &mut gate,
        )?;
        Ok(StagedReload {
            writer: self,
            plugins,
            candidate,
        })
    }
}
