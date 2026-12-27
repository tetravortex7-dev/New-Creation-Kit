#![forbid(unsafe_code)]

mod pipeline;
use ck_io::ByteSource;
use ck_masters::SourceRevision;
use ck_resources::ResourceCatalog;
use ck_store::{FormHandle, FormRegistry, VersionHandle};
use ck_strings::TableRequest;
use ck_usage::Usage;
use ck_validate::{Scope, UsageEvidence};
use std::ops::{Deref, Range};
use std::sync::{Arc, RwLock, Weak};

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
    pub target: VersionHandle,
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

pub struct Session {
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
            live: vec![],
            next: Some(1),
            max_generations,
            budget: retained_byte_budget,
        }
    }
    pub fn reader(&self) -> Reader {
        self.reader.clone()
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
        let mut gate = |phase| {
            if proceed(phase) {
                Ok(())
            } else {
                Err(Error::new(phase, "cancelled before phase"))
            }
        };
        gate(Phase::Admission)?;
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
        let snapshot = pipeline::build(generation, free, plugins, tables, usage, &mut gate)?;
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
        drop(retired);
        Ok(view)
    }
}
