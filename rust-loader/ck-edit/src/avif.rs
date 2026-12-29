use super::{Editor, Error};
use ck_fields::{TypedFieldOffset, TypedRecordKind, FOURCC_AVIF};
use ck_io::MemorySource;
use ck_masters::SourceRevision;
use ck_session::View;
use ck_store::{FormHandle, VersionHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AvifField {
    Nam0,
    Avfl,
    Nam1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvifChange {
    pub form: FormHandle,
    pub version: VersionHandle,
    pub field: AvifField,
    pub file_offset: u64,
    pub before: u32,
    pub after: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct AvifProof(pub(super) AvifChange);

impl AvifProof {
    pub fn form(self) -> FormHandle {
        self.0.form
    }
    pub fn field(self) -> AvifField {
        self.0.field
    }
    pub fn original(self) -> u32 {
        self.0.before
    }
    pub fn file_offset(self) -> u64 {
        self.0.file_offset
    }
}

pub fn prove_avif(
    view: &View,
    row: usize,
    form: FormHandle,
    field: AvifField,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<AvifProof, Error> {
    let (version, decoded) = super::scalar_record::inspect_scalar_record(
        view,
        row,
        form,
        source,
        revision,
        FOURCC_AVIF.0,
        7,
    )?;
    let TypedRecordKind::AvifV131(fields) = decoded.fields else {
        return Err(Error::IncompleteSchema);
    };
    let edid = fields.edid.ok_or(Error::IncompleteSchema)?;
    if edid.is_empty_text()
        || !edid.nul_terminated()
        || edid.has_interior_nul()
        || edid.framing.extended_size
        || edid.framing.subrecord_index != 0
    {
        return Err(Error::IncompleteSchema);
    }
    let mut opaque = decoded.opaque_fields.iter().map(|o| o.framing).peekable();
    let mut index = 1;
    for tag in [b"FULL", b"DESC", b"ANAM"] {
        if let Some(frame) = opaque.next_if(|f| &f.tag.0 == tag) {
            if frame.extended_size || frame.subrecord_index != index || frame.data_len == 0 {
                return Err(Error::IncompleteSchema);
            }
            index += 1;
        } else if tag == b"DESC" {
            return Err(Error::IncompleteSchema);
        }
    }
    if opaque.next().is_some() || decoded.opaque_fields_truncated {
        return Err(Error::IncompleteSchema);
    }
    let nam0 = fields.nam0.ok_or(Error::IncompleteSchema)?;
    let avfl = fields.avfl.ok_or(Error::IncompleteSchema)?;
    for raw in [Some(nam0), Some(avfl), fields.nam1].into_iter().flatten() {
        let frame = raw.framing;
        if frame.extended_size || frame.data_len != 4 || frame.subrecord_index != index {
            return Err(Error::IncompleteSchema);
        }
        index += 1;
    }
    if index != decoded.total_subrecords {
        return Err(Error::IncompleteSchema);
    }
    let value = match field {
        AvifField::Nam0 => nam0,
        AvifField::Avfl => avfl,
        AvifField::Nam1 => fields.nam1.ok_or(Error::IncompleteSchema)?,
    };
    let TypedFieldOffset::SourceFile(file_offset) = value.framing.offset else {
        return Err(Error::IncompleteSchema);
    };
    let before = value.raw_u32();
    Ok(AvifProof(AvifChange {
        form,
        version,
        field,
        file_offset,
        before,
        after: before,
    }))
}
impl Editor<'_> {
    pub fn avif_changes(&self) -> impl ExactSizeIterator<Item = &AvifChange> {
        self.avifs.values()
    }
    pub(super) fn restore_avif(&mut self, row: usize, field: AvifField, prior: Option<AvifChange>) {
        if let Some(change) = prior {
            self.avifs.insert((row, field), change);
        } else {
            self.avifs.remove(&(row, field));
        }
    }
}
