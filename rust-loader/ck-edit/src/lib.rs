#![forbid(unsafe_code)]

mod scalar;
mod scalar_record;
pub use scalar::{ScalarWrite, MAX_SCALAR_EDITS, SCALAR_HISTORY_BYTES, SCALAR_REPLAY_BYTES};
mod avif;
mod fact;
pub use fact::{prove_fact, FactChange, FactProof};
mod batch;
mod create_glob;
mod glob_envelope;
pub use glob_envelope::{
    build_declared_glob_copy, build_glob_edid_edit, build_glob_edid_pair, build_kywd_edid_edit,
    DeclaredGlobCopy, GlobEdidEdit, GlobEdidPair, GlobEdidRow, KywdEdidEdit,
};
mod own_form;
pub use own_form::{plan_own_form, EditorOwnReservation, LeaseSlot, OwnFormError, OwnFormPlan};
mod flst;
mod flst_edit;
pub use flst_edit::{
    build_flst_create, build_flst_insert, build_flst_remove, build_flst_set, FlstBuild,
    FlstEditError, MAX_FLST_IMAGE_BYTES, MAX_FLST_SLOTS,
};
mod glob;
pub use avif::{prove_avif, AvifChange, AvifField, AvifProof};
pub use create_glob::{CreateGlobError, CreatedGlob, GlobReservation};
mod gmst;
mod kywd;
pub use glob::{prove_glob, GlobChange, GlobProof};
pub use gmst::{prove_gmst, GmstChange, GmstNumericKind, GmstProof};
pub use kywd::{prove_kywd, prove_kywd_form, KywdChange, KywdField, KywdFormProof, KywdProof};

pub use batch::{SlotCopies, BATCH_HISTORY_SLOT_BYTES, MAX_BATCH_SLOT_COPIES};

pub use flst::validate_writable_flst_row;

use ck_session::{Session, Slot, View};
use ck_store::{FormHandle, PluginIdx, VersionHandle};
use ck_validate::UsageEvidence;
use flst::{validate_flst_header, validate_flst_lnam_framing};
use std::collections::{BTreeMap, HashMap};
use std::mem::{size_of, size_of_val};
use std::sync::Arc;

pub const DEFAULT_GROUP_HISTORY_BUDGET_BYTES: usize = 1 << 20;
pub const SWAP_GROUP_HISTORY_ENTRY_BYTES: usize = size_of::<[SwapSlotPrior; 2]>();
pub const MOVE_GROUP_HISTORY_SLOT_BYTES: usize = size_of::<Option<Change>>();
pub const REVERT_ALL_GROUP_HISTORY_SLOT_BYTES: usize = size_of::<(Key, Change)>();

pub const fn move_group_history_entry_bytes(affected_slots: usize) -> Option<usize> {
    affected_slots.checked_mul(MOVE_GROUP_HISTORY_SLOT_BYTES)
}

pub const fn revert_all_group_history_entry_bytes(affected_slots: usize) -> Option<usize> {
    affected_slots.checked_mul(REVERT_ALL_GROUP_HISTORY_SLOT_BYTES)
}

pub fn mixed_revert_bytes(slots: usize, globs: usize, kywds: usize) -> Option<usize> {
    mixed_revert_bytes_all(slots, globs, kywds, 0)
}

