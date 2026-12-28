use crate::command::{CommandOutput, Error};
use crate::document::Document;
use crate::selection::{
    canonical_row_for_handle, resolve_selection_by_key, validate_selection_in_view, FormSelection,
};
use crate::types::{DocumentRevision, HistoryStepReport};
use ck_edit::{
    revert_all_group_history_entry_bytes, validate_writable_flst_row, Change, Editor, Operation,
};
use ck_session::{Session, View};
use ck_store::FormHandle;
use std::mem::size_of;

pub(crate) struct EditHistory {
    applied_ops: Vec<Operation>,
    undone_ops: Vec<Operation>,
    changes: Vec<Change>,
}

impl EditHistory {
    pub(crate) fn new() -> Self {
        Self {
            applied_ops: Vec::new(),
            undone_ops: Vec::new(),
            changes: Vec::new(),
        }
    }

    pub(crate) fn is_dirty(&self) -> bool {
        !self.changes.is_empty()
    }

    pub(crate) fn changes(&self) -> &[Change] {
        self.changes.as_slice()
    }

    pub(crate) fn applied_ops(&self) -> &[Operation] {
        self.applied_ops.as_slice()
    }

    pub(crate) fn undo_depth(&self) -> usize {
        self.applied_ops.len()
    }

    pub(crate) fn redo_depth(&self) -> usize {
        self.undone_ops.len()
    }

    pub(crate) fn peek_redo(&self) -> Option<Operation> {
        self.undone_ops.last().copied()
    }

    pub(crate) fn peek_redo_steps(&self, steps: usize) -> Option<Vec<Operation>> {
        if steps == 0 || steps > self.undone_ops.len() {
            return None;
        }
        Some(self.undone_ops.iter().rev().take(steps).copied().collect())
    }

    pub(crate) fn check_total_within_limit(&self, history_limit: usize) -> Result<(), Error> {
        let total = self
            .applied_ops
            .len()
            .checked_add(self.undone_ops.len())
            .ok_or(Error::Edit(ck_edit::Error::HistoryLimit))?;
        if total > history_limit {
            return Err(Error::Edit(ck_edit::Error::HistoryLimit));
        }
        Ok(())
    }

    pub(crate) fn commit_edit(&mut self, op: Operation, next_changes: Vec<Change>) {
        self.applied_ops.push(op);
        self.undone_ops.clear();
        self.changes = next_changes;
    }

    pub(crate) fn commit_undo(&mut self, next_changes: Vec<Change>) -> Result<(), Error> {
        let undone_op = self
            .applied_ops
            .pop()
            .ok_or(Error::Edit(ck_edit::Error::NoHistory))?;
        self.undone_ops.push(undone_op);
        self.changes = next_changes;
        Ok(())
    }

    pub(crate) fn commit_redo(&mut self, next_changes: Vec<Change>) -> Result<(), Error> {
        let replayed_op = self
            .undone_ops
            .pop()
            .ok_or(Error::Edit(ck_edit::Error::NoHistory))?;
        self.applied_ops.push(replayed_op);
        self.changes = next_changes;
        Ok(())
    }

    pub(crate) fn commit_undo_steps(
        &mut self,
        steps: usize,
        next_changes: Vec<Change>,
    ) -> Result<(), Error> {
        if steps == 0 {
            return Err(Error::Edit(ck_edit::Error::InvalidStepCount {
                requested: 0,
            }));
        }
        let available = self.applied_ops.len();
        if steps > available {
            return Err(Error::Edit(ck_edit::Error::InsufficientHistory {
                requested: steps,
                available,
            }));
        }
        self.undone_ops.reserve(steps);
        for _ in 0..steps {
            let op = self.applied_ops.pop().unwrap();
            self.undone_ops.push(op);
        }
        self.changes = next_changes;
        Ok(())
    }

    pub(crate) fn commit_redo_steps(
        &mut self,
        steps: usize,
        next_changes: Vec<Change>,
    ) -> Result<(), Error> {
        if steps == 0 {
            return Err(Error::Edit(ck_edit::Error::InvalidStepCount {
                requested: 0,
            }));
        }
        let available = self.undone_ops.len();
        if steps > available {
            return Err(Error::Edit(ck_edit::Error::InsufficientHistory {
                requested: steps,
                available,
            }));
        }
        self.applied_ops.reserve(steps);
        for _ in 0..steps {
            let op = self.undone_ops.pop().unwrap();
            self.applied_ops.push(op);
        }
        self.changes = next_changes;
        Ok(())
    }
}

