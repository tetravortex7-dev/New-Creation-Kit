use ck_format::{GroupHeader, RecordHeader, GROUP_HEADER_SIZE, RECORD_HEADER_SIZE};
use ck_keys::{
    propose_fresh_form_key, CompleteFormOccupancy, FreshFormError, KeyError, RawFormContext,
    StableFormKey,
};

use crate::{BoundPluginContext, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID, FOURCC_FLTV, FOURCC_GLOB};

pub const MAX_GLOB_EDID_LEN: usize = 255;

#[derive(Debug, PartialEq, Eq)]
pub struct GlobCandidate {
    pub key: StableFormKey,
    pub bytes: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GlobCandidateError {
    UnsupportedPluginFlags(u32),
    InvalidEdid,
    NonFiniteFltv,
    Proposal(FreshFormError),
    Encode(KeyError),
    SizeOverflow,
    AllocationFailed,
}

pub(crate) fn valid_glob_edid(text: &[u8]) -> bool {
    (1..=MAX_GLOB_EDID_LEN).contains(&text.len())
        && text.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn build_glob_v131_candidate(
    context: BoundPluginContext<'_>,
    start: u32,
    occupancy: CompleteFormOccupancy<'_>,
    edid: &str,
    fltv: f32,
) -> Result<GlobCandidate, GlobCandidateError> {
    use GlobCandidateError::*;

    let flags = context.header_flags().raw;
    if flags != 0 {
        return Err(UnsupportedPluginFlags(flags));
    }
    if !valid_glob_edid(edid.as_bytes()) {
        return Err(InvalidEdid);
    }
    if !fltv.is_finite() {
        return Err(NonFiniteFltv);
    }
    let key = propose_fresh_form_key(
        context.resolver.session(),
        context.plugin_key(),
        start,
        occupancy,
    )
    .map_err(Proposal)?;
    let raw = context
        .resolver
        .encode_stable(
            &key,
            RawFormContext::record_definition(Some(FOURCC_GLOB), None),
        )
        .map_err(Encode)?;

    let edid_len = u16::try_from(edid.len())
        .ok()
        .and_then(|n| n.checked_add(1))
        .ok_or(SizeOverflow)?;
    let data_size = u32::from(edid_len) + 6 + 6 + 4;
    let total =
        usize::try_from(RECORD_HEADER_SIZE + u64::from(data_size)).map_err(|_| SizeOverflow)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(total)
        .map_err(|_| AllocationFailed)?;
    RecordHeader {
        record_type: FOURCC_GLOB,
        data_size,
        flags: 0,
        form_id: raw.raw(),
        timestamp: 0,
        version_control_info: 0,
        internal_version: FALLOUT4_INTERNAL_VERSION,
        unknown: 0,
    }
    .write_to(&mut bytes);
    bytes.extend_from_slice(&FOURCC_EDID.0);
    bytes.extend_from_slice(&edid_len.to_le_bytes());
    bytes.extend_from_slice(edid.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&FOURCC_FLTV.0);
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&fltv.to_le_bytes());
    Ok(GlobCandidate { key, bytes })
}

#[derive(Debug, PartialEq, Eq)]
pub struct GlobGroupCandidate {
    pub key: StableFormKey,
    pub bytes: Vec<u8>,
}

pub fn build_glob_v131_group_candidate(
    context: BoundPluginContext<'_>,
    start: u32,
    occupancy: CompleteFormOccupancy<'_>,
    edid: &str,
    fltv: f32,
) -> Result<GlobGroupCandidate, GlobCandidateError> {
    use GlobCandidateError::{AllocationFailed, SizeOverflow};

    let record = build_glob_v131_candidate(context, start, occupancy, edid, fltv)?;
    let total = usize::try_from(GROUP_HEADER_SIZE)
        .ok()
        .and_then(|header| header.checked_add(record.bytes.len()))
        .filter(|&size| size <= 320)
        .ok_or(SizeOverflow)?;
    let header = GroupHeader {
        size: u32::try_from(total).map_err(|_| SizeOverflow)?,
        label: FOURCC_GLOB.0,
        group_type_raw: 0,
        tail: [0; 8],
    };
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(total)
        .map_err(|_| AllocationFailed)?;
    header.write_to(&mut bytes);
    bytes.extend_from_slice(&record.bytes);
    Ok(GlobGroupCandidate {
        key: record.key,
        bytes,
    })
}
