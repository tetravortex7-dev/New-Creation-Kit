use crate::selection::canonical_row_for_handle;
use crate::{Document, DocumentRevision, Error, FormHandle, KywdChange, KywdField};
use ck_edit::{prove_kywd, prove_kywd_form, KywdFormProof, KywdProof};

impl Document {
    pub(crate) fn kywd_proof(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: KywdField,
    ) -> Result<KywdProof, Error> {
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
        Ok(prove_kywd(
            &state.view,
            row,
            form,
            field,
            &active.source,
            active.revision,
        )?)
    }

    pub(crate) fn kywd_form_proof(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<KywdFormProof, Error> {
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
        Ok(prove_kywd_form(
            &state.view,
            row,
            form,
            &active.source,
            active.revision,
        )?)
    }

    pub fn kywd_changes(&self) -> &[KywdChange] {
        self.state.as_ref().map_or(&[], |s| s.history.kywds())
    }

    pub fn projected_kywd_scalar(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: KywdField,
    ) -> Result<u32, Error> {
        let proof = self.kywd_proof(revision, form, field)?;
        Ok(self
            .kywd_changes()
            .iter()
            .find(|c| c.form == form && c.field == field)
            .map_or(proof.original(), |c| c.after))
    }
}
