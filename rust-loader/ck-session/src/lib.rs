#![forbid(unsafe_code)]

mod pipeline;
mod reload;
pub use ck_init::Target;
use ck_io::ByteSource;
use ck_masters::SourceRevision;
use ck_resources::ResourceCatalog;
use ck_store::{FormHandle, FormRegistry};
use ck_strings::TableRequest;
use ck_usage::Usage;
use ck_validate::{Scope, UsageEvidence};
pub use reload::StagedReload;
use std::ops::{Deref, Range};
use std::sync::{Arc, RwLock, Weak};

pub fn first_diagnostic(registry: &FormRegistry, row: &ck_validate::FormReport) -> String {
    let Some(diagnostic) = row.diagnostics.first() else {
        return "none".into();
    };
    let ck_validate::Diagnostic::Unbound { path, raw, status } = diagnostic else {
        return format!("{diagnostic:?}");
    };
    let summary = format!("Unbound {path} raw={raw:08X} {status:?}");
    let Some((_, fact)) = row
        .winner
        .active_version()
        .and_then(|h| registry.version(h).ok())
        .and_then(|v| v.retained_fields())
        .and_then(|body| {
            body.form_references()
                .find(|(p, f)| p == path && f.raw_u32() == *raw)
        })
    else {
        return summary;
    };
    match &fact.resolution {
        ck_keys::RawResolution::Unresolved { status: reason, .. } => {
            format!("{summary} reason={reason:?}")
        }
        ck_keys::RawResolution::Resolved(target) => format!(
            "{summary} namespace={} local={:06X}",
            target.stable_key.namespace().canonical_name(),
            target.stable_key.local().raw()
        ),
        ck_keys::RawResolution::Null { .. } => summary,
    }
}

pub struct Plugin<'a> {
    pub name: &'a [u8],
    pub revision: Option<SourceRevision>,
    pub active: bool,
    pub source: &'a (dyn ByteSource + Sync),
}

pub struct Tables<'a> {
    pub catalog: &'a ResourceCatalog,
    pub requests: &'a [TableRequest],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Admission,
    Sources,
    Masters,
    Keys,
    PrepareStore,
    Resources,
    Strings,
    Links,
    Usage,
    Init,
    Validate,
    Publish,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub phase: Phase,
    pub detail: String,
}

