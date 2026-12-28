use crate::selection::canonical_row_for_handle;
use crate::{Document, DocumentRevision, Error, FormHandle, GlobChange};
use ck_edit::{prove_glob, GlobProof};
use std::io::Read;

impl Document {
    pub(crate) fn glob_proof(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<GlobProof, Error> {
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
        Ok(prove_glob(
            &state.view,
            row,
            form,
            &active.source,
            active.revision,
        )?)
    }
    pub fn glob_changes(&self) -> &[GlobChange] {
        self.state.as_ref().map_or(&[], |s| s.history.globs())
    }
    pub fn projected_glob_fltv(
        &self,
        revision: &DocumentRevision,
        form: FormHandle,
    ) -> Result<u32, Error> {
        let proof = self.glob_proof(revision, form)?;
        Ok(self
            .glob_changes()
            .iter()
            .find(|c| c.form == form)
            .map_or(proof.original(), |c| c.after))
    }
}

impl crate::document::OpenState {
    pub(crate) fn verify_reopen(&self, pinned: &[crate::open::PinnedPlugin]) -> Result<(), Error> {
        let fail = || Error::Save(ck_save::Error::Mismatch);
        if self.pinned.len() != pinned.len() {
            return Err(fail());
        }
        for (a, b) in self.pinned.iter().zip(pinned) {
            let old = a.source.as_slice();
            let new = b.source.as_slice();
            if a.name != b.name || a.active != b.active || old.len() != new.len() {
                return Err(fail());
            }
            let mut cursor = 0;
            if a.active {
                let mut patches: Vec<_> = self
                    .history
                    .changes()
                    .iter()
                    .map(|c| (c.file_offset, c.after.raw))
                    .chain(
                        self.history
                            .globs()
                            .iter()
                            .map(|c| (c.file_offset, c.after)),
                    )
                    .collect();
                patches.sort_unstable_by_key(|p| p.0);
                for (offset, bits) in patches {
                    let at = usize::try_from(offset).map_err(|_| fail())?;
                    let end = at.checked_add(4).ok_or_else(fail)?;
                    if at < cursor
                        || end > old.len()
                        || old[cursor..at] != new[cursor..at]
                        || new[at..end] != bits.to_le_bytes()
                    {
                        return Err(fail());
                    }
                    cursor = end;
                }
            }
            if old[cursor..] != new[cursor..] {
                return Err(fail());
            }
        }
        Ok(())
    }
    pub(crate) fn verify_files(&self) -> Result<(), Error> {
        let mut buf = vec![0; 65536];
        for p in &self.pinned {
            let Some(path) = &p.path else { continue };
            let fail = || Error::Save(ck_save::Error::Binding);
            let mut f = std::fs::File::open(path).map_err(|_| fail())?;
            for chunk in p.source.as_slice().chunks(buf.len()) {
                let read = &mut buf[..chunk.len()];
                f.read_exact(read).map_err(|_| fail())?;
                if read != chunk {
                    return Err(fail());
                }
            }
            if f.read(&mut buf[..1]).map_err(|_| fail())? != 0 {
                return Err(fail());
            }
        }
        Ok(())
    }
}
