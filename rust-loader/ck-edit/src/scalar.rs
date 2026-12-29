use super::*;
use std::collections::HashSet;

pub const MAX_SCALAR_EDITS: usize = 256;
pub const SCALAR_HISTORY_BYTES: usize = size_of::<Prior>();
pub const SCALAR_REPLAY_BYTES: usize = size_of::<ScalarWrite>();

#[derive(Clone, Copy)]
pub enum ScalarWrite {
    Glob(GlobProof, u32),
    Avif(AvifProof, u32),
    Kywd(KywdProof, u32),
    Gmst(GmstProof, u32),
    Fact(FactProof, u32),
}

impl ScalarWrite {
    pub fn check_count(requested: usize) -> Result<(), Error> {
        if !(1..=MAX_SCALAR_EDITS).contains(&requested) {
            return Err(Error::InvalidBatchCount {
                requested,
                maximum: MAX_SCALAR_EDITS,
            });
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq, Hash)]
enum ScalarSlot {
    Glob,
    Avif(AvifField),
    Kywd(KywdField),
    Gmst,
    Fact,
}

pub(super) enum Prior {
    Glob(usize, Option<GlobChange>),
    Avif(AvifKey, Option<AvifChange>),
    Kywd(KywdKey, Option<KywdChange>),
    Gmst(usize, Option<GmstChange>),
    Fact(usize, Option<FactChange>),
}

pub struct ScalarPlan<'a, 's> {
    editor: &'a mut Editor<'s>,
    writes: Vec<(usize, ScalarWrite)>,
    sequence: u64,
    group_bytes: usize,
}

impl<'s> Editor<'s> {
    pub fn prepare_scalars(
        &mut self,
        rev: &Revision,
        entries: &[ScalarWrite],
    ) -> Result<ScalarPlan<'_, 's>, Error> {
        self.check(rev)?;
        ScalarWrite::check_count(entries.len())?;
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let mut seen = HashSet::with_capacity(entries.len());
        let mut writes = Vec::with_capacity(entries.len());
        for (index, &entry) in entries.iter().enumerate() {
            let (form, version, slot) = match entry {
                ScalarWrite::Glob(p, _) => (p.0.form, p.0.version, ScalarSlot::Glob),
                ScalarWrite::Avif(p, _) => (p.0.form, p.0.version, ScalarSlot::Avif(p.0.field)),
                ScalarWrite::Kywd(p, _) => (p.0.form, p.0.version, ScalarSlot::Kywd(p.0.field)),
                ScalarWrite::Gmst(p, _) => (p.0.form, p.0.version, ScalarSlot::Gmst),
                ScalarWrite::Fact(p, _) => (p.0.form, p.0.version, ScalarSlot::Fact),
            };
            let row = self.form_row(form)?;
            if self.base.forms()[row].winner.active_version() != Some(version) {
                return Err(Error::UnknownForm);
            }
            if !seen.insert((row, slot)) {
                return Err(Error::DuplicateScalar { index });
            }
            let changed = match entry {
                ScalarWrite::Glob(p, bits) => {
                    self.globs.get(&row).map_or(p.original(), |c| c.after) != bits
                }
                ScalarWrite::Avif(p, bits) => {
                    self.avifs
                        .get(&(row, p.field()))
                        .map_or(p.original(), |c| c.after)
                        != bits
                }
                ScalarWrite::Kywd(p, bits) => {
                    self.kywds
                        .get(&(row, p.field()))
                        .map_or(p.original(), |c| c.after)
                        != bits
                }
                ScalarWrite::Fact(p, bits) => {
                    self.facts.get(&row).map_or(p.original(), |c| c.after) != bits
                }
                ScalarWrite::Gmst(p, bits) => {
                    self.gmsts.get(&row).map_or(p.original(), |c| c.after) != bits
                }
            };
            if changed {
                writes.push((row, entry));
            }
        }
        let mut sequence = self.revision.sequence;
        let mut group_bytes = self.group_history_bytes;
        if !writes.is_empty() {
            sequence = self.next()?;
            if self.undo.len() >= self.history_limit {
                return Err(Error::HistoryLimit);
            }
            group_bytes = self.checked_group_budget(writes.len() * SCALAR_HISTORY_BYTES)?;
        }
        Ok(ScalarPlan {
            editor: self,
            writes,
            sequence,
            group_bytes,
        })
    }

    pub(super) fn restore_scalars(&mut self, prior: &[Prior]) {
        for item in prior {
            match *item {
                Prior::Glob(row, old) => self.restore_glob(row, old),
                Prior::Avif((row, field), old) => self.restore_avif(row, field, old),
                Prior::Kywd((row, field), old) => self.restore_kywd(row, field, old),
                Prior::Gmst(row, old) => self.restore_gmst(row, old),
                Prior::Fact(row, old) => self.restore_fact(row, old),
            }
        }
        self.group_history_bytes -= size_of_val(prior);
    }
}

impl ScalarPlan<'_, '_> {
    pub fn changed(&self) -> usize {
        self.writes.len()
    }

    pub fn replay(&self) -> Box<[ScalarWrite]> {
        self.writes.iter().map(|&(_, w)| w).collect()
    }

    pub fn commit(self) -> Revision {
        let e = self.editor;
        if self.writes.is_empty() {
            return e.revision();
        }
        let mut prior = Vec::with_capacity(self.writes.len());
        for (row, write) in self.writes {
            match write {
                ScalarWrite::Glob(p, bits) => {
                    prior.push(Prior::Glob(row, e.globs.get(&row).copied()));
                    let change = GlobChange { after: bits, ..p.0 };
                    e.restore_glob(row, (bits != change.before).then_some(change));
                }
                ScalarWrite::Avif(p, bits) => {
                    let key = (row, p.field());
                    prior.push(Prior::Avif(key, e.avifs.get(&key).copied()));
                    let change = AvifChange { after: bits, ..p.0 };
                    e.restore_avif(row, p.field(), (bits != change.before).then_some(change));
                }
                ScalarWrite::Kywd(p, bits) => {
                    let key = (row, p.field());
                    prior.push(Prior::Kywd(key, e.kywds.get(&key).copied()));
                    let change = KywdChange { after: bits, ..p.0 };
                    e.restore_kywd(row, p.field(), (bits != change.before).then_some(change));
                }
                ScalarWrite::Fact(p, bits) => {
                    prior.push(Prior::Fact(row, e.facts.get(&row).copied()));
                    let change = FactChange { after: bits, ..p.0 };
                    e.restore_fact(row, (bits != change.before).then_some(change));
                }
                ScalarWrite::Gmst(p, bits) => {
                    prior.push(Prior::Gmst(row, e.gmsts.get(&row).copied()));
                    let change = GmstChange { after: bits, ..p.0 };
                    e.restore_gmst(row, (bits != change.before).then_some(change));
                }
            }
        }
        e.undo.push(UndoEntry::Scalars(prior.into_boxed_slice()));
        e.group_history_bytes = self.group_bytes;
        e.revision.sequence = self.sequence;
        e.revision()
    }
}
