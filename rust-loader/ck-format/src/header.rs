use crate::error::{ErrorKind, FormatError};
use crate::subrecords::SubrecordIter;
use crate::types::{
    FourCc, GroupHeader, HedrFields, MasterData, MasterEntry, RawHeader24, RecordHeader,
    SubrecordSizeKind, Tes4Header,
};
use crate::{
    FOURCC_DATA, FOURCC_GRUP, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4, HEDR_DATA_SIZE,
    MASTER_DATA_SIZE, RECORD_HEADER_SIZE, TES4_MIN_PAYLOAD_SIZE,
};

pub fn read_u16_le(bytes: &[u8], offset: u64) -> Result<u16, FormatError> {
    let arr: [u8; 2] = bytes
        .get(0..2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            FormatError::malformed(ErrorKind::TruncatedHeader, offset)
                .with_counts(2, bytes.len() as u64)
        })?;
    Ok(u16::from_le_bytes(arr))
}

pub fn read_u32_le(bytes: &[u8], offset: u64) -> Result<u32, FormatError> {
    let arr: [u8; 4] = bytes
        .get(0..4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            FormatError::malformed(ErrorKind::TruncatedHeader, offset)
                .with_counts(4, bytes.len() as u64)
        })?;
    Ok(u32::from_le_bytes(arr))
}

pub fn read_u64_le(bytes: &[u8], offset: u64) -> Result<u64, FormatError> {
    let arr: [u8; 8] = bytes
        .get(0..8)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            FormatError::malformed(ErrorKind::TruncatedHeader, offset)
                .with_counts(8, bytes.len() as u64)
        })?;
    Ok(u64::from_le_bytes(arr))
}

