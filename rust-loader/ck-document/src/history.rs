use crate::command::{CommandOutput, Error};
use crate::document::Document;
use crate::types::DocumentRevision;
use ck_edit::{Change, Editor, Operation};
use ck_session::Session;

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
}

impl Document {
    pub(crate) fn apply_edit(
        &mut self,
        revision: &DocumentRevision,
        op: Operation,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let ops = self.state.as_ref().unwrap().history.applied_ops().to_vec();
        let mut editor = build_replayed_editor(&mut self.session, self.config.history_limit, &ops)?;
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
        let mut editor = build_replayed_editor(&mut self.session, self.config.history_limit, &ops)?;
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
        let mut editor = build_replayed_editor(&mut self.session, self.config.history_limit, &ops)?;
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
}

pub(crate) fn build_replayed_editor<'s>(
    session: &'s mut Session,
    history_limit: usize,
    ops: &[Operation],
) -> Result<Editor<'s>, Error> {
    let mut editor = Editor::new(session, history_limit)?;
    for &op in ops {
        let rev = editor.revision();
        editor.apply(&rev, op)?;
    }
    Ok(editor)
}