impl Document {
    pub(crate) fn apply_edit(
        &mut self,
        revision: &DocumentRevision,
        op: Operation,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let ops = self.state.as_ref().unwrap().history.applied_ops().to_vec();
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            &ops,
        )?;
        let before_rev = editor.revision();
        let after_rev = editor.apply(&before_rev, op)?;
        let changed = after_rev.sequence() != before_rev.sequence();
        let next_changes: Vec<Change> = editor.changes().copied().collect();
        drop(editor);
        let state = self.state.as_mut().unwrap();
        if changed {
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            state.history.commit_edit(op, next_changes);
            state.edit_sequence = next_seq;
            state.selected = None;
        }
        let change_count = state.history.changes().len();
        let is_dirty = state.history.is_dirty();
        Ok(CommandOutput::Edited {
            revision: self.revision(),
            is_dirty,
            change_count,
        })
    }

    pub fn swap_list_slots(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        index_a: usize,
        index_b: usize,
    ) -> Result<CommandOutput, Error> {
        self.apply_edit(
            revision,
            Operation::SwapListSlots {
                form,
                index_a,
                index_b,
            },
        )
    }

    pub fn swap_list_slots_by_key(
        &mut self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
        index_a: usize,
        index_b: usize,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let handle = {
            let state = self.state.as_ref().unwrap();
            let selection = resolve_selection_by_key(
                &state.view,
                &state.plugin_names,
                self.revision(),
                namespace,
                local_id,
            )?;
            selection.handle()
        };
        self.swap_list_slots(revision, handle, index_a, index_b)
    }

    pub fn swap_list_slots_for_selection(
        &mut self,
        revision: &DocumentRevision,
        selection: &FormSelection,
        index_a: usize,
        index_b: usize,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let handle = {
            let current = self.revision();
            let state = self.state.as_ref().unwrap();
            validate_selection_in_view(&state.view, &current, selection)?;
            selection.handle()
        };
        self.swap_list_slots(revision, handle, index_a, index_b)
    }

    pub fn copy_current_list_slot(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    ) -> Result<CommandOutput, Error> {
        self.apply_edit(
            revision,
            Operation::CopyCurrentListSlot {
                form,
                from_index,
                to_index,
            },
        )
    }

    pub fn copy_current_list_slot_by_key(
        &mut self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
        from_index: usize,
        to_index: usize,
    ) -> Result<CommandOutput, Error> {
        let handle = self
            .resolve_selection_by_key(revision, namespace, local_id)?
            .handle();
        self.copy_current_list_slot(revision, handle, from_index, to_index)
    }

    pub fn copy_current_list_slot_for_selection(
        &mut self,
        revision: &DocumentRevision,
        selection: &FormSelection,
        from_index: usize,
        to_index: usize,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        validate_selection_in_view(&self.state.as_ref().unwrap().view, revision, selection)?;
        self.copy_current_list_slot(revision, selection.handle(), from_index, to_index)
    }

    pub fn move_list_slot(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    ) -> Result<CommandOutput, Error> {
        self.apply_edit(
            revision,
            Operation::MoveListSlot {
                form,
                from_index,
                to_index,
            },
        )
    }

    pub fn move_list_slot_by_key(
        &mut self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
        from_index: usize,
        to_index: usize,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let handle = {
            let state = self.state.as_ref().unwrap();
            let selection = resolve_selection_by_key(
                &state.view,
                &state.plugin_names,
                self.revision(),
                namespace,
                local_id,
            )?;
            selection.handle()
        };
        self.move_list_slot(revision, handle, from_index, to_index)
    }

    pub fn move_list_slot_for_selection(
        &mut self,
        revision: &DocumentRevision,
        selection: &FormSelection,
        from_index: usize,
        to_index: usize,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let handle = {
            let current = self.revision();
            let state = self.state.as_ref().unwrap();
            validate_selection_in_view(&state.view, &current, selection)?;
            selection.handle()
        };
        self.move_list_slot(revision, handle, from_index, to_index)
    }

    pub fn revert_form_changes(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let (ops, next_seq) = {
            let state = self.state.as_ref().unwrap();
            let active = state
                .view
                .registry()
                .active_plugin_idx()
                .ok_or(Error::Edit(ck_edit::Error::NoActiveFile))?;
            let row = canonical_row_for_handle(&state.view, form)
                .map_err(|_| Error::Edit(ck_edit::Error::UnknownForm))?;
            validate_writable_flst_row(&state.view, active, row, form, state.has_usage)?;
            let form_change_count =
                count_changes_for_form(&state.view, state.history.changes(), form)?;
            if form_change_count == 0 {
                return Ok(CommandOutput::Edited {
                    revision: self.revision(),
                    is_dirty: state.history.is_dirty(),
                    change_count: state.history.changes().len(),
                });
            }
            if state.history.undo_depth() >= self.config.history_limit {
                return Err(Error::Edit(ck_edit::Error::HistoryLimit));
            }
            let needed_bytes =
                form_change_count
                    .checked_mul(size_of::<Change>())
                    .ok_or(Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
                        requested_bytes: usize::MAX,
                        budget_bytes: self.group_history_budget,
                    }))?;
            if needed_bytes > self.group_history_budget {
                return Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
                    requested_bytes: needed_bytes,
                    budget_bytes: self.group_history_budget,
                }));
            }
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            (state.history.applied_ops().to_vec(), next_seq)
        };
        self.commit_replayed_edit(&ops, Operation::RevertFormChanges(form), next_seq)
    }

    pub fn revert_form_changes_by_key(
        &mut self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let handle = {
            let state = self.state.as_ref().unwrap();
            let selection = resolve_selection_by_key(
                &state.view,
                &state.plugin_names,
                self.revision(),
                namespace,
                local_id,
            )?;
            selection.handle()
        };
        self.revert_form_changes(revision, handle)
    }

    pub fn revert_form_changes_for_selection(
        &mut self,
        revision: &DocumentRevision,
        selection: &FormSelection,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let handle = {
            let current = self.revision();
            let state = self.state.as_ref().unwrap();
            validate_selection_in_view(&state.view, &current, selection)?;
            selection.handle()
        };
        self.revert_form_changes(revision, handle)
    }

    pub fn revert_all_changes(
        &mut self,
        revision: &DocumentRevision,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let (ops, next_seq) = {
            let state = self.state.as_ref().unwrap();
            state
                .view
                .registry()
                .active_plugin_idx()
                .ok_or(Error::Edit(ck_edit::Error::NoActiveFile))?;
            if state.has_usage {
                return Err(Error::Edit(ck_edit::Error::UsageNotRebuildable));
            }
            let change_count = state.history.changes().len();
            if change_count == 0 {
                return Ok(CommandOutput::Edited {
                    revision: self.revision(),
                    is_dirty: false,
                    change_count: 0,
                });
            }
            if state.history.undo_depth() >= self.config.history_limit {
                return Err(Error::Edit(ck_edit::Error::HistoryLimit));
            }
            let needed_bytes = revert_all_group_history_entry_bytes(change_count).ok_or(
                Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
                    requested_bytes: usize::MAX,
                    budget_bytes: self.group_history_budget,
                }),
            )?;
            if needed_bytes > self.group_history_budget {
                return Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded {
                    requested_bytes: needed_bytes,
                    budget_bytes: self.group_history_budget,
                }));
            }
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            (state.history.applied_ops().to_vec(), next_seq)
        };
        self.commit_replayed_edit(&ops, Operation::RevertAllChanges, next_seq)
    }

    fn commit_replayed_edit(
        &mut self,
        ops: &[Operation],
        op: Operation,
        next_seq: u64,
    ) -> Result<CommandOutput, Error> {
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            ops,
        )?;
        let before_rev = editor.revision();
        let after_rev = editor.apply(&before_rev, op)?;
        let changed = after_rev.sequence() != before_rev.sequence();
        let next_changes: Vec<Change> = editor.changes().copied().collect();
        drop(editor);
        let state = self.state.as_mut().unwrap();
        if changed {
            state.history.commit_edit(op, next_changes);
            state.edit_sequence = next_seq;
            state.selected = None;
        }
        let change_count = state.history.changes().len();
        let is_dirty = state.history.is_dirty();
        Ok(CommandOutput::Edited {
            revision: self.revision(),
            is_dirty,
            change_count,
        })
    }

    pub(crate) fn undo(&mut self, revision: &DocumentRevision) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let (ops, next_seq) = {
            let state = self.state.as_ref().unwrap();
            if state.view.registry().active_plugin_idx().is_none() {
                return Err(Error::Edit(ck_edit::Error::NoActiveFile));
            }
            if state.history.undo_depth() == 0 {
                return Err(Error::Edit(ck_edit::Error::NoHistory));
            }
            state
                .history
                .check_total_within_limit(self.config.history_limit)?;
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            (state.history.applied_ops().to_vec(), next_seq)
        };
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            &ops,
        )?;
        let before_rev = editor.revision();
        editor.undo(&before_rev)?;
        let next_changes: Vec<Change> = editor.changes().copied().collect();
        drop(editor);
        let state = self.state.as_mut().unwrap();
        state.history.commit_undo(next_changes)?;
        state.edit_sequence = next_seq;
        state.selected = None;
        let change_count = state.history.changes().len();
        let is_dirty = state.history.is_dirty();
        Ok(CommandOutput::Edited {
            revision: self.revision(),
            is_dirty,
            change_count,
        })
    }

    pub(crate) fn redo(&mut self, revision: &DocumentRevision) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let (ops, op, next_seq) = {
            let state = self.state.as_ref().unwrap();
            if state.view.registry().active_plugin_idx().is_none() {
                return Err(Error::Edit(ck_edit::Error::NoActiveFile));
            }
            let op = state
                .history
                .peek_redo()
                .ok_or(Error::Edit(ck_edit::Error::NoHistory))?;
            state
                .history
                .check_total_within_limit(self.config.history_limit)?;
            if state.history.undo_depth() >= self.config.history_limit {
                return Err(Error::Edit(ck_edit::Error::HistoryLimit));
            }
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            (state.history.applied_ops().to_vec(), op, next_seq)
        };
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            &ops,
        )?;
        let before_rev = editor.revision();
        let after_rev = editor.apply(&before_rev, op)?;
        if after_rev.sequence() == before_rev.sequence() {
            return Err(Error::Edit(ck_edit::Error::NoHistory));
        }
        let next_changes: Vec<Change> = editor.changes().copied().collect();
        drop(editor);
        let state = self.state.as_mut().unwrap();
        state.history.commit_redo(next_changes)?;
        state.edit_sequence = next_seq;
        state.selected = None;
        let change_count = state.history.changes().len();
        let is_dirty = state.history.is_dirty();
        Ok(CommandOutput::Edited {
            revision: self.revision(),
            is_dirty,
            change_count,
        })
    }

    pub fn undo_steps(
        &mut self,
        revision: &DocumentRevision,
        steps: usize,
    ) -> Result<HistoryStepReport, Error> {
        self.check_open_revision(revision)?;
        let (ops, next_seq) = {
            let state = self.state.as_ref().unwrap();
            if state.view.registry().active_plugin_idx().is_none() {
                return Err(Error::Edit(ck_edit::Error::NoActiveFile));
            }
            if steps == 0 {
                return Err(Error::Edit(ck_edit::Error::InvalidStepCount {
                    requested: 0,
                }));
            }
            let available = state.history.undo_depth();
            if steps > available {
                return Err(Error::Edit(ck_edit::Error::InsufficientHistory {
                    requested: steps,
                    available,
                }));
            }
            state
                .history
                .check_total_within_limit(self.config.history_limit)?;
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            (state.history.applied_ops().to_vec(), next_seq)
        };
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            &ops,
        )?;
        let before_rev = editor.revision();
        editor.undo_steps(&before_rev, steps)?;
        let next_changes: Vec<Change> = editor.changes().copied().collect();
        drop(editor);
        let state = self.state.as_mut().unwrap();
        state.history.commit_undo_steps(steps, next_changes)?;
        state.edit_sequence = next_seq;
        state.selected = None;
        let change_count = state.history.changes().len();
        let is_dirty = state.history.is_dirty();
        let undo_depth = state.history.undo_depth();
        let redo_depth = state.history.redo_depth();
        Ok(HistoryStepReport {
            revision: self.revision(),
            applied_steps: steps,
            is_dirty,
            change_count,
            undo_depth,
            redo_depth,
        })
    }

    pub fn redo_steps(
        &mut self,
        revision: &DocumentRevision,
        steps: usize,
    ) -> Result<HistoryStepReport, Error> {
        self.check_open_revision(revision)?;
        let (ops, redo_ops, next_seq) = {
            let state = self.state.as_ref().unwrap();
            if state.view.registry().active_plugin_idx().is_none() {
                return Err(Error::Edit(ck_edit::Error::NoActiveFile));
            }
            if steps == 0 {
                return Err(Error::Edit(ck_edit::Error::InvalidStepCount {
                    requested: 0,
                }));
            }
            let available = state.history.redo_depth();
            if steps > available {
                return Err(Error::Edit(ck_edit::Error::InsufficientHistory {
                    requested: steps,
                    available,
                }));
            }
            state
                .history
                .check_total_within_limit(self.config.history_limit)?;
            let target_undo_depth = state
                .history
                .undo_depth()
                .checked_add(steps)
                .ok_or(Error::Edit(ck_edit::Error::HistoryLimit))?;
            if target_undo_depth > self.config.history_limit {
                return Err(Error::Edit(ck_edit::Error::HistoryLimit));
            }
            let next_seq = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            let redo_ops = state.history.peek_redo_steps(steps).ok_or(Error::Edit(
                ck_edit::Error::InsufficientHistory {
                    requested: steps,
                    available,
                },
            ))?;
            (state.history.applied_ops().to_vec(), redo_ops, next_seq)
        };
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            &ops,
        )?;
        for &op in &redo_ops {
            let before_rev = editor.revision();
            let after_rev = editor.apply(&before_rev, op)?;
            if after_rev.sequence() == before_rev.sequence() {
                return Err(Error::Edit(ck_edit::Error::NoHistory));
            }
        }
        let next_changes: Vec<Change> = editor.changes().copied().collect();
        drop(editor);
        let state = self.state.as_mut().unwrap();
        state.history.commit_redo_steps(steps, next_changes)?;
        state.edit_sequence = next_seq;
        state.selected = None;
        let change_count = state.history.changes().len();
        let is_dirty = state.history.is_dirty();
        let undo_depth = state.history.undo_depth();
        let redo_depth = state.history.redo_depth();
        Ok(HistoryStepReport {
            revision: self.revision(),
            applied_steps: steps,
            is_dirty,
            change_count,
            undo_depth,
            redo_depth,
        })
    }
}

