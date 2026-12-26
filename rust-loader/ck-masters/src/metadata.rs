use ck_format::{
    parse_record_header, parse_tes4_header, ByteSpan, ErrorKind, FormatError, HedrFields, Limits,
    MasterData, RecordHeader, Tes4Header, FILE_FLAG_ESL, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED,
    FOURCC_TES4, KNOWN_TES4_FILE_FLAGS_MASK, RECORD_HEADER_SIZE, TES4_MIN_PAYLOAD_SIZE,
};

use crate::identity::RawMasterName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginHeaderFlags {
    pub raw: u32,
}

impl PluginHeaderFlags {
    pub const fn new(raw: u32) -> Self {
        Self { raw }
    }

    pub const fn is_esm(self) -> bool {
        (self.raw & FILE_FLAG_ESM) != 0
    }

    pub const fn is_localized(self) -> bool {
        (self.raw & FILE_FLAG_LOCALIZED) != 0
    }

    pub const fn is_esl(self) -> bool {
        (self.raw & FILE_FLAG_ESL) != 0
    }

    pub const fn is_hybrid_esm_esl(self) -> bool {
        self.is_esm() && self.is_esl()
    }

    pub const fn unknown_bits(self) -> u32 {
        self.raw & !KNOWN_TES4_FILE_FLAGS_MASK
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasterDataMeta {
    pub subrecord_index: usize,
    pub header_span: ByteSpan,
    pub data_span: ByteSpan,
    pub raw_short_len: u16,
    pub value: u64,
}

impl From<MasterData> for MasterDataMeta {
    fn from(src: MasterData) -> Self {
        Self {
            subrecord_index: src.subrecord_index,
            header_span: src.header_span,
            data_span: src.data_span,
            raw_short_len: src.raw_short_len,
            value: src.value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterRefMeta {
    pub mast_index: usize,
    pub subrecord_index: usize,
    pub header_span: ByteSpan,
    pub data_span: ByteSpan,
    pub raw_short_len: u16,
    pub raw_name: RawMasterName,
    pub data: Option<MasterDataMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMetadata {
    pub header: RecordHeader,
    pub hedr: HedrFields,
    pub hedr_span: ByteSpan,
    pub flags: PluginHeaderFlags,
    pub subrecord_count: usize,
    pub masters: Vec<MasterRefMeta>,
}

impl PluginMetadata {
    pub fn synthetic(flags: u32, hedr: HedrFields, raw_masters: &[(&[u8], Option<u64>)]) -> Self {
        let mut masters = Vec::with_capacity(raw_masters.len());
        let mut sub_index: usize = 1;
        let mut offset: u64 = RECORD_HEADER_SIZE + 18;

        for (mast_index, (raw_bytes, data_val)) in raw_masters.iter().enumerate() {
            let name_len = raw_bytes.len() as u64;
            let mast_header_span = ByteSpan::new(offset, 6);
            let mast_data_span = ByteSpan::new(offset + 6, name_len);
            let mast_sub_idx = sub_index;
            sub_index += 1;
            offset += 6 + name_len;

            let data = data_val.map(|value| {
                let data_header_span = ByteSpan::new(offset, 6);
                let data_data_span = ByteSpan::new(offset + 6, 8);
                let data_sub_idx = sub_index;
                sub_index += 1;
                offset += 14;
                MasterDataMeta {
                    subrecord_index: data_sub_idx,
                    header_span: data_header_span,
                    data_span: data_data_span,
                    raw_short_len: 8,
                    value,
                }
            });

            masters.push(MasterRefMeta {
                mast_index,
                subrecord_index: mast_sub_idx,
                header_span: mast_header_span,
                data_span: mast_data_span,
                raw_short_len: u16::try_from(raw_bytes.len()).unwrap_or(0),
                raw_name: RawMasterName::from_slice(raw_bytes),
                data,
            });
        }

        let data_size = u32::try_from(offset.saturating_sub(RECORD_HEADER_SIZE)).unwrap_or(0);
        let header = RecordHeader {
            record_type: FOURCC_TES4,
            data_size,
            flags,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        };

        Self {
            header,
            hedr,
            hedr_span: ByteSpan::new(RECORD_HEADER_SIZE + 6, 12),
            flags: PluginHeaderFlags::new(flags),
            subrecord_count: sub_index,
            masters,
        }
    }
}

pub fn extract_plugin_metadata_from_tes4(
    tes4: &Tes4Header,
    bytes: &[u8],
    base_offset: u64,
) -> Result<PluginMetadata, FormatError> {
    let mut masters = Vec::with_capacity(tes4.masters.len());
    for (mast_index, entry) in tes4.masters.iter().enumerate() {
        let name_slice = entry
            .data_span
            .slice(base_offset, bytes)
            .map_err(|e| e.with_record_seq(Some(0)))?;
        masters.push(MasterRefMeta {
            mast_index,
            subrecord_index: entry.subrecord_index,
            header_span: entry.header_span,
            data_span: entry.data_span,
            raw_short_len: entry.raw_short_len,
            raw_name: RawMasterName::from_slice(name_slice),
            data: entry.data.map(MasterDataMeta::from),
        });
    }

    Ok(PluginMetadata {
        header: tes4.header,
        hedr: tes4.hedr,
        hedr_span: tes4.hedr_span,
        flags: PluginHeaderFlags::new(tes4.header.flags),
        subrecord_count: tes4.subrecord_count,
        masters,
    })
}

pub fn extract_plugin_metadata_from_bytes(
    bytes: &[u8],
    limits: Limits,
) -> Result<PluginMetadata, FormatError> {
    if limits.max_total_records == 0 {
        return Err(FormatError::limit(ErrorKind::RecordCountExceeded, 0)
            .with_record_seq(Some(0))
            .with_counts(0, 1));
    }

    let header = parse_record_header(bytes, 0)?;
    if header.record_type != FOURCC_TES4 {
        return Err(FormatError::malformed(ErrorKind::InvalidTes4Header, 0));
    }
    if header.is_compressed() {
        return Err(
            FormatError::malformed(ErrorKind::CompressedTes4Header, 0).with_record_seq(Some(0))
        );
    }
    if header.data_size < TES4_MIN_PAYLOAD_SIZE {
        return Err(FormatError::malformed(ErrorKind::InvalidHedrSubrecord, 0)
            .with_record_seq(Some(0))
            .with_counts(TES4_MIN_PAYLOAD_SIZE as u64, header.data_size as u64));
    }

    let payload_len = header.data_size as u64;
    if payload_len > limits.max_single_record_bytes {
        return Err(FormatError::limit(ErrorKind::OversizedRecord, 0)
            .with_record_seq(Some(0))
            .with_counts(limits.max_single_record_bytes, payload_len));
    }
    if payload_len > limits.max_total_decoded_bytes {
        return Err(FormatError::limit(ErrorKind::TotalDecodedBytesExceeded, 0)
            .with_record_seq(Some(0))
            .with_counts(limits.max_total_decoded_bytes, payload_len));
    }

    let record_end = RECORD_HEADER_SIZE
        .checked_add(payload_len)
        .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, 0))?;
    let total_len = bytes.len() as u64;
    if record_end > total_len {
        return Err(FormatError::malformed(ErrorKind::TruncatedPayload, 0)
            .with_record_seq(Some(0))
            .with_counts(payload_len, total_len.saturating_sub(RECORD_HEADER_SIZE)));
    }

    let start_idx = RECORD_HEADER_SIZE as usize;
    let end_idx = usize::try_from(record_end)
        .map_err(|_| FormatError::malformed(ErrorKind::IndexOutOfRange, 0))?;
    let payload = &bytes[start_idx..end_idx];

    let tes4 = parse_tes4_header(header, payload, 0)?;
    extract_plugin_metadata_from_tes4(&tes4, &bytes[..end_idx], 0)
}
