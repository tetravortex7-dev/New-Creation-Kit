use crate::{
    move_group_history_entry_bytes, projected_value, set_slot_change, Editor, Error, Revision,
    UndoEntry,
};
use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned, SpanSpace};
use ck_session::{Slot, View};
use ck_store::{ContributionKind, FormHandle, PluginIdx, VersionHandle, VersionRecord};
use ck_validate::Scope;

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

pub(crate) fn validate_flst_header<'v>(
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

pub(crate) fn validate_flst_lnam_entries<'v>(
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

pub(crate) fn entry_data_offset(entry: &FieldEntryOwned) -> u64 {
    let FieldEntryOwned::Known { framing, .. } = entry else {
        unreachable!()
    };
    framing.data_span.offset
}

pub(crate) fn validate_flst_lnam_framing(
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

impl Editor<'_> {
    pub(super) fn apply_move_list_slot(
        &mut self,
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    ) -> Result<Revision, Error> {
        let row = self.form_row(form)?;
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
        let next_bytes = self.checked_group_budget(needed_bytes)?;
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
}
