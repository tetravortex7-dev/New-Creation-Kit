use crate::edit_history::ReplayEdit;
use crate::history::build_replayed_editor;
use crate::{CommandOutput, Document, DocumentRevision, Error, FormHandle, SlotCopies};

pub const BATCH_REPLAY_BUDGET_BYTES: usize = 1 << 20;

impl Document {
    pub fn batch_copy_list_slots(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        copies: SlotCopies,
    ) -> Result<CommandOutput, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_mut().unwrap();
        let ops = state.history.applied_ops();
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            ops,
        )?;
        let (_, changed_destinations) =
            editor.batch_copy_list_slots(&editor.revision(), form, &copies)?;
        if changed_destinations != 0 {
            check_replay_budget(ops, copies.replay_bytes(), self.batch_replay_budget)?;
            let next = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            let changes = crate::edit_history::Draft::capture(&editor);
            state
                .history
                .commit_edit(ReplayEdit::Batch { form, copies }, changes);
            state.edit_sequence = next;
            state.selected = None;
        }
        drop(editor);
        let change_count = state.history.change_count();
        let is_dirty = state.history.is_dirty();
        Ok(CommandOutput::BatchEdited {
            revision: self.revision(),
            changed_destinations,
            change_count,
            is_dirty,
        })
    }
}

pub(crate) fn check_replay_budget(
    ops: &[ReplayEdit],
    added: usize,
    budget_bytes: usize,
) -> Result<(), Error> {
    let requested_bytes = ops
        .iter()
        .fold(added, |n, op| n.saturating_add(op.replay_bytes()));
    if requested_bytes > budget_bytes {
        return Err(Error::BatchReplayBudgetExceeded {
            requested_bytes,
            budget_bytes,
        });
    }
    Ok(())
}