pub fn mixed_revert_bytes_all(
    slots: usize,
    globs: usize,
    kywds: usize,
    gmsts: usize,
) -> Option<usize> {
    mixed_revert_bytes_with_avif(slots, globs, kywds, gmsts, 0)
}
pub fn mixed_revert_bytes_with_avif(
    slots: usize,
    globs: usize,
    kywds: usize,
    gmsts: usize,
    avifs: usize,
) -> Option<usize> {
    mixed_revert_bytes_with_fact(slots, globs, kywds, gmsts, avifs, 0)
}
pub fn mixed_revert_bytes_with_fact(
    slots: usize,
    globs: usize,
    kywds: usize,
    gmsts: usize,
    avifs: usize,
    facts: usize,
) -> Option<usize> {
    revert_all_group_history_entry_bytes(slots)?
        .checked_add(facts.checked_mul(size_of::<(usize, FactChange)>())?)?
        .checked_add(globs.checked_mul(size_of::<(usize, GlobChange)>())?)?
        .checked_add(kywds.checked_mul(size_of::<(KywdKey, KywdChange)>())?)?
        .checked_add(gmsts.checked_mul(size_of::<(usize, GmstChange)>())?)?
        .checked_add(avifs.checked_mul(size_of::<(AvifKey, AvifChange)>())?)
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
    InvalidBatchCount {
        requested: usize,
        maximum: usize,
    },
    DuplicateScalar {
        index: usize,
    },
    DuplicateDestination {
        index: usize,
    },
    UnsupportedRemap,
    IncompleteDependencies,
    NoHistory,
    InvalidStepCount {
        requested: usize,
    },
    InsufficientHistory {
        requested: usize,
        available: usize,
    },
    HistoryLimit,
    HistoryBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    RevisionExhausted,
}