pub(crate) fn build_replayed_editor<'s>(
    session: &'s mut Session,
    history_limit: usize,
    group_history_budget: usize,
    ops: &[Operation],
) -> Result<Editor<'s>, Error> {
    let mut editor =
        Editor::new(session, history_limit)?.with_group_history_budget(group_history_budget);
    for &op in ops {
        let rev = editor.revision();
        editor.apply(&rev, op)?;
    }
    Ok(editor)
}

fn count_changes_for_form(
    view: &View,
    changes: &[Change],
    form: FormHandle,
) -> Result<usize, Error> {
    if changes.is_empty() {
        return Ok(0);
    }
    let reg = view.registry();
    let target_key = &reg
        .form(form)
        .map_err(|_| Error::Edit(ck_edit::Error::UnknownForm))?
        .stable_key;
    let start = partition_point_checked(changes, |c| {
        let entry = reg.form(c.form).map_err(|_| Error::StaleHandle)?;
        Ok(&entry.stable_key < target_key)
    })?;
    let end = partition_point_checked(changes, |c| {
        let entry = reg.form(c.form).map_err(|_| Error::StaleHandle)?;
        Ok(&entry.stable_key <= target_key)
    })?;
    Ok(end.saturating_sub(start))
}

fn partition_point_checked<T>(
    slice: &[T],
    mut pred: impl FnMut(&T) -> Result<bool, Error>,
) -> Result<usize, Error> {
    let mut low = 0usize;
    let mut high = slice.len();
    while low < high {
        let mid = low + (high - low) / 2;
        if pred(&slice[mid])? {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    Ok(low)
}
