use crate::selection::canonical_row_for_handle;
use crate::{Document, DocumentRevision, Error, FactChange, FormHandle};
use ck_edit::{prove_fact, FactProof};

impl Document {
    pub(crate) fn fact_proof(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<FactProof, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().unwrap();
        let active = state
            .pinned
            .iter()
            .find(|p| p.active)
            .ok_or(ck_edit::Error::NoActiveFile)?;
        let row =
            canonical_row_for_handle(&state.view, form).map_err(|_| ck_edit::Error::UnknownForm)?;
        if state.has_usage {
            return Err(ck_edit::Error::UsageNotRebuildable.into());
        }
        Ok(prove_fact(
            &state.view,
            row,
            form,
            &active.source,
            active.revision,
        )?)
    }

    pub fn fact_changes(&self) -> &[FactChange] {
        self.state.as_ref().map_or(&[], |s| s.history.facts())
    }

    pub fn projected_fact_data(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<u32, Error> {
        let proof = self.fact_proof(revision, form)?;
        Ok(self
            .fact_changes()
            .iter()
            .find(|c| c.form == form)
            .map_or(proof.original(), |c| c.after))
    }

    pub fn set_fact_data(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        value: u32,
    ) -> Result<crate::CommandOutput, Error> {
        self.apply_scalar_edits(
            revision,
            &[crate::ScalarEdit {
                target: crate::ScalarTarget::Handle(form),
                field: crate::ScalarField::FactData,
                bits: value,
            }],
        )
    }
}
