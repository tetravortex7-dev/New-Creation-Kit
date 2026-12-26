#![forbid(unsafe_code)]

pub mod error;
pub mod header;
pub mod reconstruct;
pub mod subrecords;
pub mod types;
pub mod walker;

pub use error::{
    ErrorCategory, ErrorKind, FormatError, GroupContext, Limits, NeedMoreBytes, SubrecordPolicy,
};
pub use header::{
    parse_group_header, parse_raw_header, parse_record_header, parse_tes4_header, read_u16_le,
    read_u32_le, read_u64_le,
};
pub use reconstruct::{
    reconstruct_from_bytes, reconstruct_record_bytes, verify_roundtrip, Reconstructor,
    RoundtripReport,
};
pub use subrecords::{parse_subrecords, validate_subrecords, SubrecordIter};
pub use types::{
    BeginGroupEvent, ByteSpan, CompressedEnvelope, EndGroupEvent, FourCc, GroupHeader,
    GroupLabelKind, GroupType, HedrFields, MasterData, MasterEntry, RawHeader24, RecordEvent,
    RecordHeader, RecordPayload, RecordSemantics, StepOutcome, SubrecordSizeKind, SubrecordView,
    Tes4Header, UncompressedLayout, WalkEvent, WalkSummary,
};
pub use walker::{walk_plugin, PluginParser};

pub const RECORD_HEADER_SIZE: u64 = 24;
pub const GROUP_HEADER_SIZE: u64 = 24;
pub const SUBRECORD_HEADER_SIZE: u64 = 6;
pub const HEDR_DATA_SIZE: u16 = 12;
pub const TES4_MIN_PAYLOAD_SIZE: u32 = 18;
pub const XXXX_DATA_SIZE: u16 = 4;
pub const MASTER_DATA_SIZE: u64 = 8;

pub const RECORD_FLAG_COMPRESSED: u32 = 0x0004_0000;
pub const FILE_FLAG_ESM: u32 = 0x0000_0001;
pub const FILE_FLAG_LOCALIZED: u32 = 0x0000_0080;
pub const FILE_FLAG_ESL: u32 = 0x0000_0200;
pub const KNOWN_TES4_FILE_FLAGS_MASK: u32 = FILE_FLAG_ESM | FILE_FLAG_LOCALIZED | FILE_FLAG_ESL;

pub const FOURCC_TES4: FourCc = FourCc(*b"TES4");
pub const FOURCC_GRUP: FourCc = FourCc(*b"GRUP");
pub const FOURCC_HEDR: FourCc = FourCc(*b"HEDR");
pub const FOURCC_MAST: FourCc = FourCc(*b"MAST");
pub const FOURCC_DATA: FourCc = FourCc(*b"DATA");
pub const FOURCC_XXXX: FourCc = FourCc(*b"XXXX");
