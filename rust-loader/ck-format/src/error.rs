use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_group_depth: u32,
    pub max_single_record_bytes: u64,
    pub max_total_records: u64,
    pub max_total_groups: u64,
    pub max_total_decoded_bytes: u64,
}

impl Limits {
    pub const fn load_lab_default() -> Self {
        Self {
            max_group_depth: 32,
            max_single_record_bytes: 16 * 1024 * 1024,
            max_total_records: 2_000_000,
            max_total_groups: 500_000,
            max_total_decoded_bytes: 2 * 1024 * 1024 * 1024,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::load_lab_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubrecordPolicy {
    Strict,
    AllowOpaque,
    Deferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCategory {
    Malformed,
    LimitExceeded,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    TruncatedHeader,
    InvalidTes4Header,
    CompressedTes4Header,
    DuplicateTes4Header,
    InvalidHedrSubrecord,
    InvalidMasterData,
    UnpairedMasterData,
    MalformedGroupSize,
    TruncatedGroup,
    GroupExceedsParent,
    UnclosedGroup,
    TruncatedPayload,
    RecordExceedsParent,
    CompressedHeaderTooSmall,
    OffsetOverflow,
    IndexOutOfRange,
    TruncatedSubrecordHeader,
    TruncatedSubrecordData,
    InvalidXxxxSize,
    DanglingXxxx,
    NestedXxxx,
    GroupDepthExceeded,
    GroupCountExceeded,
    RecordCountExceeded,
    OversizedRecord,
    TotalDecodedBytesExceeded,
    NonContiguousSpan,
    ReconstructedLengthMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupContext {
    pub group_id: u64,
    pub depth: u32,
    pub header_offset: u64,
    pub end_offset: u64,
    pub group_type: i32,
    pub label: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeedMoreBytes {
    pub offset: u64,
    pub min_bytes: u64,
    pub available: u64,
}

impl NeedMoreBytes {
    pub const fn missing(&self) -> u64 {
        self.min_bytes.saturating_sub(self.available)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    pub category: ErrorCategory,
    pub kind: ErrorKind,
    pub offset: u64,
    pub group: Option<GroupContext>,
    pub record_seq: Option<u64>,
    pub expected: Option<u64>,
    pub available: Option<u64>,
}

impl FormatError {
    pub const fn malformed(kind: ErrorKind, offset: u64) -> Self {
        Self {
            category: ErrorCategory::Malformed,
            kind,
            offset,
            group: None,
            record_seq: None,
            expected: None,
            available: None,
        }
    }

    pub const fn limit(kind: ErrorKind, offset: u64) -> Self {
        Self {
            category: ErrorCategory::LimitExceeded,
            kind,
            offset,
            group: None,
            record_seq: None,
            expected: None,
            available: None,
        }
    }

    pub const fn with_group(mut self, group: Option<GroupContext>) -> Self {
        self.group = group;
        self
    }

    pub const fn with_record_seq(mut self, seq: Option<u64>) -> Self {
        self.record_seq = seq;
        self
    }

    pub const fn with_counts(mut self, expected: u64, available: u64) -> Self {
        self.expected = Some(expected);
        self.available = Some(available);
        self
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?}::{:?} at offset {}",
            self.category, self.kind, self.offset
        )?;
        if let Some(seq) = self.record_seq {
            write!(f, " record_seq={}", seq)?;
        }
        if let Some(g) = self.group {
            write!(
                f,
                " group_id={} depth={} group_range={}..{} type={}",
                g.group_id, g.depth, g.header_offset, g.end_offset, g.group_type
            )?;
        }
        if let Some(exp) = self.expected {
            write!(f, " expected={}", exp)?;
        }
        if let Some(avail) = self.available {
            write!(f, " available={}", avail)?;
        }
        Ok(())
    }
}

impl std::error::Error for FormatError {}