#[derive(Debug, Copy, Clone)]
pub enum Operation {
    SetGlobFltv(GlobProof, u32),
    SetGmstData(GmstProof, u32),
    SetKywdScalar(KywdProof, u32),
    RevertKywdForm(KywdFormProof),
    RemapListSlot {
        form: FormHandle,
        index: usize,
        target: FormHandle,
    },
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
    CopyCurrentListSlot {
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    },
    MoveListSlot {
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    },
    RevertFormChanges(FormHandle),
    RevertAllChanges,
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
type AvifKey = (usize, AvifField);
type KywdKey = (usize, KywdField);

#[derive(Copy, Clone)]
struct SwapSlotPrior {
    index: usize,
    prior: Option<Change>,
}

enum SlotSource {
    Target(FormHandle),
    Original(usize),
    Current(usize),
}

enum UndoEntry {
    Scalars(Box<[scalar::Prior]>),
    Glob {
        row: usize,
        prior: Option<GlobChange>,
    },
    Gmst {
        row: usize,
        prior: Option<GmstChange>,
    },
    Kywd {
        row: usize,
        field: KywdField,
        prior: Option<KywdChange>,
    },
    KywdForm {
        row: usize,
        prior: [Option<KywdChange>; 2],
    },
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
    Batch {
        row: usize,
        prior: Box<[SwapSlotPrior]>,
    },
    Move {
        row: usize,
        start_index: usize,
        prior: Box<[Option<Change>]>,
    },
    RevertAll {
        prior: Box<[(Key, Change)]>,
        globs: Box<[(usize, GlobChange)]>,
        avifs: Box<[(AvifKey, AvifChange)]>,
        facts: Box<[(usize, FactChange)]>,
        kywds: Box<[(KywdKey, KywdChange)]>,
        gmsts: Box<[(usize, GmstChange)]>,
    },
}

pub struct Editor<'s> {
    _writer: &'s mut Session,
    reservation: LeaseSlot<u64>,
    base: View,
    active: PluginIdx,
    rows: HashMap<FormHandle, usize>,
    has_usage: bool,
    revision: Revision,
    changes: BTreeMap<Key, Change>,
    globs: BTreeMap<usize, GlobChange>,
    avifs: BTreeMap<AvifKey, AvifChange>,
    facts: BTreeMap<usize, FactChange>,
    kywds: BTreeMap<KywdKey, KywdChange>,
    gmsts: BTreeMap<usize, GmstChange>,
    undo: Vec<UndoEntry>,
    history_limit: usize,
    group_history_bytes: usize,
    group_history_budget_bytes: usize,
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
            reservation: LeaseSlot::default(),
            base,
            active,
            rows,
            has_usage,
            revision: Revision {
                owner: Arc::new(()),
                sequence: 0,
            },
            changes: BTreeMap::new(),
            globs: BTreeMap::new(),
            avifs: BTreeMap::new(),
            facts: BTreeMap::new(),
            kywds: BTreeMap::new(),
            gmsts: BTreeMap::new(),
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
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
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
    fn checked_group_budget(&self, needed_bytes: usize) -> Result<usize, Error> {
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
        Ok(next_bytes)
    }
    fn next(&self) -> Result<u64, Error> {
        self.revision
            .sequence
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)
    }
    pub fn form_row(&self, form: FormHandle) -> Result<usize, Error> {
        self.rows.get(&form).copied().ok_or(Error::UnknownForm)
    }
    fn value(&self, key: Key, original: Slot) -> Slot {
        self.changes.get(&key).map_or(original, |c| c.after)
    }
    pub fn projected_slot(&self, form: FormHandle, index: usize) -> Result<Slot, Error> {
        let row = self.form_row(form)?;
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
        self.form_row(target)?;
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
            Operation::SetGlobFltv(proof, bits) => self.set_glob(proof, bits),
            Operation::SetGmstData(proof, bits) => self.set_gmst(proof, bits),
            Operation::SetKywdScalar(proof, value) => self.set_kywd(proof, value),
            Operation::RevertKywdForm(proof) => self.revert_kywd_form(proof),
            Operation::RemapListSlot {
                form,
                index,
                target,
            } => self.apply_slot_write(form, index, SlotSource::Target(target)),
            Operation::ReplaceListSlot {
                form,
                index,
                original_value_from,
            } => self.apply_slot_write(form, index, SlotSource::Original(original_value_from)),
            Operation::CopyCurrentListSlot {
                form,
                from_index,
                to_index,
            } => self.apply_slot_write(form, to_index, SlotSource::Current(from_index)),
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
            Operation::RevertAllChanges => self.apply_revert_all_changes(),
            Operation::CreateForm => Err(Error::UnsupportedRemap),
            Operation::DuplicateForm(f) => {
                self.form_row(f)?;
                Err(Error::UnsupportedRemap)
            }
            Operation::DeleteForm(f) | Operation::RemoveOverride(f) => {
                self.form_row(f)?;
                Err(Error::IncompleteDependencies)
            }
        }
    }
    fn apply_slot_write(
        &mut self,
        form: FormHandle,
        index: usize,
        source: SlotSource,
    ) -> Result<Revision, Error> {
        let row = self.form_row(form)?;
        let (winner, v) = validate_flst_header(&self.base, self.active, row, form, self.has_usage)?;
        let slots = self.base.slots_at(row).unwrap();
        let original = *slots.get(index).ok_or(Error::NoSlot)?;
        let replacement = match source {
            SlotSource::Target(target) => self.remapped_slot(form, target)?,
            SlotSource::Original(i) => *slots.get(i).ok_or(Error::NoSlot)?,
            SlotSource::Current(i) => self.value((row, i), *slots.get(i).ok_or(Error::NoSlot)?),
        };
        let [offset, _] = validate_flst_lnam_framing(v, slots, [Some(index), None])?;
        let key = (row, index);
        let prior = self.changes.get(&key).copied();
        if prior.map_or(original, |change| change.after) == replacement {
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
        self.undo.push(UndoEntry::Single { key, prior });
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
        let row = self.form_row(form)?;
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
        let next_bytes = self.checked_group_budget(SWAP_GROUP_HISTORY_ENTRY_BYTES)?;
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
    fn apply_revert_form_changes(&mut self, form: FormHandle) -> Result<Revision, Error> {
        let row = self.form_row(form)?;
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
        let next_bytes = self.checked_group_budget(needed_bytes)?;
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
    fn apply_revert_all_changes(&mut self) -> Result<Revision, Error> {
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let count = self.changes.len();
        if self.change_count() == 0 {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        let needed_bytes = mixed_revert_bytes_with_fact(
            count,
            self.globs.len(),
            self.kywds.len(),
            self.gmsts.len(),
            self.avifs.len(),
            self.facts.len(),
        )
        .ok_or(Error::HistoryBudgetExceeded {
            requested_bytes: usize::MAX,
            budget_bytes: self.group_history_budget_bytes,
        })?;
        let next_bytes = self.checked_group_budget(needed_bytes)?;
        let mut prior = Vec::with_capacity(count);
        for (&key, &change) in &self.changes {
            prior.push((key, change));
        }
        let prior = prior.into_boxed_slice();
        self.changes.clear();
        let globs = std::mem::take(&mut self.globs).into_iter().collect();
        let avifs = std::mem::take(&mut self.avifs).into_iter().collect();
        let facts = std::mem::take(&mut self.facts).into_iter().collect();
        let kywds = std::mem::take(&mut self.kywds).into_iter().collect();
        let gmsts = std::mem::take(&mut self.gmsts).into_iter().collect();
        self.undo.push(UndoEntry::RevertAll {
            prior,
            globs,
            avifs,
            facts,
            kywds,
            gmsts,
        });
        self.group_history_bytes = next_bytes;
        self.revision.sequence = next;
        Ok(self.revision())
    }
    fn pop_one_undo(&mut self) {
        match self.undo.pop().unwrap() {
            UndoEntry::Scalars(prior) => self.restore_scalars(&prior),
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
            UndoEntry::Swap { row, prior } => self.restore_sparse(row, &*prior),
            UndoEntry::Batch { row, prior } => self.restore_sparse(row, &prior),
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
            UndoEntry::Glob { row, prior } => self.restore_glob(row, prior),
            UndoEntry::Gmst { row, prior } => self.restore_gmst(row, prior),
            UndoEntry::Kywd { row, field, prior } => self.restore_kywd(row, field, prior),
            UndoEntry::KywdForm { row, prior } => {
                self.restore_kywd(row, KywdField::Cnam, prior[0]);
                self.restore_kywd(row, KywdField::Tnam, prior[1]);
            }
            UndoEntry::RevertAll {
                prior,
                globs,
                avifs,
                facts,
                kywds,
                gmsts,
            } => {
                debug_assert!(self.changes.is_empty());
                debug_assert!(self.globs.is_empty());
                debug_assert!(self.avifs.is_empty());
                debug_assert!(self.facts.is_empty());
                debug_assert!(self.kywds.is_empty());
                debug_assert!(self.gmsts.is_empty());
                let freed = size_of_val(&*prior)
                    + size_of_val(&*globs)
                    + size_of_val(&*kywds)
                    + size_of_val(&*avifs)
                    + size_of_val(&*facts)
                    + size_of_val(&*gmsts);
                self.globs.extend(globs.iter().copied());
                self.avifs.extend(avifs.iter().copied());
                self.facts.extend(facts.iter().copied());
                self.kywds.extend(kywds.iter().copied());
                self.gmsts.extend(gmsts.iter().copied());
                for (key, c) in prior.iter().copied() {
                    self.changes.insert(key, c);
                }
                self.group_history_bytes = self.group_history_bytes.saturating_sub(freed);
            }
        }
    }
    pub fn undo(&mut self, revision: &Revision) -> Result<Revision, Error> {
        self.check(revision)?;
        if self.undo.is_empty() {
            return Err(Error::NoHistory);
        }
        let next = self.next()?;
        self.pop_one_undo();
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub fn undo_steps(&mut self, revision: &Revision, steps: usize) -> Result<Revision, Error> {
        self.check(revision)?;
        if steps == 0 {
            return Err(Error::InvalidStepCount { requested: 0 });
        }
        let available = self.undo.len();
        if steps > available {
            return Err(Error::InsufficientHistory {
                requested: steps,
                available,
            });
        }
        let next = self.next()?;
        for _ in 0..steps {
            self.pop_one_undo();
        }
        self.revision.sequence = next;
        Ok(self.revision())
    }
}

#[cfg(test)]
mod group_budget_tests;
#[cfg(test)]
mod multi_step_unit_tests;
#[cfg(test)]
mod revert_all_unit_tests;
