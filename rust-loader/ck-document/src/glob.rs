use crate::selection::canonical_row_for_handle;
use crate::{Document, DocumentRevision, Error, FormHandle, GlobChange};
use ck_edit::{prove_glob, GlobProof};
use ck_io::{compare_snapshots, read_exact_at, validate_for_publication, ByteSource, FileSource};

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

pub(crate) fn verify_patched_bytes(
    old: &[u8],
    new: &[u8],
    patches: &mut [(u64, u32)],
) -> Result<(), Error> {
    let fail = || Error::Save(ck_save::Error::Mismatch);
    if old.len() != new.len() {
        return Err(fail());
    }
    patches.sort_unstable_by_key(|p| p.0);
    let mut cursor = 0;
    for &(offset, bits) in patches.iter() {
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
    if old[cursor..] != new[cursor..] {
        return Err(fail());
    }
    Ok(())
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
            if a.name != b.name || a.active != b.active {
                return Err(fail());
            }
            if !a.active {
                if let (Some(fa), Some(fb)) = (
                    a.source.identity().file_identity(),
                    b.source.identity().file_identity(),
                ) {
                    compare_snapshots(&fa.snapshot, &fb.snapshot, true, fa.generation)
                        .map_err(|_| fail())?;
                }
                if old != new {
                    return Err(fail());
                }
                continue;
            }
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
                .chain(
                    self.history
                        .facts()
                        .iter()
                        .map(|c| (c.file_offset, c.after)),
                )
                .chain(
                    self.history
                        .avifs()
                        .iter()
                        .map(|c| (c.file_offset, c.after)),
                )
                .chain(
                    self.history
                        .kywds()
                        .iter()
                        .map(|c| (c.file_offset, c.after)),
                )
                .chain(
                    self.history
                        .gmsts()
                        .iter()
                        .map(|c| (c.file_offset, c.after)),
                )
                .collect();
            verify_patched_bytes(old, new, &mut patches)?;
        }
        Ok(())
    }
    pub(crate) fn verify_files(&self) -> Result<(), Error> {
        let fail = || Error::Save(ck_save::Error::Binding);
        let mut buf = vec![0u8; 65536];
        let original = self
            .history
            .creation
            .as_ref()
            .filter(|c| c.applied)
            .map(|c| &c.alternate);
        for p in self.pinned.iter().chain(original) {
            match (&p.path, p.source.identity().file_identity()) {
                (None, None) => {
                    validate_for_publication(&p.source).map_err(|_| fail())?;
                }
                (Some(path), Some(expected)) => {
                    if !path.is_absolute()
                        || expected.path.as_deref() != Some(path.as_path())
                        || !expected.snapshot.identity.has_strong_file_id()
                        || expected.snapshot.byte_len != p.source.as_slice().len() as u64
                    {
                        return Err(fail());
                    }
                    validate_for_publication(&p.source).map_err(|_| fail())?;
                    let live = FileSource::open_autonomous(path, expected.generation)
                        .map_err(|_| fail())?;
                    validate_for_publication(&live).map_err(|_| fail())?;
                    compare_snapshots(
                        &expected.snapshot,
                        &live.file_identity().snapshot,
                        true,
                        expected.generation,
                    )
                    .map_err(|_| fail())?;
                    let mut offset = 0u64;
                    for chunk in p.source.as_slice().chunks(buf.len()) {
                        let read = &mut buf[..chunk.len()];
                        read_exact_at(&live, offset, read, None).map_err(|_| fail())?;
                        if read != chunk {
                            return Err(fail());
                        }
                        offset = offset.checked_add(chunk.len() as u64).ok_or_else(fail)?;
                    }
                    validate_for_publication(&live).map_err(|_| fail())?;
                }
                _ => return Err(fail()),
            }
        }
        Ok(())
    }
}
