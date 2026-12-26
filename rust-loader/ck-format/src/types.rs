use std::fmt;

use crate::error::{ErrorKind, FormatError, NeedMoreBytes};
use crate::{
    FILE_FLAG_ESL, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, FOURCC_GRUP, KNOWN_TES4_FILE_FLAGS_MASK,
    RECORD_FLAG_COMPRESSED,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FourCc(pub [u8; 4]);

impl FourCc {
    pub const fn from_u32_le(value: u32) -> Self {
        Self(value.to_le_bytes())
    }

    pub const fn to_u32_le(self) -> u32 {
        u32::from_le_bytes(self.0)
    }

    pub const fn is_printable_ascii(self) -> bool {
        self.0[0] >= 0x20
            && self.0[0] <= 0x7E
            && self.0[1] >= 0x20
            && self.0[1] <= 0x7E
            && self.0[2] >= 0x20
            && self.0[2] <= 0x7E
            && self.0[3] >= 0x20
            && self.0[3] <= 0x7E
    }
}

impl fmt::Debug for FourCc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FourCc({:?} / 0x{:08X})",
            self.to_string(),
            self.to_u32_le()
        )
    }
}

impl fmt::Display for FourCc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in self.0 {
            if (0x20..=0x7E).contains(&b) {
                write!(f, "{}", b as char)?;
            } else {
                write!(f, ".")?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteSpan {
    pub offset: u64,
    pub len: u64,
}

impl ByteSpan {
    pub const fn new(offset: u64, len: u64) -> Self {
        Self { offset, len }
    }

    pub const fn checked_end(self) -> Option<u64> {
        self.offset.checked_add(self.len)
    }

    pub fn slice<'a>(self, window_start: u64, window: &'a [u8]) -> Result<&'a [u8], FormatError> {
        let span_end = self
            .checked_end()
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, self.offset))?;
        let window_len_u64 = u64::try_from(window.len())
            .map_err(|_| FormatError::malformed(ErrorKind::OffsetOverflow, window_start))?;
        let window_end = window_start
            .checked_add(window_len_u64)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, window_start))?;
        if self.offset < window_start || self.offset > window_end {
            return Err(FormatError::malformed(
                ErrorKind::IndexOutOfRange,
                self.offset,
            ));
        }
        if span_end > window_end {
            return Err(
                FormatError::malformed(ErrorKind::IndexOutOfRange, self.offset)
                    .with_counts(self.len, window_end - self.offset),
            );
        }
        let rel_start = self.offset - window_start;
        let rel_end = span_end - window_start;
        let start_idx = usize::try_from(rel_start)
            .map_err(|_| FormatError::malformed(ErrorKind::IndexOutOfRange, self.offset))?;
        let end_idx = usize::try_from(rel_end)
            .map_err(|_| FormatError::malformed(ErrorKind::IndexOutOfRange, self.offset))?;
        window.get(start_idx..end_idx).ok_or_else(|| {
            FormatError::malformed(ErrorKind::IndexOutOfRange, self.offset)
                .with_counts(self.len, window.len().saturating_sub(start_idx) as u64)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawHeader24 {
    pub tag: FourCc,
    pub size: u32,
    pub word2: [u8; 4],
    pub word3: [u8; 4],
    pub tail: [u8; 8],
}

impl RawHeader24 {
    pub const fn flags_le(&self) -> u32 {
        u32::from_le_bytes(self.word2)
    }

    pub const fn form_id_le(&self) -> u32 {
        u32::from_le_bytes(self.word3)
    }

    pub const fn group_type_le(&self) -> i32 {
        i32::from_le_bytes(self.word3)
    }

    pub const fn as_record_header(&self) -> RecordHeader {
        RecordHeader {
            record_type: self.tag,
            data_size: self.size,
            flags: u32::from_le_bytes(self.word2),
            form_id: u32::from_le_bytes(self.word3),
            timestamp: u16::from_le_bytes([self.tail[0], self.tail[1]]),
            version_control_info: u16::from_le_bytes([self.tail[2], self.tail[3]]),
            internal_version: u16::from_le_bytes([self.tail[4], self.tail[5]]),
            unknown: u16::from_le_bytes([self.tail[6], self.tail[7]]),
        }
    }

    pub const fn as_group_header(&self) -> GroupHeader {
        GroupHeader {
            size: self.size,
            label: self.word2,
            group_type_raw: i32::from_le_bytes(self.word3),
            tail: self.tail,
        }
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.tag.0);
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&self.word2);
        out.extend_from_slice(&self.word3);
        out.extend_from_slice(&self.tail);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordHeader {
    pub record_type: FourCc,
    pub data_size: u32,
    pub flags: u32,
    pub form_id: u32,
    pub timestamp: u16,
    pub version_control_info: u16,
    pub internal_version: u16,
    pub unknown: u16,
}

impl RecordHeader {
    pub const fn is_compressed(&self) -> bool {
        (self.flags & RECORD_FLAG_COMPRESSED) != 0
    }

    pub const fn unknown_tes4_flag_bits(&self) -> u32 {
        self.flags & !KNOWN_TES4_FILE_FLAGS_MASK
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.record_type.0);
        out.extend_from_slice(&self.data_size.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.form_id.to_le_bytes());
        out.extend_from_slice(&self.timestamp.to_le_bytes());
        out.extend_from_slice(&self.version_control_info.to_le_bytes());
        out.extend_from_slice(&self.internal_version.to_le_bytes());
        out.extend_from_slice(&self.unknown.to_le_bytes());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupType {
    Top,
    WorldChildren,
    InteriorCellBlock,
    InteriorCellSubBlock,
    ExteriorCellBlock,
    ExteriorCellSubBlock,
    CellChildren,
    TopicChildren,
    CellPersistentChildren,
    CellTemporaryChildren,
    CellVisibleDistantChildren,
    Unknown(i32),
}

impl GroupType {
    pub const fn from_raw(raw: i32) -> Self {
        match raw {
            0 => Self::Top,
            1 => Self::WorldChildren,
            2 => Self::InteriorCellBlock,
            3 => Self::InteriorCellSubBlock,
            4 => Self::ExteriorCellBlock,
            5 => Self::ExteriorCellSubBlock,
            6 => Self::CellChildren,
            7 => Self::TopicChildren,
            8 => Self::CellPersistentChildren,
            9 => Self::CellTemporaryChildren,
            10 => Self::CellVisibleDistantChildren,
            other => Self::Unknown(other),
        }
    }

    pub const fn to_raw(self) -> i32 {
        match self {
            Self::Top => 0,
            Self::WorldChildren => 1,
            Self::InteriorCellBlock => 2,
            Self::InteriorCellSubBlock => 3,
            Self::ExteriorCellBlock => 4,
            Self::ExteriorCellSubBlock => 5,
            Self::CellChildren => 6,
            Self::TopicChildren => 7,
            Self::CellPersistentChildren => 8,
            Self::CellTemporaryChildren => 9,
            Self::CellVisibleDistantChildren => 10,
            Self::Unknown(raw) => raw,
        }
    }

    pub const fn is_unknown(self) -> bool {
        matches!(self, Self::Unknown(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupLabelKind {
    RecordType(FourCc),
    ParentFormId(u32),
    BlockNumber(i32),
    SubBlockNumber(i32),
    GridCoord { y: i16, x: i16 },
    Opaque([u8; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupHeader {
    pub size: u32,
    pub label: [u8; 4],
    pub group_type_raw: i32,
    pub tail: [u8; 8],
}

impl GroupHeader {
    pub const fn group_type(&self) -> GroupType {
        GroupType::from_raw(self.group_type_raw)
    }

    pub const fn is_unknown_semantics(&self) -> bool {
        self.group_type().is_unknown()
    }

    pub const fn typed_label(&self) -> GroupLabelKind {
        match self.group_type() {
            GroupType::Top => GroupLabelKind::RecordType(FourCc(self.label)),
            GroupType::WorldChildren
            | GroupType::CellChildren
            | GroupType::TopicChildren
            | GroupType::CellPersistentChildren
            | GroupType::CellTemporaryChildren
            | GroupType::CellVisibleDistantChildren => {
                GroupLabelKind::ParentFormId(u32::from_le_bytes(self.label))
            }
            GroupType::InteriorCellBlock => {
                GroupLabelKind::BlockNumber(i32::from_le_bytes(self.label))
            }
            GroupType::InteriorCellSubBlock => {
                GroupLabelKind::SubBlockNumber(i32::from_le_bytes(self.label))
            }
            GroupType::ExteriorCellBlock | GroupType::ExteriorCellSubBlock => {
                GroupLabelKind::GridCoord {
                    y: i16::from_le_bytes([self.label[0], self.label[1]]),
                    x: i16::from_le_bytes([self.label[2], self.label[3]]),
                }
            }
            GroupType::Unknown(_) => GroupLabelKind::Opaque(self.label),
        }
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&FOURCC_GRUP.0);
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&self.label);
        out.extend_from_slice(&self.group_type_raw.to_le_bytes());
        out.extend_from_slice(&self.tail);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HedrFields {
    pub version_bits: u32,
    pub num_records: u32,
    pub next_form_id: u32,
}

impl HedrFields {
    pub const fn version_f32(&self) -> f32 {
        f32::from_bits(self.version_bits)
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.version_bits.to_le_bytes());
        out.extend_from_slice(&self.num_records.to_le_bytes());
        out.extend_from_slice(&self.next_form_id.to_le_bytes());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasterData {
    pub subrecord_index: usize,
    pub header_span: ByteSpan,
    pub data_span: ByteSpan,
    pub raw_short_len: u16,
    pub value: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasterEntry {
    pub subrecord_index: usize,
    pub header_span: ByteSpan,
    pub data_span: ByteSpan,
    pub raw_short_len: u16,
    pub data: Option<MasterData>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tes4Header {
    pub header: RecordHeader,
    pub hedr: HedrFields,
    pub hedr_span: ByteSpan,
    pub masters: Vec<MasterEntry>,
    pub subrecord_count: usize,
}

impl Tes4Header {
    pub const fn is_esm(&self) -> bool {
        (self.header.flags & FILE_FLAG_ESM) != 0
    }

    pub const fn is_localized(&self) -> bool {
        (self.header.flags & FILE_FLAG_LOCALIZED) != 0
    }

    pub const fn is_esl(&self) -> bool {
        (self.header.flags & FILE_FLAG_ESL) != 0
    }

    pub const fn unknown_flag_bits(&self) -> u32 {
        self.header.unknown_tes4_flag_bits()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubrecordSizeKind {
    Short(u16),
    Extended {
        marker_span: ByteSpan,
        extended_len: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubrecordView {
    pub index: usize,
    pub tag: FourCc,
    pub header_span: ByteSpan,
    pub data_span: ByteSpan,
    pub raw_short_len: u16,
    pub size_kind: SubrecordSizeKind,
}

impl SubrecordView {
    pub fn total_span(&self) -> Result<ByteSpan, FormatError> {
        let start = match self.size_kind {
            SubrecordSizeKind::Short(_) => self.header_span.offset,
            SubrecordSizeKind::Extended { marker_span, .. } => marker_span.offset,
        };
        let end = self.data_span.checked_end().ok_or_else(|| {
            FormatError::malformed(ErrorKind::OffsetOverflow, self.data_span.offset)
        })?;
        let len = end
            .checked_sub(start)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, start))?;
        Ok(ByteSpan::new(start, len))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressedEnvelope {
    pub declared_uncompressed_size: u32,
    pub stream_span: ByteSpan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UncompressedLayout {
    Subrecords { count: usize },
    Opaque,
    Unchecked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordSemantics {
    FileHeader,
    UnknownSchema,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordPayload {
    Uncompressed { layout: UncompressedLayout },
    Compressed(CompressedEnvelope),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeginGroupEvent {
    pub group_id: u64,
    pub parent_group_id: Option<u64>,
    pub depth: u32,
    pub header_span: ByteSpan,
    pub total_span: ByteSpan,
    pub header: GroupHeader,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndGroupEvent {
    pub group_id: u64,
    pub parent_group_id: Option<u64>,
    pub depth: u32,
    pub total_span: ByteSpan,
    pub header: GroupHeader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordEvent {
    pub seq: u64,
    pub parent_group_id: Option<u64>,
    pub depth: u32,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub header: RecordHeader,
    pub payload: RecordPayload,
    pub semantics: RecordSemantics,
    pub tes4: Option<Box<Tes4Header>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalkEvent {
    BeginGroup(BeginGroupEvent),
    Record(RecordEvent),
    EndGroup(EndGroupEvent),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepOutcome {
    Event(WalkEvent),
    NeedMoreBytes(NeedMoreBytes),
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkSummary {
    pub input_bytes: u64,
    pub record_count: u64,
    pub group_count: u64,
    pub compressed_record_count: u64,
    pub total_compressed_stream_bytes: u64,
    pub total_declared_decoded_bytes: u64,
    pub max_group_depth_seen: u32,
    pub unknown_group_type_count: u64,
    pub opaque_record_count: u64,
    pub tes4: Tes4Header,
}
