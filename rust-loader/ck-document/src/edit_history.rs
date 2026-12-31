use crate::Error;
use ck_edit::{Change, Editor, Operation, Revision, SlotCopies};
use ck_store::FormHandle;

pub(crate) enum ReplayEdit {
    Single(Operation),
    Scalars(Box<[ck_edit::ScalarWrite]>),
    Batch {
        form: FormHandle,
        copies: SlotCopies,
    },
}

impl ReplayEdit {
    pub(crate) fn apply(
        &self,
        editor: &mut Editor<'_>,
        rev: &Revision,
    ) -> Result<Revision, ck_edit::Error> {
        match self {
            Self::Scalars(writes) => Ok(editor.prepare_scalars(rev, writes)?.commit()),
            Self::Single(op) => editor.apply(rev, *op),
            Self::Batch { form, copies } => Ok(editor.batch_copy_list_slots(rev, *form, copies)?.0),
        }
    }

    pub(crate) fn replay_bytes(&self) -> usize {
        match self {
            Self::Scalars(writes) => std::mem::size_of_val(&**writes),
            Self::Single(_) => 0,
            Self::Batch { copies, .. } => copies.replay_bytes(),
        }
    }
}

pub(crate) struct Draft {
    slots: Vec<Change>,
    globs: Vec<ck_edit::GlobChange>,
    avifs: Vec<ck_edit::AvifChange>,
    facts: Vec<ck_edit::FactChange>,
    kywds: Vec<ck_edit::KywdChange>,
    gmsts: Vec<ck_edit::GmstChange>,
}
impl Draft {
    pub(crate) fn capture(editor: &Editor<'_>) -> Self {
        Self {
            slots: editor.changes().copied().collect(),
            globs: editor.glob_changes().copied().collect(),
            avifs: editor.avif_changes().copied().collect(),
            facts: editor.fact_changes().copied().collect(),
            kywds: editor.kywd_changes().copied().collect(),
            gmsts: editor.gmst_changes().copied().collect(),
        }
    }
}
pub(crate) struct EditHistory {
    pub(crate) creation: Option<crate::creation::Creation>,
    applied_ops: Vec<ReplayEdit>,
    undone_ops: Vec<ReplayEdit>,
    changes: Draft,
}

impl EditHistory {
    pub(crate) fn new() -> Self {
        Self {
            creation: None,
            applied_ops: Vec::new(),
            undone_ops: Vec::new(),
            changes: Draft {
                slots: Vec::new(),
                globs: Vec::new(),
                avifs: Vec::new(),
                facts: Vec::new(),
                kywds: Vec::new(),
                gmsts: Vec::new(),
            },
        }
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.change_count() != 0
    }

    pub(crate) fn changes(&self) -> &[Change] {
        &self.changes.slots
    }
    pub(crate) fn change_count(&self) -> usize {
        self.undo_creation_count()
            + self.changes.slots.len()
            + self.changes.globs.len()
            + self.changes.avifs.len()
            + self.changes.facts.len()
            + self.changes.kywds.len()
            + self.changes.gmsts.len()
    }
    pub(crate) fn globs(&self) -> &[ck_edit::GlobChange] {
        &self.changes.globs
    }
    pub(crate) fn facts(&self) -> &[ck_edit::FactChange] {
        &self.changes.facts
    }
    pub(crate) fn avifs(&self) -> &[ck_edit::AvifChange] {
        &self.changes.avifs
    }
    pub(crate) fn kywds(&self) -> &[ck_edit::KywdChange] {
        &self.changes.kywds
    }
    pub(crate) fn gmsts(&self) -> &[ck_edit::GmstChange] {
        &self.changes.gmsts
    }

    pub(crate) fn applied_ops(&self) -> &[ReplayEdit] {
        self.applied_ops.as_slice()
    }

    pub(crate) fn undo_depth(&self) -> usize {
        self.applied_ops.len() + self.undo_creation_count()
    }

    fn undo_creation_count(&self) -> usize {
        usize::from(self.creation.as_ref().is_some_and(|c| c.applied))
    }

    pub(crate) fn redo_depth(&self) -> usize {
        self.undone_ops.len() + usize::from(self.creation.as_ref().is_some_and(|c| !c.applied))
    }

    pub(crate) fn peek_redo(&self) -> Option<&ReplayEdit> {
        self.undone_ops.last()
    }

    pub(crate) fn peek_redo_steps(&self, steps: usize) -> Option<&[ReplayEdit]> {
        if steps == 0 || steps > self.undone_ops.len() {
            return None;
        }
        Some(&self.undone_ops[self.undone_ops.len() - steps..])
    }

    pub(crate) fn check_total_within_limit(&self, history_limit: usize) -> Result<(), Error> {
        let total = self
            .undo_depth()
            .checked_add(self.redo_depth())
            .ok_or(Error::Edit(ck_edit::Error::HistoryLimit))?;
        if total > history_limit {
            return Err(Error::Edit(ck_edit::Error::HistoryLimit));
        }
        Ok(())
    }

    pub(crate) fn commit_edit(&mut self, op: ReplayEdit, next_changes: Draft) {
        self.creation = None;
        self.undone_ops.clear();
        self.applied_ops.push(op);
        self.changes = next_changes;
    }

    pub(crate) fn commit_undo(&mut self, next_changes: Draft) -> Result<(), Error> {
        let undone_op = self
            .applied_ops
            .pop()
            .ok_or(Error::Edit(ck_edit::Error::NoHistory))?;
        self.undone_ops.push(undone_op);
        self.changes = next_changes;
        Ok(())
    }

    pub(crate) fn commit_redo(&mut self, next_changes: Draft) -> Result<(), Error> {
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
        next_changes: Draft,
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
        next_changes: Draft,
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
