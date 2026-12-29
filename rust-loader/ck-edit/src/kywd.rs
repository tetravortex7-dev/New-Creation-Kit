use super::scalar_record::inspect_scalar_record;
use super::{Editor, Error, Revision, UndoEntry};
use ck_fields::{TypedFieldOffset, TypedRawU32, TypedRecordKind, FOURCC_KYWD};
use ck_io::MemorySource;
use ck_masters::SourceRevision;
use ck_session::View;
use ck_store::{FormHandle, VersionHandle};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KywdField {
    Cnam,
    Tnam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KywdChange {
    pub form: FormHandle,
    pub version: VersionHandle,
    pub field: KywdField,
    pub file_offset: u64,
    pub before: u32,
    pub after: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct KywdProof(pub(super) KywdChange);

impl KywdProof {
    pub fn form(self) -> FormHandle {
        self.0.form
    }
    pub fn field(self) -> KywdField {
        self.0.field
    }
    pub fn original(self) -> u32 {
        self.0.before
    }
    pub fn file_offset(self) -> u64 {
        self.0.file_offset
    }
}

#[derive(Debug, Clone, Copy)]
pub struct KywdFormProof {
    form: FormHandle,
    version: VersionHandle,
}

struct VerifiedKywd {
    version: VersionHandle,
    cnam: Option<(u64, u32)>,
    tnam: Option<(u64, u32)>,
}

fn check_field(
    field: TypedRawU32,
    index: usize,
    expected_offset: u64,
) -> Result<(u64, u32), Error> {
    let TypedFieldOffset::SourceFile(file_offset) = field.framing.offset else {
        return Err(Error::IncompleteSchema);
    };
    if field.framing.extended_size
        || field.framing.subrecord_index != index
        || field.framing.data_len != 4
        || file_offset != expected_offset
    {
        return Err(Error::IncompleteSchema);
    }
    Ok((file_offset, field.raw_u32()))
}

fn verify_kywd_record(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<VerifiedKywd, Error> {
    let (version, decoded) =
        inspect_scalar_record(view, row, form, source, revision, FOURCC_KYWD.0, 3)?;
    let v = view
        .registry()
        .version(version)
        .map_err(|_| Error::UnknownForm)?;
    let TypedRecordKind::KywdV131(fields) = decoded.fields else {
        return Err(Error::IncompleteSchema);
    };
    let edid = fields.edid.ok_or(Error::IncompleteSchema)?;
    let edid_data_offset = v
        .payload_span
        .offset
        .checked_add(6)
        .ok_or(Error::IncompleteSchema)?;
    let edid_len = u64::try_from(edid.raw_bytes().len()).map_err(|_| Error::IncompleteSchema)?;
    let edid_end = edid_data_offset
        .checked_add(edid_len)
        .ok_or(Error::IncompleteSchema)?;
    if decoded.total_opaque_fields != 0
        || edid.framing.offset != TypedFieldOffset::SourceFile(edid_data_offset)
        || edid.framing.extended_size
        || edid.framing.subrecord_index != 0
        || edid.is_empty_text()
        || !edid.nul_terminated()
        || edid.has_interior_nul()
    {
        return Err(Error::IncompleteSchema);
    }
    let payload_end = v
        .payload_span
        .checked_end()
        .ok_or(Error::IncompleteSchema)?;
    let (cnam, tnam) = match (fields.cnam, fields.tnam) {
        (Some(c), Some(t)) => {
            let c_off = edid_end.checked_add(6).ok_or(Error::IncompleteSchema)?;
            let t_off = edid_end.checked_add(16).ok_or(Error::IncompleteSchema)?;
            if decoded.total_subrecords != 3
                || edid_end.checked_add(20) != Some(payload_end)
                || Some(v.payload_span.len) != edid_len.checked_add(26)
            {
                return Err(Error::IncompleteSchema);
            }
            (
                Some(check_field(c, 1, c_off)?),
                Some(check_field(t, 2, t_off)?),
            )
        }
        (Some(c), None) => {
            let c_off = edid_end.checked_add(6).ok_or(Error::IncompleteSchema)?;
            if decoded.total_subrecords != 2
                || edid_end.checked_add(10) != Some(payload_end)
                || Some(v.payload_span.len) != edid_len.checked_add(16)
            {
                return Err(Error::IncompleteSchema);
            }
            (Some(check_field(c, 1, c_off)?), None)
        }
        (None, Some(t)) => {
            let t_off = edid_end.checked_add(6).ok_or(Error::IncompleteSchema)?;
            if decoded.total_subrecords != 2
                || edid_end.checked_add(10) != Some(payload_end)
                || Some(v.payload_span.len) != edid_len.checked_add(16)
            {
                return Err(Error::IncompleteSchema);
            }
            (None, Some(check_field(t, 1, t_off)?))
        }
        (None, None) => return Err(Error::IncompleteSchema),
    };
    Ok(VerifiedKywd {
        version,
        cnam,
        tnam,
    })
}

pub fn prove_kywd(
    view: &View,
    row: usize,
    form: FormHandle,
    field: KywdField,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<KywdProof, Error> {
    let verified = verify_kywd_record(view, row, form, source, revision)?;
    let (file_offset, raw) = match field {
        KywdField::Cnam => verified.cnam.ok_or(Error::IncompleteSchema)?,
        KywdField::Tnam => verified.tnam.ok_or(Error::IncompleteSchema)?,
    };
    Ok(KywdProof(KywdChange {
        form,
        version: verified.version,
        field,
        file_offset,
        before: raw,
        after: raw,
    }))
}

pub fn prove_kywd_form(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<KywdFormProof, Error> {
    let verified = verify_kywd_record(view, row, form, source, revision)?;
    Ok(KywdFormProof {
        form,
        version: verified.version,
    })
}

impl Editor<'_> {
    pub fn kywd_changes(&self) -> impl ExactSizeIterator<Item = &KywdChange> {
        self.kywds.values()
    }
    pub(super) fn set_kywd(&mut self, proof: KywdProof, value: u32) -> Result<Revision, Error> {
        let mut c = proof.0;
        let row = self.form_row(c.form)?;
        if self.base.forms()[row].winner.active_version() != Some(c.version) {
            return Err(Error::UnknownForm);
        }
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let key = (row, c.field);
        let prior = self.kywds.get(&key).copied();
        if prior.map_or(c.before, |p| p.after) == value {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        c.after = value;
        self.restore_kywd(row, c.field, (value != c.before).then_some(c));
        self.undo.push(UndoEntry::Kywd {
            row,
            field: c.field,
            prior,
        });
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub(super) fn revert_kywd_form(&mut self, proof: KywdFormProof) -> Result<Revision, Error> {
        let row = self.form_row(proof.form)?;
        if self.base.forms()[row].winner.active_version() != Some(proof.version) {
            return Err(Error::UnknownForm);
        }
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let prior_cnam = self.kywds.get(&(row, KywdField::Cnam)).copied();
        let prior_tnam = self.kywds.get(&(row, KywdField::Tnam)).copied();
        if prior_cnam.is_none() && prior_tnam.is_none() {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        self.kywds.remove(&(row, KywdField::Cnam));
        self.kywds.remove(&(row, KywdField::Tnam));
        self.undo.push(UndoEntry::KywdForm {
            row,
            prior: [prior_cnam, prior_tnam],
        });
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub(super) fn restore_kywd(&mut self, row: usize, field: KywdField, prior: Option<KywdChange>) {
        if let Some(c) = prior {
            self.kywds.insert((row, field), c);
        } else {
            self.kywds.remove(&(row, field));
        }
    }
}
