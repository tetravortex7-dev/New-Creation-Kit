use super::*;

pub const MAX_BATCH_SLOT_COPIES: usize = 256;
pub const BATCH_HISTORY_SLOT_BYTES: usize = size_of::<SwapSlotPrior>();

#[derive(Debug, Clone)]
pub struct SlotCopies(Box<[(usize, usize)]>);

impl SlotCopies {
    pub fn new(dest_source: &[(usize, usize)]) -> Result<Self, Error> {
        Self::check_count(dest_source.len())?;
        let mut pairs: Box<[_]> = dest_source.into();
        pairs.sort_unstable_by_key(|pair| pair.0);
        if let Some(dup) = pairs.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(Error::DuplicateDestination { index: dup[0].0 });
        }
        Ok(Self(pairs))
    }

    pub fn check_count(requested: usize) -> Result<(), Error> {
        if !(1..=MAX_BATCH_SLOT_COPIES).contains(&requested) {
            return Err(Error::InvalidBatchCount {
                requested,
                maximum: MAX_BATCH_SLOT_COPIES,
            });
        }
        Ok(())
    }

    pub fn replay_bytes(&self) -> usize {
        size_of_val(self.0.as_ref())
    }
}

impl Editor<'_> {
    pub fn batch_copy_list_slots(
        &mut self,
        revision: &Revision,
        form: FormHandle,
        copies: &SlotCopies,
    ) -> Result<(Revision, usize), Error> {
        self.check(revision)?;
        let row = self.form_row(form)?;
        let (winner, v) = validate_flst_header(&self.base, self.active, row, form, self.has_usage)?;
        let slots = self.base.slots_at(row).ok_or(Error::UnknownForm)?;
        let entries = validate_flst_lnam_entries(v, slots)?;
        let mut staged = Vec::with_capacity(copies.0.len());
        for &(dest, source) in copies.0.iter() {
            let original = *slots.get(dest).ok_or(Error::NoSlot)?;
            let replacement = self.value((row, source), *slots.get(source).ok_or(Error::NoSlot)?);
            if self.value((row, dest), original) != replacement {
                staged.push((dest, replacement));
            }
        }
        let changed = staged.len();
        if changed == 0 {
            return Ok((self.revision(), 0));
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        let next_bytes = self.checked_group_budget(changed * BATCH_HISTORY_SLOT_BYTES)?;
        let prior = staged
            .iter()
            .map(|&(index, _)| SwapSlotPrior {
                index,
                prior: self.changes.get(&(row, index)).copied(),
            })
            .collect::<Box<[_]>>();
        for (i, value) in staged {
            set_slot_change(
                &mut self.changes,
                row,
                form,
                winner,
                i,
                entry_data_offset(&entries[i]),
                slots[i],
                value,
            );
        }
        self.undo.push(UndoEntry::Batch { row, prior });
        self.group_history_bytes = next_bytes;
        self.revision.sequence = next;
        Ok((self.revision(), changed))
    }

    pub(super) fn restore_sparse(&mut self, row: usize, prior: &[SwapSlotPrior]) {
        for entry in prior {
            let key = (row, entry.index);
            if let Some(c) = entry.prior {
                self.changes.insert(key, c);
            } else {
                self.changes.remove(&key);
            }
        }
        self.group_history_bytes -= size_of_val(prior);
    }
}
