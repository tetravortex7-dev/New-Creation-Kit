use std::fmt;

use ck_format::{FormatError, FourCc};
use ck_keys::KeyError;
use ck_masters::PluginKey;
use ck_prep::{Error as PrepError, Position};

use crate::types::FieldPath;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldErrorKind {
    InvalidSchema {
        reason: &'static str,
    },
    Format(FormatError),
    Key(KeyError),
    MissingDecodedRecordView,
    PluginBindingMismatch {
        expected: PluginKey,
        reason: &'static str,
    },
    UnexpectedTes4Record {
        record_seq: u64,
    },
    MissingTes4Record,
    GroupNestingMismatch {
        expected_parent: Option<u64>,
        actual_parent: Option<u64>,
        expected_depth: u32,
        actual_depth: u32,
    },
    GroupCloseMismatch {
        expected_group_id: Option<u64>,
        actual_group_id: u64,
    },
    UnclosedGroupsAtFileEnd {
        remaining: usize,
    },
    FileBindingCountMismatch {
        bindings: usize,
        sources: usize,
    },
    FieldPathDepthExceeded {
        max_depth: usize,
    },
    FieldLengthMismatch {
        expected: u64,
        actual: u64,
    },
    FieldAlignmentMismatch {
        element_size: u64,
        actual: u64,
    },
    FieldOrderViolation {
        reason: &'static str,
    },
    DuplicateFieldNotAllowed {
        max_occurrences: u32,
    },
    MissingRequiredField {
        tag: FourCc,
    },
    InvalidHedrFraming,
    OffsetOverflow,
    MaterializeBudgetExceeded {
        requested: u64,
        limit: u64,
    },
    AllocationFailed {
        requested: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub kind: FieldErrorKind,
    pub position: Option<Position>,
    pub record_seq: Option<u64>,
    pub record_type: Option<FourCc>,
    pub field_path: Option<FieldPath>,
    pub offset: Option<u64>,
}

impl FieldError {
    pub const fn new(kind: FieldErrorKind) -> Self {
        Self {
            kind,
            position: None,
            record_seq: None,
            record_type: None,
            field_path: None,
            offset: None,
        }
    }

    pub const fn with_position(mut self, position: Position) -> Self {
        self.position = Some(position);
        self
    }

    pub const fn with_record(mut self, seq: u64, record_type: FourCc) -> Self {
        self.record_seq = Some(seq);
        self.record_type = Some(record_type);
        self
    }

    pub const fn with_field(mut self, path: FieldPath, offset: u64) -> Self {
        self.field_path = Some(path);
        self.offset = Some(offset);
        self
    }

    pub const fn with_offset(mut self, offset: u64) -> Self {
        self.offset = Some(offset);
        self
    }
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(pos) = self.position {
            write!(f, " at file={} event={}", pos.file, pos.event)?;
        }
        if let Some(seq) = self.record_seq {
            write!(f, " record_seq={}", seq)?;
        }
        if let Some(ty) = self.record_type {
            write!(f, " record_type={}", ty)?;
        }
        if let Some(path) = self.field_path {
            write!(f, " field={}", path)?;
        }
        if let Some(off) = self.offset {
            write!(f, " offset={}", off)?;
        }
        Ok(())
    }
}

impl std::error::Error for FieldError {}

#[derive(Debug, PartialEq, Eq)]
pub enum PrepFieldsError {
    Prep(PrepError),
    Field(FieldError),
    ConsumerStopped { position: Position },
}

impl fmt::Display for PrepFieldsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prep(err) => write!(f, "prep error at {:?}: {:?}", err.position, err.failure),
            Self::Field(err) => write!(f, "field error: {}", err),
            Self::ConsumerStopped { position } => {
                write!(
                    f,
                    "consumer stopped at file={} event={}",
                    position.file, position.event
                )
            }
        }
    }
}

impl std::error::Error for PrepFieldsError {}
