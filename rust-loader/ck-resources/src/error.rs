use std::fmt;

use ck_io::{SourceError, SourceGeneration};

use crate::types::{
    CatalogInstanceId, ConfigVersion, FileEpoch, LanguageTag, PathPolicyVersion, TexturePolicy,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PathError {
    EmptyPath,
    InteriorNul { offset: usize },
    NonAsciiByte { byte: u8, offset: usize },
    ControlByte { byte: u8, offset: usize },
    DriveOrColonNotAllowed { offset: usize },
    LeadingSeparator,
    TrailingSeparator,
    EmptySegment { offset: usize },
    DotSegmentNotAllowed { offset: usize },
    ParentTraversalNotAllowed { offset: usize },
    PathTooLong { len: usize, max_len: usize },
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => write!(f, "empty resource path"),
            Self::InteriorNul { offset } => write!(f, "NUL byte at offset {}", offset),
            Self::NonAsciiByte { byte, offset } => {
                write!(f, "non-ASCII byte 0x{:02X} at offset {}", byte, offset)
            }
            Self::ControlByte { byte, offset } => {
                write!(f, "control byte 0x{:02X} at offset {}", byte, offset)
            }
            Self::DriveOrColonNotAllowed { offset } => {
                write!(
                    f,
                    "colon or drive specifier not allowed at offset {}",
                    offset
                )
            }
            Self::LeadingSeparator => write!(f, "leading path separator not allowed"),
            Self::TrailingSeparator => write!(f, "trailing path separator not allowed"),
            Self::EmptySegment { offset } => write!(f, "empty path segment at offset {}", offset),
            Self::DotSegmentNotAllowed { offset } => {
                write!(f, "dot path segment not allowed at offset {}", offset)
            }
            Self::ParentTraversalNotAllowed { offset } => {
                write!(
                    f,
                    "parent traversal segment not allowed at offset {}",
                    offset
                )
            }
            Self::PathTooLong { len, max_len } => {
                write!(f, "resource path length {} exceeds limit {}", len, max_len)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MalformedArchiveKind {
    TruncatedHeader {
        actual_len: u64,
    },
    InvalidMagic {
        found: [u8; 4],
    },
    EntryTableOverflow {
        file_count: u32,
    },
    EntryTableOutOfBounds {
        required_end: u64,
        source_len: u64,
    },
    NameTableOutOfBounds {
        offset: u64,
        source_len: u64,
    },
    NameTableOverlapsEntryTable {
        name_table_offset: u64,
        entry_table_end: u64,
    },
    TruncatedNameTable {
        entry_index: u32,
        offset: u64,
    },
    InvalidEntryPath {
        entry_index: u32,
        error: PathError,
    },
    EntryDataInsideEntryTable {
        entry_index: u32,
        data_offset: u64,
        entry_table_end: u64,
    },
    EntryDataOverflow {
        entry_index: u32,
        data_offset: u64,
        stored_len: u64,
    },
    EntryDataOutOfBounds {
        entry_index: u32,
        data_end: u64,
        source_len: u64,
    },
    EntryDataOverlapsNameTable {
        entry_index: u32,
        data_offset: u64,
        data_end: u64,
        name_table_offset: u64,
        name_table_end: u64,
    },
    EmptyCompressedStream {
        entry_index: u32,
    },
    InvalidZlibHeader {
        entry_index: u32,
        cmf: u8,
        flg: u8,
    },
    PresetDictionaryNotSupported {
        entry_index: u32,
    },
    TruncatedZlibStream {
        entry_index: u32,
        consumed: u64,
        expected_in: u64,
        produced: u64,
        expected_out: u64,
    },
    OutputSizeExceeded {
        entry_index: u32,
        expected: u64,
        produced_at_least: u64,
    },
    OutputSizeMismatch {
        entry_index: u32,
        expected: u64,
        produced: u64,
    },
    TrailingCompressedBytes {
        entry_index: u32,
        consumed: u64,
        total_stream_bytes: u64,
    },
    ZlibChecksumMismatch {
        entry_index: u32,
        consumed: u64,
        produced: u64,
    },
    CorruptZlibStream {
        entry_index: u32,
        consumed: u64,
        produced: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnsupportedFeatureKind {
    MissingNameTable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AmbiguityReason {
    UnknownNativeCkPrecedence,
    UnrankedSourceKinds,
    MultipleArchivesNotRanked,
    DuplicateEntryInSameArchive { archive_name: String },
    MultipleLooseCandidates,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidationReason {
    CatalogInstanceMismatch {
        recorded: CatalogInstanceId,
        current: CatalogInstanceId,
    },
    UnknownMutation {
        recorded_epoch: u64,
        current_epoch: u64,
    },
    CatalogEpochChanged {
        recorded: u64,
        current: u64,
    },
    FileEpochChanged {
        recorded: FileEpoch,
        current: FileEpoch,
    },
    ConfigVersionChanged {
        recorded: ConfigVersion,
        current: ConfigVersion,
    },
    LanguageChanged {
        recorded: LanguageTag,
        current: LanguageTag,
    },
    TexturePolicyChanged {
        recorded: TexturePolicy,
        current: TexturePolicy,
    },
    ArchiveListChanged {
        recorded_revision: u64,
        current_revision: u64,
    },
    PluginOrderChanged {
        recorded_revision: u64,
        current_revision: u64,
    },
    PrecedencePolicyChanged {
        recorded_revision: u64,
        current_revision: u64,
    },
    OpenLooseRootWinnerChanged,
    SourceIdentityChanged {
        recorded_generation: SourceGeneration,
        current_generation: Option<SourceGeneration>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceErrorKind {
    InvalidPath(PathError),
    PathPolicyMismatch {
        expected: PathPolicyVersion,
        actual: PathPolicyVersion,
    },
    InvalidLanguage {
        raw: String,
    },
    LanguageMismatch {
        requested: LanguageTag,
        active: LanguageTag,
    },
    UnsupportedArchiveVersion {
        archive_name: String,
        version: u32,
    },
    UnsupportedArchiveVariant {
        archive_name: String,
        format_tag: [u8; 4],
    },
    UnsupportedArchiveFeature {
        archive_name: String,
        feature: UnsupportedFeatureKind,
    },
    ArchiveIndexInvalidated {
        archive_name: String,
    },
    MalformedArchive {
        archive_name: String,
        offset: u64,
        kind: MalformedArchiveKind,
    },
    ArchiveLimitExceeded {
        archive_name: String,
        entries: u32,
        max_entries: u32,
    },
    BudgetExceeded {
        requested: u64,
        limit: u64,
    },
    AllocationFailed {
        requested: usize,
    },
    StaleResult {
        reason: InvalidationReason,
    },
    NegativeLookupNotReusable,
    RangeMismatch,
    ProvenanceMismatch,
    SourceNotFoundInCatalog,
    SourceIo(SourceError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceError {
    pub kind: ResourceErrorKind,
}

impl ResourceError {
    pub const fn new(kind: ResourceErrorKind) -> Self {
        Self { kind }
    }
}

impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)
    }
}

impl std::error::Error for ResourceError {}

impl From<SourceError> for ResourceError {
    fn from(value: SourceError) -> Self {
        Self::new(ResourceErrorKind::SourceIo(value))
    }
}

impl From<PathError> for ResourceError {
    fn from(value: PathError) -> Self {
        Self::new(ResourceErrorKind::InvalidPath(value))
    }
}
