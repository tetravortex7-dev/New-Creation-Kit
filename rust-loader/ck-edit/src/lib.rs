#![forbid(unsafe_code)]

use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned, SpanSpace};
use ck_session::{Session, Slot, View};
use ck_store::{ContributionKind, FormHandle, PluginIdx, VersionHandle, VersionRecord};
use ck_validate::{Scope, UsageEvidence};
use std::collections::{BTreeMap, HashMap};
use std::mem::size_of;
use std::sync::Arc;

pub const DEFAULT_GROUP_HISTORY_BUDGET_BYTES: usize = 1 << 20;
pub const SWAP_GROUP_HISTORY_ENTRY_BYTES: usize = size_of::<[SwapSlotPrior; 2]>();
pub const MOVE_GROUP_HISTORY_SLOT_BYTES: usize = size_of::<Option<Change>>();

pub const fn move_group_history_entry_bytes(affected_slots: usize) -> Option<usize> {
    affected_slots.checked_mul(MOVE_GROUP_HISTORY_SLOT_BYTES)
}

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
    HistoryBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    RevisionExhausted,
}

#[derive(Debug, Copy, Clone)]
pub enum Operation {
    ReplaceListSlot {
        form: FormHandle,
        index: usize,
        original_value_from: usize,
    },
    SwapListSlots {
        form: FormHandle,
        index_a: usize,
        index_b: usize,
    },
    MoveListSlot {
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    },
    RevertFormChanges(FormHandle),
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

#[derive(Copy, Clone)]
struct SwapSlotPrior {
    index: usize,
    prior: Option<Change>,
}

enum UndoEntry {
    Single {
        key: Key,
        prior: Option<Change>,
    },
    Group {
        row: usize,
        prior: Box<[Change]>,
    },
    Swap {
        row: usize,
        prior: Box<[SwapSlotPrior; 2]>,
    },
    Move {
        row: usize,
        start_index: usize,
        prior: Box<[Option<Change>]>,
    },
}

pub struct Editor<'s> {
    _writer: &'s mut Session,
    base: View,
    active: PluginIdx,
    rows: HashMap<FormHandle, usize>,
    has_usage: bool,
    revision: Revision,
    changes: BTreeMap<Key, Change>,
    undo: Vec<UndoEntry>,
    history_limit: usize,
    group_history_bytes: usize,
    group_history_budget_bytes: usize,
}

pub fn validate_writable_flst_row(
    view: &View,
    active: PluginIdx,
    row: usize,
    form: FormHandle,
    has_usage: bool,
) -> Result<VersionHandle, Error> {
    let (winner, version) = validate_flst_header(view, active, row, form, has_usage)?;
    let slots = view.slots_at(row).ok_or(Error::UnknownForm)?;
    validate_flst_lnam_framing(version, slots, [None, None])?;
    Ok(winner)
}

fn validate_flst_header<'v>(
    view: &'v View,
    active: PluginIdx,
    row: usize,
    form: FormHandle,
    has_usage: bool,
) -> Result<(VersionHandle, &'v VersionRecord), Error> {
    let state = view.forms().get(row).ok_or(Error::UnknownForm)?;
    if state.handle != form {
        return Err(Error::UnknownForm);
    }
    let registry = view.registry();
    let winner = state
        .winner
        .active_version()
        .ok_or(Error::NotActiveOwnDefinition)?;
    let v = registry.version(winner).map_err(|_| Error::UnknownForm)?;
    if v.plugin_idx != active
        || v.namespace_idx != active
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
    if has_usage {
        return Err(Error::UsageNotRebuildable);
    }
    Ok((winner, v))
}

fn validate_flst_lnam_entries<'v>(
    v: &'v VersionRecord,
    slots: &[Slot],
) -> Result<&'v [FieldEntryOwned], Error> {
    let facts = v.retained_fields.as_ref().ok_or(Error::IncompleteSchema)?;
    let RecordBodyOwned::Parsed { entries, .. } = &facts.body else {
        return Err(Error::IncompleteSchema);
    };
    if slots.len() != entries.len() {
        return Err(Error::IncompleteSchema);
    }
    let mut prev_end: Option<u64> = None;
    for (entry, slot) in entries.iter().zip(slots) {
        let FieldEntryOwned::Known {
            framing,
            value: FieldValueOwned::FormIdRef(id),
            ..
        } = entry
        else {
            return Err(Error::IncompleteSchema);
        };
        let Some(end) = framing.data_span.checked_end() else {
            return Err(Error::IncompleteSchema);
        };
        let Some(limit) = v.payload_span.checked_end() else {
            return Err(Error::IncompleteSchema);
        };
        if framing.tag.0 != *b"LNAM"
            || framing.data_span.len != 4
            || id.raw.raw() != slot.raw
            || !matches!(framing.space, SpanSpace::SourceFile { .. })
            || framing.data_span.offset < v.payload_span.offset
            || end > limit
            || prev_end.is_some_and(|p| framing.data_span.offset < p)
        {
            return Err(Error::IncompleteSchema);
        }
        prev_end = Some(end);
    }
    Ok(entries.as_slice())
}

