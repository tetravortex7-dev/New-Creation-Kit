use super::{Editor, Error};
use ck_fields::{TypedFieldOffset, TypedRecordKind, FOURCC_FACT};
use ck_io::MemorySource;
use ck_masters::SourceRevision;
use ck_session::View;
use ck_store::{FormHandle, VersionHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactChange {
    pub form: FormHandle,
    pub version: VersionHandle,
    pub file_offset: u64,
    pub before: u32,
    pub after: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct FactProof(pub(super) FactChange);

impl FactProof {
    pub fn form(self) -> FormHandle {
        self.0.form
    }
    pub fn original(self) -> u32 {
        self.0.before
    }
    pub fn file_offset(self) -> u64 {
        self.0.file_offset
    }
}

pub fn prove_fact(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<FactProof, Error> {
    let (version, decoded) = super::scalar_record::inspect_scalar_record(
        view,
        row,
        form,
        source,
        revision,
        FOURCC_FACT.0,
        51,
    )?;
    let TypedRecordKind::FactV131(fields) = decoded.fields else {
        return Err(Error::IncompleteSchema);
    };
    let edid = fields.edid.ok_or(Error::IncompleteSchema)?;
    let value = fields.data.ok_or(Error::IncompleteSchema)?;
    if !edid.text_bytes().is_ascii()
        || !edid.nul_terminated()
        || edid.has_interior_nul()
        || decoded.opaque_fields_truncated
    {
        return Err(Error::IncompleteSchema);
    }
    let mut index = 0;
    let mut check = |frame: ck_fields::TypedFieldFraming, widths: std::ops::RangeInclusive<u64>| {
        if frame.extended_size
            || frame.subrecord_index != index
            || !widths.contains(&frame.data_len)
        {
            return Err(Error::IncompleteSchema);
        }
        index += 1;
        Ok(())
    };
    check(edid.framing, 10..=48)?;
    let mut opaque = decoded.opaque_fields.iter().map(|o| o.framing).peekable();
    if let Some(f) = opaque.next_if(|f| &f.tag.0 == b"FULL") {
        check(f, 4..=36)?;
    }
    for _ in 0..42 {
        let Some(f) = opaque.next_if(|f| &f.tag.0 == b"XNAM") else {
            break;
        };
        check(f, 12..=12)?;
    }
    check(value.framing, 4..=4)?;
    if let Some(c) = fields.crgr {
        check(c.framing, 4..=4)?;
    }
    check(
        opaque
            .next_if(|f| &f.tag.0 == b"CRVA")
            .ok_or(Error::IncompleteSchema)?,
        20..=20,
    )?;
    for c in [fields.vend, fields.venc].into_iter().flatten() {
        check(c.framing, 4..=4)?;
    }
    check(
        opaque
            .next_if(|f| &f.tag.0 == b"VENV")
            .ok_or(Error::IncompleteSchema)?,
        12..=12,
    )?;
    if let Some(f) = opaque.next_if(|f| &f.tag.0 == b"PLVD") {
        check(f, 16..=16)?;
    }
    if index != decoded.total_subrecords {
        return Err(Error::IncompleteSchema);
    }
    let TypedFieldOffset::SourceFile(file_offset) = value.framing.offset else {
        return Err(Error::IncompleteSchema);
    };
    let before = value.raw_u32();
    Ok(FactProof(FactChange {
        form,
        version,
        file_offset,
        before,
        after: before,
    }))
}
impl Editor<'_> {
    pub fn fact_changes(&self) -> impl ExactSizeIterator<Item = &FactChange> {
        self.facts.values()
    }
    pub(super) fn restore_fact(&mut self, row: usize, prior: Option<FactChange>) {
        if let Some(change) = prior {
            self.facts.insert(row, change);
        } else {
            self.facts.remove(&row);
        }
    }
}
