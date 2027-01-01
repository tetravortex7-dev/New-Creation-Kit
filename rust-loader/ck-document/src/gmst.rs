use crate::selection::canonical_row_for_handle;
use crate::{CommandOutput, Document, DocumentRevision, Error, FormHandle, GmstChange};
use ck_edit::{prove_gmst, GmstNumericKind, GmstProof, Operation};

impl Document {
    pub(crate) fn gmst_proof(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<GmstProof, Error> {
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
        Ok(prove_gmst(
            &state.view,
            row,
            form,
            &active.source,
            active.revision,
        )?)
    }

    pub fn set_gmst_data(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        bits: u32,
    ) -> Result<(CommandOutput, GmstNumericKind), Error> {
        let proof = self.gmst_proof(revision, form)?;
        let output = self.apply_edit(revision, Operation::SetGmstData(proof, bits))?;
        Ok((output, proof.kind()))
    }

    pub fn gmst_changes(&self) -> &[GmstChange] {
        self.state.as_ref().map_or(&[], |s| s.history.gmsts())
    }

    pub fn projected_gmst_data(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<u32, Error> {
        Ok(self.projected_gmst_numeric(revision, form)?.1)
    }

    pub(crate) fn projected_gmst_numeric(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<(GmstNumericKind, u32), Error> {
        let proof = self.gmst_proof(revision, form)?;
        let bits = self
            .gmst_changes()
            .iter()
            .find(|c| c.form == form)
            .map_or(proof.original(), |c| c.after);
        Ok((proof.kind(), bits))
    }
}