impl Error {
    fn new(phase: Phase, detail: impl Into<String>) -> Self {
        Self {
            phase,
            detail: detail.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub raw: u32,
    pub target: Target,
}

#[derive(Debug)]
pub struct Form {
    pub handle: FormHandle,
    pub winner: ck_store::WinnerOutcome,
    pub scope: Scope,
    pub usage: UsageEvidence,
    slots: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableCoverage {
    NotRequested,
    VerifiedRequests { tables: usize, entries: usize },
}

pub struct Snapshot {
    generation: u64,
    registry: FormRegistry,
    forms: Box<[Form]>,
    slots: Box<[Slot]>,
    tables: TableCoverage,
    charge: u64,
    stage: StageLimits,
}

impl Snapshot {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn registry(&self) -> &FormRegistry {
        &self.registry
    }
    pub fn forms(&self) -> &[Form] {
        &self.forms
    }
    pub fn slots_at(&self, row: usize) -> Option<&[Slot]> {
        self.forms.get(row).map(|f| &self.slots[f.slots.clone()])
    }
    pub fn tables(&self) -> TableCoverage {
        self.tables
    }
    pub fn stage_limits(&self) -> StageLimits {
        self.stage
    }
    pub fn retained_charge(&self) -> u64 {
        self.charge
    }
}

#[derive(Clone)]
pub struct View(Arc<Snapshot>);

impl Deref for View {
    type Target = Snapshot;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Clone, Default)]
pub struct Reader(Arc<RwLock<Option<View>>>);

impl Reader {
    pub fn current(&self) -> Option<View> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StageLimits {
    pub registry_bytes: u64,
    pub copied_bytes: u64,
    pub structural_bytes: u64,
    pub forms: usize,
    pub compact_opaque_records: bool,
    pub ck_1_11_246: bool,
    pub prep_workers: usize,
    pub prep_batch_size: usize,
}

impl Default for StageLimits {
    fn default() -> Self {
        Self {
            registry_bytes: ck_store::DEFAULT_MAX_TOTAL_MEMORY_BYTES,
            copied_bytes: 16 << 20,
            structural_bytes: ck_fields::DEFAULT_MAX_STRUCTURAL_BYTES,
            forms: ck_store::DEFAULT_MAX_FORMS,
            compact_opaque_records: false,
            ck_1_11_246: false,
            prep_workers: 1,
            prep_batch_size: 1,
        }
    }
}

pub enum Progress<'a> {
    Begin(Phase),
    Prepared(&'a ck_store::PrepRegistrySummary),
    Linked(usize),
    Strings(TableCoverage),
    Validated(&'a FormRegistry, &'a [ck_validate::FormReport]),
}

impl Progress<'_> {
    fn phase(&self) -> Phase {
        match self {
            Progress::Begin(p) => *p,
            Progress::Prepared(_) => Phase::PrepareStore,
            Progress::Linked(_) => Phase::Links,
            Progress::Strings(_) => Phase::Strings,
            Progress::Validated(..) => Phase::Validate,
        }
    }
}

struct Admission {
    generation: u64,
    free: u64,
}

pub struct Session {
    plain_memory_count: Option<usize>,
    limits: StageLimits,
    reader: Reader,
    live: Vec<(Weak<Snapshot>, u64)>,
    next: Option<u64>,
    max_generations: usize,
    budget: u64,
}

pub type UsageCollector<'a> = &'a mut dyn FnMut(&FormRegistry, &mut Usage) -> Result<(), String>;

impl Session {
    pub fn new(max_generations: usize, retained_byte_budget: u64) -> Self {
        Self {
            reader: Reader::default(),
            plain_memory_count: None,
            limits: StageLimits::default(),
            live: vec![],
            next: Some(1),
            max_generations,
            budget: retained_byte_budget,
        }
    }
    pub fn with_stage_limits(mut self, limits: StageLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn reader(&self) -> Reader {
        self.reader.clone()
    }

    pub fn is_standalone_memory(&self) -> bool {
        self.plain_memory_count == Some(1)
    }

    pub fn unpublish(&mut self) -> bool {
        let retired = self
            .reader
            .0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let cleared = retired.is_some();
        self.plain_memory_count = None;
        drop(retired);
        self.live.retain(|(w, _)| w.strong_count() != 0);
        cleared
    }

    pub fn load(&mut self, plugins: &[Plugin<'_>]) -> Result<View, Error> {
        self.load_with(plugins, None, None, |_| true)
    }

    pub fn load_with(
        &mut self,
        plugins: &[Plugin<'_>],
        tables: Option<Tables<'_>>,
        usage: Option<UsageCollector<'_>>,
        mut proceed: impl FnMut(Phase) -> bool,
    ) -> Result<View, Error> {
        self.load_observed(plugins, tables, usage, |event| match event {
            Progress::Begin(phase) => proceed(phase),
            _ => true,
        })
    }

    pub fn load_observed(
        &mut self,
        plugins: &[Plugin<'_>],
        tables: Option<Tables<'_>>,
        usage: Option<UsageCollector<'_>>,
        mut proceed: impl FnMut(Progress<'_>) -> bool,
    ) -> Result<View, Error> {
        let mut gate = |event: Progress<'_>| {
            let phase = event.phase();
            if proceed(event) {
                Ok(())
            } else {
                Err(Error::new(phase, "cancelled at phase boundary"))
            }
        };
        gate(Progress::Begin(Phase::Admission))?;
        let admission = self.admit()?;
        let plain = tables.is_none() && usage.is_none();
        let snapshot = pipeline::build(
            admission,
            pipeline::Order::Resolve,
            plugins,
            tables,
            usage,
            self.limits,
            &mut gate,
        )?;
        let plain_memory_count = (plain
            && plugins
                .iter()
                .all(|p| ck_io::concrete_memory_source(p.source).is_some()))
        .then_some(plugins.len());
        Ok(self.publish(snapshot, plain_memory_count))
    }

    fn admit(&mut self) -> Result<Admission, Error> {
        self.live.retain(|(w, _)| w.strong_count() != 0);
        let free = self
            .live
            .iter()
            .try_fold(self.budget, |n, (_, used)| n.checked_sub(*used))
            .unwrap_or(0);
        if self.live.len() >= self.max_generations || free < std::mem::size_of::<Snapshot>() as u64
        {
            return Err(Error::new(
                Phase::Admission,
                "retained generation budget exceeded",
            ));
        }
        let generation = self
            .next
            .ok_or_else(|| Error::new(Phase::Admission, "generation space exhausted"))?;
        Ok(Admission { generation, free })
    }

    fn publish(&mut self, snapshot: Snapshot, plain_memory_count: Option<usize>) -> View {
        let generation = snapshot.generation;
        let snapshot = Arc::new(snapshot);
        self.live.push((Arc::downgrade(&snapshot), snapshot.charge));
        self.next = generation.checked_add(1);
        let view = View(snapshot);
        let retired = self
            .reader
            .0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .replace(view.clone());
        self.plain_memory_count = plain_memory_count;
        drop(retired);
        view
    }
}

#[cfg(test)]
mod unpublish_tests {
    use super::*;
    use ck_io::{MemorySource, SourceGeneration};

    fn minimal_plugin_bytes() -> Vec<u8> {
        let mut bytes = b"TES4".to_vec();
        bytes.extend(18u32.to_le_bytes());
        bytes.extend([0u8; 16]);
        bytes.extend(b"HEDR");
        bytes.extend(12u16.to_le_bytes());
        bytes.extend(0.95f32.to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(0x800u32.to_le_bytes());
        bytes
    }

    #[test]
    fn unpublish_clears_reader_preserves_held_view_and_monotonic_generation() {
        let src = MemorySource::from_vec(minimal_plugin_bytes(), SourceGeneration::new(1));
        let plugin = Plugin {
            name: b"Test.esp",
            revision: None,
            active: false,
            source: &src,
        };
        let mut session = Session::new(1, 1 << 20);
        let reader = session.reader();
        assert!(reader.current().is_none());
        assert!(!session.unpublish());

        let v1 = session.load(&[plugin]).unwrap();
        assert_eq!(v1.generation(), 1);
        assert_eq!(reader.current().unwrap().generation(), 1);

        assert!(session.unpublish());
        assert!(reader.current().is_none());
        assert!(!session.unpublish());
        assert_eq!(v1.generation(), 1);
        assert_eq!(v1.forms().len(), 0);

        let src2 = MemorySource::from_vec(minimal_plugin_bytes(), SourceGeneration::new(2));
        let plugin2 = Plugin {
            name: b"Test.esp",
            revision: None,
            active: false,
            source: &src2,
        };
        let err = session.load(&[plugin2]).err().unwrap();
        assert_eq!(err.phase, Phase::Admission);
        assert!(reader.current().is_none());

        drop(v1);
        let plugin3 = Plugin {
            name: b"Test.esp",
            revision: None,
            active: false,
            source: &src2,
        };
        let v2 = session.load(&[plugin3]).unwrap();
        assert_eq!(v2.generation(), 2);
        assert_eq!(reader.current().unwrap().generation(), 2);

        drop(v2);
        assert!(session.unpublish());
        assert!(reader.current().is_none());
    }
}
