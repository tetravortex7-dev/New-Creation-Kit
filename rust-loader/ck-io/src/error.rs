use std::fmt;

use ck_format::FormatError;
use ck_pal::{FileTimestamp, PalError, StorageLocality};

use crate::identity::SourceGeneration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaleReason {
    Truncated {
        recorded_len: u64,
        actual_len: u64,
    },
    Extended {
        recorded_len: u64,
        actual_len: u64,
    },
    ModifiedTimeChanged {
        recorded: FileTimestamp,
        actual: FileTimestamp,
    },
    ObjectIdentityChanged,
    PathTargetReplaced,
    PathMissing,
    #[cfg(target_os = "linux")]
    LinkCountChanged {
        recorded: u32,
        actual: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnprovenReason {
    NonExclusiveSharing,
    NotRegularDiskFile,
    NonLocalOrUnknownStorage { locality: StorageLocality },
    MultipleHardLinks { link_count: u32 },
    ReparsePointTarget,
    MissingStrongFileId,
    SyntheticOrCustomBackend,
    HandleReleased,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    OffsetOverflow {
        offset: u64,
        len: u64,
    },
    SizeConversionOverflow {
        value: u64,
    },
    OutOfBounds {
        offset: u64,
        len: u64,
        source_len: u64,
    },
    UnexpectedEof {
        offset: u64,
        expected: u64,
        read: u64,
        source_len: u64,
    },
    StaleSource {
        reason: StaleReason,
        generation: SourceGeneration,
    },
    ImmutabilityUnproven {
        reason: UnprovenReason,
        generation: SourceGeneration,
    },
    BudgetExceeded {
        requested: u64,
        limit: u64,
        offset: u64,
    },
    InvalidWindowCapacity {
        requested: u64,
    },
    AllocationFailed {
        requested: usize,
    },
    Cancelled {
        offset: u64,
        bytes_read: u64,
    },
    HandleClosed {
        generation: SourceGeneration,
    },
    Interrupted {
        offset: u64,
    },
    TooManyInterrupts {
        offset: u64,
        retries: u32,
    },
    BackendProtocolViolation {
        offset: u64,
        requested: u64,
        returned: u64,
    },
    GenerationExhausted,
    Pal(PalError),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OffsetOverflow { offset, len } => {
                write!(f, "offset overflow at {} + {}", offset, len)
            }
            Self::SizeConversionOverflow { value } => {
                write!(f, "size {} cannot be represented as usize", value)
            }
            Self::OutOfBounds {
                offset,
                len,
                source_len,
            } => {
                write!(
                    f,
                    "read range [{}..+{}) exceeds source length {}",
                    offset, len, source_len
                )
            }
            Self::UnexpectedEof {
                offset,
                expected,
                read,
                source_len,
            } => {
                write!(
                    f,
                    "unexpected EOF at offset {} (expected {}, read {}, recorded len {})",
                    offset, expected, read, source_len
                )
            }
            Self::StaleSource { reason, generation } => {
                write!(f, "stale source gen {}: {:?}", generation.raw(), reason)
            }
            Self::ImmutabilityUnproven { reason, generation } => {
                write!(
                    f,
                    "immutability unproven for source gen {}: {:?}",
                    generation.raw(),
                    reason
                )
            }
            Self::BudgetExceeded {
                requested,
                limit,
                offset,
            } => {
                write!(
                    f,
                    "budget exceeded at offset {}: requested {} > limit {}",
                    offset, requested, limit
                )
            }
            Self::InvalidWindowCapacity { requested } => {
                write!(f, "invalid window capacity {}", requested)
            }
            Self::AllocationFailed { requested } => {
                write!(f, "fallible allocation failed for {} bytes", requested)
            }
            Self::Cancelled { offset, bytes_read } => {
                write!(
                    f,
                    "operation cancelled at offset {} after {} bytes",
                    offset, bytes_read
                )
            }
            Self::HandleClosed { generation } => {
                write!(f, "source handle closed for gen {}", generation.raw())
            }
            Self::Interrupted { offset } => {
                write!(f, "interrupted read at offset {}", offset)
            }
            Self::TooManyInterrupts { offset, retries } => {
                write!(
                    f,
                    "too many interrupted reads ({}) at offset {}",
                    retries, offset
                )
            }
            Self::BackendProtocolViolation {
                offset,
                requested,
                returned,
            } => {
                write!(
                    f,
                    "backend returned {} bytes for {} requested at offset {}",
                    returned, requested, offset
                )
            }
            Self::GenerationExhausted => write!(f, "source generation counter exhausted"),
            Self::Pal(err) => write!(f, "platform error: {}", err),
        }
    }
}

impl std::error::Error for SourceError {}

impl From<PalError> for SourceError {
    fn from(value: PalError) -> Self {
        Self::Pal(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceWalkError {
    Source(SourceError),
    Format(FormatError),
}

impl fmt::Display for SourceWalkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(err) => write!(f, "source error: {}", err),
            Self::Format(err) => write!(f, "format error: {}", err),
        }
    }
}

impl std::error::Error for SourceWalkError {}

impl From<SourceError> for SourceWalkError {
    fn from(value: SourceError) -> Self {
        Self::Source(value)
    }
}

impl From<FormatError> for SourceWalkError {
    fn from(value: FormatError) -> Self {
        Self::Format(value)
    }
}
