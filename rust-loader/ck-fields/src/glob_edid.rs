use crate::{
    new_glob::valid_glob_edid, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID, FOURCC_FLTV, FOURCC_GLOB,
    MAX_GLOB_EDID_LEN,
};
use crate::{FOURCC_CNAM, FOURCC_KYWD, FOURCC_TNAM};
use ck_format::{
    parse_record_header, SubrecordIter, SubrecordSizeKind, RECORD_HEADER_SIZE,
    SUBRECORD_HEADER_SIZE,
};
use GlobEdidError::*;

const HEADER: usize = RECORD_HEADER_SIZE as usize;
const FIXED: usize = HEADER + 2 * SUBRECORD_HEADER_SIZE as usize + 4 + 1;
const MAX_RECORD: usize = FIXED + MAX_GLOB_EDID_LEN;

#[derive(Debug, PartialEq, Eq)]
pub enum GlobEdidError {
    UnsupportedHeader,
    InvalidLayout,
    InvalidSourceEdid,
    InvalidReplacement,
    SizeOverflow,
    OutputLimit,
    AllocationFailed,
}

pub fn build_glob_v131_edid_candidate(
    record: &[u8],
    replacement: &str,
    max_output_bytes: usize,
) -> Result<Vec<u8>, GlobEdidError> {
    let (_, suffix) = parts(record, false)?;
    replace(record, suffix, replacement, max_output_bytes)
}

pub fn kywd_v131_edid(record: &[u8]) -> Result<&str, GlobEdidError> {
    let (name, _) = parts(record, true)?;
    std::str::from_utf8(name).map_err(|_| InvalidSourceEdid)
}

pub fn build_kywd_v131_edid_candidate(
    record: &[u8],
    replacement: &str,
    max_output_bytes: usize,
) -> Result<Vec<u8>, GlobEdidError> {
    let (_, suffix) = parts(record, true)?;
    replace(record, suffix, replacement, max_output_bytes)
}

fn parts(record: &[u8], kywd: bool) -> Result<(&[u8], &[u8]), GlobEdidError> {
    let expected = if kywd { FOURCC_KYWD } else { FOURCC_GLOB };
    let maximum = if kywd { MAX_RECORD + 10 } else { MAX_RECORD };
    let header = parse_record_header(record, 0).map_err(|_| InvalidLayout)?;
    if header.record_type != expected
        || header.internal_version != FALLOUT4_INTERNAL_VERSION
        || header.flags != 0
    {
        return Err(UnsupportedHeader);
    }
    let body = &record[HEADER..];
    if record.len() > maximum || usize::try_from(header.data_size).ok() != Some(body.len()) {
        return Err(InvalidLayout);
    }
    let mut fields = SubrecordIter::new(body, RECORD_HEADER_SIZE);
    let id = fields
        .next()
        .ok_or(InvalidLayout)?
        .map_err(|_| InvalidLayout)?;
    let value = fields
        .next()
        .ok_or(InvalidLayout)?
        .map_err(|_| InvalidLayout)?;
    if id.tag != FOURCC_EDID
        || !matches!(id.size_kind, SubrecordSizeKind::Short(_))
        || !matches!(value.size_kind, SubrecordSizeKind::Short(4))
        || if kywd {
            !matches!(value.tag, FOURCC_CNAM | FOURCC_TNAM)
        } else {
            value.tag != FOURCC_FLTV
        }
    {
        return Err(InvalidLayout);
    }
    if let Some(extra) = fields.next() {
        let extra = extra.map_err(|_| InvalidLayout)?;
        if !kywd
            || value.tag != FOURCC_CNAM
            || extra.tag != FOURCC_TNAM
            || !matches!(extra.size_kind, SubrecordSizeKind::Short(4))
            || fields.next().is_some()
        {
            return Err(InvalidLayout);
        }
    }
    let old = id.data_span.slice(0, record).map_err(|_| InvalidLayout)?;
    if !old.strip_suffix(&[0]).is_some_and(valid_glob_edid) {
        return Err(InvalidSourceEdid);
    }
    let start = usize::try_from(id.data_span.checked_end().ok_or(SizeOverflow)?)
        .map_err(|_| SizeOverflow)?;
    Ok((
        &old[..old.len() - 1],
        record.get(start..).ok_or(InvalidLayout)?,
    ))
}

fn replace(
    record: &[u8],
    suffix: &[u8],
    replacement: &str,
    max_output_bytes: usize,
) -> Result<Vec<u8>, GlobEdidError> {
    if !valid_glob_edid(replacement.as_bytes()) {
        return Err(InvalidReplacement);
    }
    let fixed = HEADER + SUBRECORD_HEADER_SIZE as usize + 1 + suffix.len();
    let total = fixed.checked_add(replacement.len()).ok_or(SizeOverflow)?;
    let limit = max_output_bytes.min(fixed + MAX_GLOB_EDID_LEN);
    if total > limit {
        return Err(OutputLimit);
    }
    let data_size =
        u32::try_from(total.checked_sub(HEADER).ok_or(SizeOverflow)?).map_err(|_| SizeOverflow)?;
    let id_size = u16::try_from(replacement.len())
        .ok()
        .and_then(|n| n.checked_add(1))
        .ok_or(SizeOverflow)?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|_| AllocationFailed)?;
    if out.capacity() > limit {
        return Err(OutputLimit);
    }
    out.extend_from_slice(&record[..HEADER + 4]);
    out[4..8].copy_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&id_size.to_le_bytes());
    out.extend_from_slice(replacement.as_bytes());
    out.push(0);
    out.extend_from_slice(suffix);
    if out.len() != total {
        return Err(InvalidLayout);
    }
    Ok(out)
}
