use std::fmt;

use ck_format::{FormatError, FourCc, RecordHeader};
use ck_io::{SourceError, SourceGeneration, SourceInstanceId, SourceWalkError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeErrorCategory {
    Malformed,
    LimitExceeded,
    Source,
    BindingMismatch,
    Cancelled,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeErrorKind {
    InvalidLimits {
        reason: &'static str,
    },
    EnvelopeMismatch {
        reason: &'static str,
    },
    HeaderMismatch {
        expected: RecordHeader,
        actual: RecordHeader,
    },
    EnvelopeOutOfBounds {
        span_offset: u64,
        span_len: u64,
        source_len: u64,
    },
    CompressedTes4NotAllowed,
    TruncatedCompressedPrefix {
        available: u64,
    },
    EmptyCompressedStream,
    PrefixLengthMismatch {
        envelope_declared: u32,
        raw_prefix: u32,
    },
    OriginalBytesNotHeld,
    SourceBindingMismatch {
        expected_generation: SourceGeneration,
        actual_generation: SourceGeneration,
        expected_instance: SourceInstanceId,
        actual_instance: SourceInstanceId,
    },
    SourceLengthMismatch {
        expected_len: u64,
        actual_len: u64,
    },
    OutputBudgetExceeded {
        requested: u64,
        limit: u64,
    },
    CompressedStreamBudgetExceeded {
        requested: u64,
        limit: u64,
    },
    SizeConversionOverflow {
        value: u64,
    },
    OffsetOverflow {
        offset: u64,
        len: u64,
    },
    AllocationFailed {
        requested: usize,
    },
    InvalidZlibHeader {
        cmf: u8,
        flg: u8,
    },
    PresetDictionaryNotSupported,
    TruncatedZlibStream {
        consumed: u64,
        total_stream_bytes: u64,
        produced: u64,
        expected: u64,
    },
    CorruptZlibStream {
        consumed: u64,
        produced: u64,
    },
    ChecksumMismatch {
        consumed: u64,
        produced: u64,
    },
    OutputSizeMismatch {
        expected: u64,
        produced: u64,
    },
    OutputSizeExceeded {
        expected: u64,
        produced_at_least: u64,
    },
    TrailingCompressedBytes {
        consumed: u64,
        total_stream_bytes: u64,
        trailing_bytes: u64,
    },
    SubrecordValidationFailed(FormatError),
    Cancelled {
        consumed: u64,
    },
    Source(SourceError),
    Format(FormatError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub category: DecodeErrorCategory,
    pub kind: DecodeErrorKind,
    pub record_seq: Option<u64>,
    pub record_type: Option<FourCc>,
    pub form_id: Option<u32>,
    pub offset: u64,
}

impl DecodeError {
    pub const fn new(category: DecodeErrorCategory, kind: DecodeErrorKind, offset: u64) -> Self {
        Self {
            category,
            kind,
            record_seq: None,
            record_type: None,
            form_id: None,
            offset,
        }
    }

    pub const fn with_record_context(
        mut self,
        record_seq: u64,
        record_type: FourCc,
        form_id: u32,
    ) -> Self {
        self.record_seq = Some(record_seq);
        self.record_type = Some(record_type);
        self.form_id = Some(form_id);
        self
    }

    pub fn from_source(err: SourceError, offset: u64) -> Self {
        let category = match &err {
            SourceError::Cancelled { .. } => DecodeErrorCategory::Cancelled,
            SourceError::BudgetExceeded { .. } | SourceError::AllocationFailed { .. } => {
                DecodeErrorCategory::LimitExceeded
            }
            _ => DecodeErrorCategory::Source,
        };
        Self::new(category, DecodeErrorKind::Source(err), offset)
    }

    pub fn from_format(err: FormatError) -> Self {
        let offset = err.offset;
        let record_seq = err.record_seq;
        let category = match err.category {
            ck_format::ErrorCategory::Malformed => DecodeErrorCategory::Malformed,
            ck_format::ErrorCategory::LimitExceeded => DecodeErrorCategory::LimitExceeded,
            ck_format::ErrorCategory::Unsupported => DecodeErrorCategory::Unsupported,
        };
        Self {
            category,
            kind: DecodeErrorKind::Format(err),
            record_seq,
            record_type: None,
            form_id: None,
            offset,
        }
    }

    pub fn from_walk_error(err: SourceWalkError) -> Self {
        match err {
            SourceWalkError::Source(s) => Self::from_source(s, 0),
            SourceWalkError::Format(f) => Self::from_format(f),
        }
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} at offset {}: {:?}",
            self.category, self.offset, self.kind
        )?;
        if let Some(seq) = self.record_seq {
            write!(f, " record_seq={}", seq)?;
        }
        if let Some(tag) = self.record_type {
            write!(f, " record_type={}", tag)?;
        }
        if let Some(fid) = self.form_id {
            write!(f, " form_id=0x{:08X}", fid)?;
        }
        Ok(())
    }
}

impl std::error::Error for DecodeError {}

impl From<SourceError> for DecodeError {
    fn from(value: SourceError) -> Self {
        Self::from_source(value, 0)
    }
}

impl From<FormatError> for DecodeError {
    fn from(value: FormatError) -> Self {
        Self::from_format(value)
    }
}

impl From<SourceWalkError> for DecodeError {
    fn from(value: SourceWalkError) -> Self {
        Self::from_walk_error(value)
    }
}
