use crate::edit_history::{Draft, ReplayEdit};
use crate::history::build_replayed_editor;
use crate::{
    AvifField, CommandOutput, Document, DocumentRevision, Error, FormHandle, KywdField,
    SCALAR_REPLAY_BYTES,
};
use ck_edit::ScalarWrite;

#[derive(Debug, Clone)]
pub enum ScalarTarget {
    Handle(FormHandle),
    Key { namespace: String, local_id: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarField {
    GlobFltv,
    Avif(AvifField),
    Kywd(KywdField),
    GmstData,
    FactData,
}

#[derive(Debug, Clone)]
pub struct ScalarEdit {
    pub target: ScalarTarget,
    pub field: ScalarField,
    pub bits: u32,
}

impl ScalarEdit {
    pub fn check_count(requested: usize) -> Result<(), Error> {
        ScalarWrite::check_count(requested)?;
        Ok(())
    }
}

impl Document {
    pub fn batch_set_scalars(
        &mut self,
        revision: &DocumentRevision,
        entries: &[ScalarEdit],
    ) -> Result<CommandOutput, Error> {
        self.check_overlay_revision(revision)?;
        ScalarEdit::check_count(entries.len())?;
        let mut writes = Vec::with_capacity(entries.len());
        for entry in entries {
            let form = match &entry.target {
                ScalarTarget::Handle(h) => *h,
                ScalarTarget::Key {
                    namespace,
                    local_id,
                } => self
                    .resolve_selection_by_key(revision, namespace, *local_id)?
                    .handle(),
            };
            writes.push(match entry.field {
                ScalarField::GlobFltv => {
                    ScalarWrite::Glob(self.glob_proof(revision, form)?, entry.bits)
                }
                ScalarField::Avif(field) => {
                    ScalarWrite::Avif(self.avif_proof(revision, form, field)?, entry.bits)
                }
                ScalarField::Kywd(field) => {
                    ScalarWrite::Kywd(self.kywd_proof(revision, form, field)?, entry.bits)
                }
                ScalarField::FactData => {
                    ScalarWrite::Fact(self.fact_proof(revision, form)?, entry.bits)
                }
                ScalarField::GmstData => {
                    ScalarWrite::Gmst(self.gmst_proof(revision, form)?, entry.bits)
                }
            });
        }
        let state = self.state.as_mut().unwrap();
        let ops = state.history.applied_ops();
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            ops,
        )?;
        let plan = editor.prepare_scalars(&editor.revision(), &writes)?;
        let changed_destinations = plan.changed();
        if changed_destinations != 0 {
            crate::batch::check_replay_budget(
                ops,
                changed_destinations * SCALAR_REPLAY_BYTES,
                self.batch_replay_budget,
            )?;
            let next = state
                .edit_sequence
                .checked_add(1)
                .ok_or(Error::RevisionExhausted)?;
            let op = ReplayEdit::Scalars(plan.replay());
            plan.commit();
            state.history.commit_edit(op, Draft::capture(&editor));
            state.edit_sequence = next;
            state.selected = None;
        }
        drop(editor);
        let change_count = state.history.change_count();
        Ok(CommandOutput::BatchEdited {
            revision: self.revision(),
            changed_destinations,
            change_count,
            is_dirty: change_count != 0,
        })
    }
    pub(crate) fn apply_scalar_edits(
        &mut self,
        revision: &DocumentRevision,
        entries: &[crate::ScalarEdit],
    ) -> Result<crate::CommandOutput, Error> {
        use crate::CommandOutput;
        let CommandOutput::BatchEdited {
            revision,
            is_dirty,
            change_count,
            ..
        } = self.batch_set_scalars(revision, entries)?
        else {
            unreachable!()
        };
        Ok(CommandOutput::Edited {
            revision,
            is_dirty,
            change_count,
        })
    }
}
