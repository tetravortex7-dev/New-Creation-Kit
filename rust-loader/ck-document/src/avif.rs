use crate::selection::canonical_row_for_handle;
use crate::{AvifChange, AvifField, Document, DocumentRevision, Error, FormHandle};
use ck_edit::{prove_avif, AvifProof};

impl Document {
    pub(crate) fn avif_proof(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: AvifField,
    ) -> Result<AvifProof, Error> {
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
        Ok(prove_avif(
            &state.view,
            row,
            form,
            field,
            &active.source,
            active.revision,
        )?)
    }

    pub fn avif_changes(&self) -> &[AvifChange] {
        self.state.as_ref().map_or(&[], |s| s.history.avifs())
    }

    pub fn projected_avif_scalar(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: AvifField,
    ) -> Result<u32, Error> {
        let proof = self.avif_proof(revision, form, field)?;
        Ok(self
            .avif_changes()
            .iter()
            .find(|c| c.form == form && c.field == field)
            .map_or(proof.original(), |c| c.after))
    }

    pub fn set_avif_scalar(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        field: AvifField,
        value: u32,
    ) -> Result<crate::CommandOutput, Error> {
        self.apply_avif(revision, &[entry(form, field, value)])
    }
    pub(crate) fn revert_avif(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<crate::CommandOutput, Error> {
        let entries: Vec<_> = self
            .avif_changes()
            .iter()
            .filter(|c| c.form == form)
            .map(|c| entry(form, c.field, c.before))
            .collect();
        if entries.is_empty() {
            self.avif_proof(revision, form, AvifField::Nam0)?;
            let status = self.status();
            return Ok(crate::CommandOutput::Edited {
                revision: self.revision(),
                is_dirty: status.is_dirty,
                change_count: status.change_count,
            });
        }
        self.apply_avif(revision, &entries)
    }
    fn apply_avif(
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
fn entry(form: FormHandle, field: AvifField, bits: u32) -> crate::ScalarEdit {
    crate::ScalarEdit {
        target: crate::ScalarTarget::Handle(form),
        field: crate::ScalarField::Avif(field),
        bits,
    }
}