fn entry_data_offset(entry: &FieldEntryOwned) -> u64 {
    let FieldEntryOwned::Known { framing, .. } = entry else {
        unreachable!()
    };
    framing.data_span.offset
}

fn validate_flst_lnam_framing(
    v: &VersionRecord,
    slots: &[Slot],
    targets: [Option<usize>; 2],
) -> Result<[Option<u64>; 2], Error> {
    let entries = validate_flst_lnam_entries(v, slots)?;
    let mut offsets = [None, None];
    if let Some(i) = targets[0] {
        if let Some(entry) = entries.get(i) {
            offsets[0] = Some(entry_data_offset(entry));
        }
    }
    if let Some(i) = targets[1] {
        if let Some(entry) = entries.get(i) {
            offsets[1] = Some(entry_data_offset(entry));
        }
    }
    Ok(offsets)
}

fn projected_value(changes: &BTreeMap<Key, Change>, key: Key, original: Slot) -> Slot {
    changes.get(&key).map_or(original, |c| c.after)
}

#[allow(clippy::too_many_arguments)]
fn set_slot_change(
    changes: &mut BTreeMap<Key, Change>,
    row: usize,
    form: FormHandle,
    version: VersionHandle,
    index: usize,
    file_offset: u64,
    original: Slot,
    value: Slot,
) {
    let key = (row, index);
    if original == value {
        changes.remove(&key);
    } else {
        changes.insert(
            key,
            Change {
                form,
                version,
                index,
                file_offset,
                before: original,
                after: value,
            },
        );
    }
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
            group_history_bytes: 0,
            group_history_budget_bytes: DEFAULT_GROUP_HISTORY_BUDGET_BYTES,
        })
    }
    pub fn with_group_history_budget(mut self, budget_bytes: usize) -> Self {
        self.group_history_budget_bytes = budget_bytes;
        self
    }
    pub fn group_history_bytes(&self) -> usize {
        self.group_history_bytes
    }
    pub fn group_history_budget(&self) -> usize {
        self.group_history_budget_bytes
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
        match op {
            Operation::ReplaceListSlot {
                form,
                index,
                original_value_from,
            } => self.apply_replace_list_slot(form, index, original_value_from),
            Operation::SwapListSlots {
                form,
                index_a,
                index_b,
            } => self.apply_swap_list_slots(form, index_a, index_b),
            Operation::MoveListSlot {
                form,
                from_index,
                to_index,
            } => self.apply_move_list_slot(form, from_index, to_index),
            Operation::RevertFormChanges(form) => self.apply_revert_form_changes(form),
            Operation::CreateForm => Err(Error::UnsupportedRemap),
            Operation::DuplicateForm(f) => {
                self.row(f)?;
                Err(Error::UnsupportedRemap)
            }
            Operation::DeleteForm(f) | Operation::RemoveOverride(f) => {
                self.row(f)?;
                Err(Error::IncompleteDependencies)
            }
        }
    }
    fn apply_replace_list_slot(
        &mut self,
        form: FormHandle,
        index: usize,
        from: usize,
    ) -> Result<Revision, Error> {
        let row = self.row(form)?;
        let (winner, v) = validate_flst_header(&self.base, self.active, row, form, self.has_usage)?;
        let slots = self.base.slots_at(row).unwrap();
        let original = *slots.get(index).ok_or(Error::NoSlot)?;
        let replacement = *slots.get(from).ok_or(Error::NoSlot)?;
        let [offset, _] = validate_flst_lnam_framing(v, slots, [Some(index), None])?;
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
        self.undo.push(UndoEntry::Single {
            key,
            prior: self.changes.get(&key).copied(),
        });
        if original == replacement {
            self.changes.remove(&key);
        } else {
            self.changes.insert(key, new);
        }
        self.revision.sequence = next;
        Ok(self.revision())
    }
    fn apply_swap_list_slots(
        &mut self,
        form: FormHandle,
        index_a: usize,
        index_b: usize,
    ) -> Result<Revision, Error> {
        let row = self.row(form)?;
        let (winner, v) = validate_flst_header(&self.base, self.active, row, form, self.has_usage)?;
        let slots = self.base.slots_at(row).ok_or(Error::UnknownForm)?;
        let [offset_a, offset_b] =
            validate_flst_lnam_framing(v, slots, [Some(index_a), Some(index_b)])?;
        let original_a = *slots.get(index_a).ok_or(Error::NoSlot)?;
        let original_b = *slots.get(index_b).ok_or(Error::NoSlot)?;
        let offset_a = offset_a.ok_or(Error::NoSlot)?;
        let offset_b = offset_b.ok_or(Error::NoSlot)?;
        if index_a != index_b && offset_a == offset_b {
            return Err(Error::IncompleteSchema);
        }
        let key_a = (row, index_a);
        let key_b = (row, index_b);
        let current_a = self.value(key_a, original_a);
        let current_b = self.value(key_b, original_b);
        if index_a == index_b || current_a == current_b {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        let needed_bytes = SWAP_GROUP_HISTORY_ENTRY_BYTES;
        let next_bytes = self.group_history_bytes.checked_add(needed_bytes).ok_or(
            Error::HistoryBudgetExceeded {
                requested_bytes: usize::MAX,
                budget_bytes: self.group_history_budget_bytes,
            },
        )?;
        if next_bytes > self.group_history_budget_bytes {
            return Err(Error::HistoryBudgetExceeded {
                requested_bytes: next_bytes,
                budget_bytes: self.group_history_budget_bytes,
            });
        }
        let prior = Box::new([
            SwapSlotPrior {
                index: index_a,
                prior: self.changes.get(&key_a).copied(),
            },
            SwapSlotPrior {
                index: index_b,
                prior: self.changes.get(&key_b).copied(),
            },
        ]);
        if original_a == current_b {
            self.changes.remove(&key_a);
        } else {
            self.changes.insert(
                key_a,
                Change {
                    form,
                    version: winner,
                    index: index_a,
                    file_offset: offset_a,
                    before: original_a,
                    after: current_b,
                },
            );
        }
        if original_b == current_a {
            self.changes.remove(&key_b);
        } else {
            self.changes.insert(
                key_b,
                Change {
                    form,
                    version: winner,
                    index: index_b,
                    file_offset: offset_b,
                    before: original_b,
                    after: current_a,
                },
            );
        }
        self.undo.push(UndoEntry::Swap { row, prior });
        self.group_history_bytes = next_bytes;
        self.revision.sequence = next;
        Ok(self.revision())
    }
    fn apply_move_list_slot(
        &mut self,
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    ) -> Result<Revision, Error> {
        let row = self.row(form)?;
        let (winner, v) = validate_flst_header(&self.base, self.active, row, form, self.has_usage)?;
        let slots = self.base.slots_at(row).ok_or(Error::UnknownForm)?;
        let entries = validate_flst_lnam_entries(v, slots)?;
        if from_index >= slots.len() || to_index >= slots.len() {
            return Err(Error::NoSlot);
        }
        if from_index == to_index {
            return Ok(self.revision());
        }
        let (lo, hi) = if from_index < to_index {
            (from_index, to_index)
        } else {
            (to_index, from_index)
        };
        let first = projected_value(&self.changes, (row, lo), slots[lo]);
        if (lo + 1..=hi).all(|i| projected_value(&self.changes, (row, i), slots[i]) == first) {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        let affected_slots = (hi - lo)
            .checked_add(1)
            .ok_or(Error::HistoryBudgetExceeded {
                requested_bytes: usize::MAX,
                budget_bytes: self.group_history_budget_bytes,
            })?;
        let needed_bytes =
            move_group_history_entry_bytes(affected_slots).ok_or(Error::HistoryBudgetExceeded {
                requested_bytes: usize::MAX,
                budget_bytes: self.group_history_budget_bytes,
            })?;
        let next_bytes = self.group_history_bytes.checked_add(needed_bytes).ok_or(
            Error::HistoryBudgetExceeded {
                requested_bytes: usize::MAX,
                budget_bytes: self.group_history_budget_bytes,
            },
        )?;
        if next_bytes > self.group_history_budget_bytes {
            return Err(Error::HistoryBudgetExceeded {
                requested_bytes: next_bytes,
                budget_bytes: self.group_history_budget_bytes,
            });
        }
        let mut prior = Vec::with_capacity(affected_slots);
        for i in lo..=hi {
            prior.push(self.changes.get(&(row, i)).copied());
        }
        let prior = prior.into_boxed_slice();
        let moved = projected_value(&self.changes, (row, from_index), slots[from_index]);
        if from_index < to_index {
            for i in from_index..to_index {
                let shifted = projected_value(&self.changes, (row, i + 1), slots[i + 1]);
                set_slot_change(
                    &mut self.changes,
                    row,
                    form,
                    winner,
                    i,
                    entry_data_offset(&entries[i]),
                    slots[i],
                    shifted,
                );
            }
        } else {
            for i in (to_index + 1..=from_index).rev() {
                let shifted = projected_value(&self.changes, (row, i - 1), slots[i - 1]);
                set_slot_change(
                    &mut self.changes,
                    row,
                    form,
                    winner,
                    i,
                    entry_data_offset(&entries[i]),
                    slots[i],
                    shifted,
                );
            }
        }
        set_slot_change(
            &mut self.changes,
            row,
            form,
            winner,
            to_index,
            entry_data_offset(&entries[to_index]),
            slots[to_index],
            moved,
        );
        self.undo.push(UndoEntry::Move {
            row,
            start_index: lo,
            prior,
        });
        self.group_history_bytes = next_bytes;
        self.revision.sequence = next;
        Ok(self.revision())
    }
    fn apply_revert_form_changes(&mut self, form: FormHandle) -> Result<Revision, Error> {
        let row = self.row(form)?;
        validate_writable_flst_row(&self.base, self.active, row, form, self.has_usage)?;
        let count = self.changes.range((row, 0)..=(row, usize::MAX)).count();
        if count == 0 {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        let needed_bytes =
            count
                .checked_mul(size_of::<Change>())
                .ok_or(Error::HistoryBudgetExceeded {
                    requested_bytes: usize::MAX,
                    budget_bytes: self.group_history_budget_bytes,
                })?;
        let next_bytes = self.group_history_bytes.checked_add(needed_bytes).ok_or(
            Error::HistoryBudgetExceeded {
                requested_bytes: usize::MAX,
                budget_bytes: self.group_history_budget_bytes,
            },
        )?;
        if next_bytes > self.group_history_budget_bytes {
            return Err(Error::HistoryBudgetExceeded {
                requested_bytes: next_bytes,
                budget_bytes: self.group_history_budget_bytes,
            });
        }
        let mut prior = Vec::with_capacity(count);
        for (_, &change) in self.changes.range((row, 0)..=(row, usize::MAX)) {
            prior.push(change);
        }
        let prior = prior.into_boxed_slice();
        for change in &prior {
            self.changes.remove(&(row, change.index));
        }
        self.undo.push(UndoEntry::Group { row, prior });
        self.group_history_bytes = next_bytes;
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub fn undo(&mut self, revision: &Revision) -> Result<Revision, Error> {
        self.check(revision)?;
        if self.undo.is_empty() {
            return Err(Error::NoHistory);
        }
        let next = self.next()?;
        match self.undo.pop().unwrap() {
            UndoEntry::Single { key, prior } => {
                if let Some(c) = prior {
                    self.changes.insert(key, c);
                } else {
                    self.changes.remove(&key);
                }
            }
            UndoEntry::Group { row, prior } => {
                let freed = prior.len().saturating_mul(size_of::<Change>());
                for c in prior.iter().copied() {
                    self.changes.insert((row, c.index), c);
                }
                self.group_history_bytes = self.group_history_bytes.saturating_sub(freed);
            }
            UndoEntry::Swap { row, prior } => {
                for entry in *prior {
                    let key = (row, entry.index);
                    if let Some(c) = entry.prior {
                        self.changes.insert(key, c);
                    } else {
                        self.changes.remove(&key);
                    }
                }
                self.group_history_bytes = self
                    .group_history_bytes
                    .saturating_sub(SWAP_GROUP_HISTORY_ENTRY_BYTES);
            }
            UndoEntry::Move {
                row,
                start_index,
                prior,
            } => {
                let freed = prior.len().saturating_mul(MOVE_GROUP_HISTORY_SLOT_BYTES);
                for (offset, entry) in prior.iter().copied().enumerate() {
                    let key = (row, start_index + offset);
                    if let Some(c) = entry {
                        self.changes.insert(key, c);
                    } else {
                        self.changes.remove(&key);
                    }
                }
                self.group_history_bytes = self.group_history_bytes.saturating_sub(freed);
            }
        }
        self.revision.sequence = next;
        Ok(self.revision())
    }
}

#[cfg(test)]
mod group_budget_tests;
