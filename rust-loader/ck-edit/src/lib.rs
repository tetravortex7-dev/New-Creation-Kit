#![forbid(unsafe_code)]

use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned, SpanSpace};
use ck_session::{Session, Slot, View};
use ck_store::{ContributionKind, FormHandle, PluginIdx, VersionHandle};
use ck_validate::{Scope, UsageEvidence};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Revision {
    owner: Arc<()>,
    sequence: u64,
}

impl Revision {
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error {
    NoSnapshot,
    NoActiveFile,
    StaleRevision,
    UnknownForm,
    NotActiveOwnDefinition,
    IncompleteSchema,
    UsageNotRebuildable,
    NoSlot,
    UnsupportedRemap,
    IncompleteDependencies,
    NoHistory,
    HistoryLimit,
    RevisionExhausted,
}

#[derive(Debug, Copy, Clone)]
pub enum Operation {
    ReplaceListSlot {
        form: FormHandle,
        index: usize,
        original_value_from: usize,
    },
    CreateForm,
    DuplicateForm(FormHandle),
    DeleteForm(FormHandle),
    RemoveOverride(FormHandle),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Change {
    pub form: FormHandle,
    pub version: VersionHandle,
    pub index: usize,
    pub file_offset: u64,
    pub before: Slot,
    pub after: Slot,
}

type Key = (usize, usize);

pub struct Editor<'s> {
    _writer: &'s mut Session,
    base: View,
    active: PluginIdx,
    rows: HashMap<FormHandle, usize>,
    has_usage: bool,
    revision: Revision,
    changes: BTreeMap<Key, Change>,
    undo: Vec<(Key, Option<Change>)>,
    history_limit: usize,
}

impl<'s> Editor<'s> {
    pub fn new(writer: &'s mut Session, history_limit: usize) -> Result<Self, Error> {
        let base = writer.reader().current().ok_or(Error::NoSnapshot)?;
        let active = base
            .registry()
            .active_plugin_idx()
            .ok_or(Error::NoActiveFile)?;
        let rows = base
            .forms()
            .iter()
            .enumerate()
            .map(|(i, f)| (f.handle, i))
            .collect();
        let has_usage = base
            .forms()
            .iter()
            .any(|f| f.usage != UsageEvidence::NotSupplied);
        Ok(Self {
            _writer: writer,
            base,
            active,
            rows,
            has_usage,
            revision: Revision {
                owner: Arc::new(()),
                sequence: 0,
            },
            changes: BTreeMap::new(),
            undo: Vec::new(),
            history_limit,
        })
    }
    pub fn base(&self) -> &View {
        &self.base
    }
    pub fn active_file(&self) -> PluginIdx {
        self.active
    }
    pub fn revision(&self) -> Revision {
        self.revision.clone()
    }
    pub fn changes(&self) -> impl ExactSizeIterator<Item = &Change> {
        self.changes.values()
    }
    fn check(&self, revision: &Revision) -> Result<(), Error> {
        if Arc::ptr_eq(&self.revision.owner, &revision.owner)
            && self.revision.sequence == revision.sequence
        {
            Ok(())
        } else {
            Err(Error::StaleRevision)
        }
    }
    fn next(&self) -> Result<u64, Error> {
        self.revision
            .sequence
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)
    }
    fn row(&self, form: FormHandle) -> Result<usize, Error> {
        self.rows.get(&form).copied().ok_or(Error::UnknownForm)
    }
    fn value(&self, key: Key, original: Slot) -> Slot {
        self.changes.get(&key).map_or(original, |c| c.after)
    }
    pub fn projected_slot(&self, form: FormHandle, index: usize) -> Result<Slot, Error> {
        let row = self.row(form)?;
        let original = *self
            .base
            .slots_at(row)
            .and_then(|s| s.get(index))
            .ok_or(Error::NoSlot)?;
        Ok(self.value((row, index), original))
    }
    pub fn projected_incoming(
        &self,
        target: FormHandle,
    ) -> Result<Vec<(FormHandle, usize)>, Error> {
        self.row(target)?;
        let mut result = Vec::new();
        for (row, form) in self.base.forms().iter().enumerate() {
            for (i, original) in self.base.slots_at(row).unwrap().iter().copied().enumerate() {
                let slot = self.value((row, i), original);
                let Some(physical) = slot.target.physical() else {
                    continue;
                };
                if self
                    .base
                    .registry()
                    .version(physical)
                    .map_err(|_| Error::UnknownForm)?
                    .form_handle
                    == target
                {
                    result.push((form.handle, i));
                }
            }
        }
        Ok(result)
    }
    pub fn apply(&mut self, revision: &Revision, op: Operation) -> Result<Revision, Error> {
        self.check(revision)?;
        let (form, index, from) = match op {
            Operation::ReplaceListSlot {
                form,
                index,
                original_value_from,
            } => (form, index, original_value_from),
            Operation::CreateForm => return Err(Error::UnsupportedRemap),
            Operation::DuplicateForm(f) => {
                self.row(f)?;
                return Err(Error::UnsupportedRemap);
            }
            Operation::DeleteForm(f) | Operation::RemoveOverride(f) => {
                self.row(f)?;
                return Err(Error::IncompleteDependencies);
            }
        };
        let row = self.row(form)?;
        let state = &self.base.forms()[row];
        let registry = self.base.registry();
        let winner = state
            .winner
            .active_version()
            .ok_or(Error::NotActiveOwnDefinition)?;
        let v = registry.version(winner).map_err(|_| Error::UnknownForm)?;
        if v.plugin_idx != self.active
            || v.namespace_idx != self.active
            || v.contribution_kind != ContributionKind::InitialOwnDefinition
            || registry
                .form(form)
                .map_err(|_| Error::UnknownForm)?
                .versions
                .as_slice()
                != [winner]
        {
            return Err(Error::NotActiveOwnDefinition);
        }
        if state.scope != Scope::PartialFormList || v.is_compressed || v.raw_flags().raw() != 0 {
            return Err(Error::IncompleteSchema);
        }
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let slots = self.base.slots_at(row).unwrap();
        let original = *slots.get(index).ok_or(Error::NoSlot)?;
        let replacement = *slots.get(from).ok_or(Error::NoSlot)?;
        let facts = v.retained_fields.as_ref().ok_or(Error::IncompleteSchema)?;
        let RecordBodyOwned::Parsed { entries, .. } = &facts.body else {
            return Err(Error::IncompleteSchema);
        };
        if slots.len() != entries.len() {
            return Err(Error::IncompleteSchema);
        }
        let mut offset = None;
        for (i, (entry, slot)) in entries.iter().zip(slots).enumerate() {
            let FieldEntryOwned::Known {
                framing,
                value: FieldValueOwned::FormIdRef(id),
                ..
            } = entry
            else {
                return Err(Error::IncompleteSchema);
            };
            if framing.tag.0 != *b"LNAM"
                || framing.data_span.len != 4
                || id.raw.raw() != slot.raw
                || !matches!(framing.space, SpanSpace::SourceFile { .. })
                || framing.data_span.offset < v.payload_span.offset
                || framing
                    .data_span
                    .checked_end()
                    .zip(v.payload_span.checked_end())
                    .is_none_or(|(end, limit)| end > limit)
            {
                return Err(Error::IncompleteSchema);
            }
            if i == index {
                offset = Some(framing.data_span.offset);
            }
        }
        let key = (row, index);
        if self.value(key, original) == replacement {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        let new = Change {
            form,
            version: winner,
            index,
            file_offset: offset.ok_or(Error::NoSlot)?,
            before: original,
            after: replacement,
        };
        self.undo.push((key, self.changes.get(&key).copied()));
        if original == replacement {
            self.changes.remove(&key);
        } else {
            self.changes.insert(key, new);
        }
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub fn undo(&mut self, revision: &Revision) -> Result<Revision, Error> {
        self.check(revision)?;
        if self.undo.is_empty() {
            return Err(Error::NoHistory);
        }
        let next = self.next()?;
        let (key, prior) = self.undo.pop().unwrap();
        if let Some(c) = prior {
            self.changes.insert(key, c);
        } else {
            self.changes.remove(&key);
        }
        self.revision.sequence = next;
        Ok(self.revision())
    }
}