pub fn parse_raw_header(bytes: &[u8], offset: u64) -> Result<RawHeader24, FormatError> {
    if bytes.len() < RECORD_HEADER_SIZE as usize {
        return Err(FormatError::malformed(ErrorKind::TruncatedHeader, offset)
            .with_counts(RECORD_HEADER_SIZE, bytes.len() as u64));
    }
    let tag = FourCc([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let word2 = [bytes[8], bytes[9], bytes[10], bytes[11]];
    let word3 = [bytes[12], bytes[13], bytes[14], bytes[15]];
    let tail = [
        bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
    ];
    Ok(RawHeader24 {
        tag,
        size,
        word2,
        word3,
        tail,
    })
}

pub fn parse_record_header(bytes: &[u8], offset: u64) -> Result<RecordHeader, FormatError> {
    let raw = parse_raw_header(bytes, offset)?;
    Ok(raw.as_record_header())
}

pub fn parse_group_header(bytes: &[u8], offset: u64) -> Result<GroupHeader, FormatError> {
    let raw = parse_raw_header(bytes, offset)?;
    if raw.tag != FOURCC_GRUP {
        return Err(FormatError::malformed(
            ErrorKind::MalformedGroupSize,
            offset,
        ));
    }
    let group = raw.as_group_header();
    if (group.size as u64) < RECORD_HEADER_SIZE {
        return Err(
            FormatError::malformed(ErrorKind::MalformedGroupSize, offset)
                .with_counts(RECORD_HEADER_SIZE, group.size as u64),
        );
    }
    Ok(group)
}

pub fn parse_tes4_header(
    header: RecordHeader,
    payload: &[u8],
    record_offset: u64,
) -> Result<Tes4Header, FormatError> {
    if header.record_type != FOURCC_TES4 {
        return Err(FormatError::malformed(
            ErrorKind::InvalidTes4Header,
            record_offset,
        ));
    }
    if header.is_compressed() {
        return Err(
            FormatError::malformed(ErrorKind::CompressedTes4Header, record_offset)
                .with_record_seq(Some(0)),
        );
    }
    let payload_offset = record_offset
        .checked_add(RECORD_HEADER_SIZE)
        .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, record_offset))?;
    if header.data_size < TES4_MIN_PAYLOAD_SIZE {
        return Err(
            FormatError::malformed(ErrorKind::InvalidHedrSubrecord, record_offset)
                .with_record_seq(Some(0))
                .with_counts(TES4_MIN_PAYLOAD_SIZE as u64, header.data_size as u64),
        );
    }
    if payload.len() as u64 != header.data_size as u64 {
        return Err(
            FormatError::malformed(ErrorKind::TruncatedPayload, record_offset)
                .with_record_seq(Some(0))
                .with_counts(header.data_size as u64, payload.len() as u64),
        );
    }

    let mut iter = SubrecordIter::new(payload, payload_offset);
    let first = match iter.next() {
        Some(Ok(sub)) => sub,
        Some(Err(err)) => return Err(err.with_record_seq(Some(0))),
        None => {
            return Err(
                FormatError::malformed(ErrorKind::InvalidHedrSubrecord, payload_offset)
                    .with_record_seq(Some(0)),
            )
        }
    };

    if first.tag != FOURCC_HEDR
        || first.raw_short_len != HEDR_DATA_SIZE
        || !matches!(first.size_kind, SubrecordSizeKind::Short(HEDR_DATA_SIZE))
        || first.data_span.len != HEDR_DATA_SIZE as u64
    {
        return Err(FormatError::malformed(
            ErrorKind::InvalidHedrSubrecord,
            first.header_span.offset,
        )
        .with_record_seq(Some(0))
        .with_counts(HEDR_DATA_SIZE as u64, first.data_span.len));
    }

    let hedr_bytes = first
        .data_span
        .slice(payload_offset, payload)
        .map_err(|e| e.with_record_seq(Some(0)))?;
    let hedr = HedrFields {
        version_bits: read_u32_le(&hedr_bytes[0..4], first.data_span.offset)?,
        num_records: read_u32_le(&hedr_bytes[4..8], first.data_span.offset + 4)?,
        next_form_id: read_u32_le(&hedr_bytes[8..12], first.data_span.offset + 8)?,
    };

    let mut masters: Vec<MasterEntry> = Vec::new();
    let mut subrecord_count: usize = 1;
    let mut expecting_master_data = false;

    for next_res in iter {
        let sub = next_res.map_err(|e| e.with_record_seq(Some(0)))?;
        subrecord_count += 1;

        if sub.tag == FOURCC_MAST {
            masters.push(MasterEntry {
                subrecord_index: sub.index,
                header_span: sub.header_span,
                data_span: sub.data_span,
                raw_short_len: sub.raw_short_len,
                data: None,
            });
            expecting_master_data = true;
        } else if sub.tag == FOURCC_DATA {
            if !expecting_master_data {
                return Err(FormatError::malformed(
                    ErrorKind::UnpairedMasterData,
                    sub.header_span.offset,
                )
                .with_record_seq(Some(0)));
            }
            if sub.data_span.len != MASTER_DATA_SIZE {
                return Err(FormatError::malformed(
                    ErrorKind::InvalidMasterData,
                    sub.header_span.offset,
                )
                .with_record_seq(Some(0))
                .with_counts(MASTER_DATA_SIZE, sub.data_span.len));
            }
            let data_bytes = sub
                .data_span
                .slice(payload_offset, payload)
                .map_err(|e| e.with_record_seq(Some(0)))?;
            let value = read_u64_le(data_bytes, sub.data_span.offset)
                .map_err(|e| e.with_record_seq(Some(0)))?;
            if let Some(last_master) = masters.last_mut() {
                last_master.data = Some(MasterData {
                    subrecord_index: sub.index,
                    header_span: sub.header_span,
                    data_span: sub.data_span,
                    raw_short_len: sub.raw_short_len,
                    value,
                });
            }
            expecting_master_data = false;
        } else {
            expecting_master_data = false;
        }
    }

    Ok(Tes4Header {
        header,
        hedr,
        hedr_span: first.data_span,
        masters,
        subrecord_count,
    })
}
