use super::*;

#[derive(Clone, Copy)]
pub(super) enum Replacement<'a> {
    Edid(&'a str),
    MiscValue(i32),
}

#[derive(Debug)]
pub struct MiscValueEdit {
    pub bytes: Option<Vec<u8>>,
    pub raw: u32,
    pub published: u32,
}

pub fn build_misc_value_edit(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    target: FormHandle,
    value: i32,
    max_bytes: usize,
) -> Result<MiscValueEdit, CreateGlobError> {
    let (bytes, [row]) = edit_records(
        view,
        sources,
        [(target, Replacement::MiscValue(value))],
        max_bytes,
        Family::Misc,
    )?;
    Ok(MiscValueEdit {
        bytes,
        raw: row.raw,
        published: row.published,
    })
}

pub(super) fn candidate(record: &[u8], value: i32) -> Result<Vec<u8>, CreateGlobError> {
    ck_fields::misc_v131_edid(record).map_err(Edid)?;
    let offset = record.len() - ck_fields::MISC_DATA_BYTES;
    if record[offset + 3] & 0x80 != 0 {
        return Err(UnsupportedLayout);
    }
    if value < 0 {
        return Err(Edid(ck_fields::GlobEdidError::InvalidReplacement));
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(record.len())
        .map_err(|_| Allocation)?;
    bytes.extend_from_slice(record);
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    Ok(bytes)
}
