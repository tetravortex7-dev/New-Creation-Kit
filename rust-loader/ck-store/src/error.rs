use std::fmt;

use ck_fields::{FieldError, PrepFieldsError};
use ck_format::FourCc;
use ck_io::SourceError;
use ck_keys::{KeyError, SessionGeneration, SessionInstanceId};
use ck_masters::PluginKey;
use ck_prep::Position;

use crate::handle::{SlotGeneration, StoreInstanceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleKind {
    Form,
    Version,
    Group,
    UnkeyedRecord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleError {
    StoreInstanceMismatch {
        kind: HandleKind,
        expected: StoreInstanceId,
        actual: StoreInstanceId,
    },
    SessionGenerationMismatch {
        kind: HandleKind,
        expected: SessionGeneration,
        actual: SessionGeneration,
    },
    InvalidGeneration {
        kind: HandleKind,
        slot_index: u32,
    },
    SlotOutOfRange {
        kind: HandleKind,
        slot_index: u32,
        slot_count: usize,
    },
    SlotVacant {
        kind: HandleKind,
        slot_index: u32,
    },
    SlotRetired {
        kind: HandleKind,
        slot_index: u32,
    },
    StaleGeneration {
        kind: HandleKind,
        slot_index: u32,
        expected: SlotGeneration,
        actual: SlotGeneration,
    },
}

impl fmt::Display for HandleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl std::error::Error for HandleError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryErrorKind {
    Handle(HandleError),
    Field(FieldError),
    Key(KeyError),
    Source(SourceError),
    SessionGenerationMismatch {
        expected: SessionGeneration,
        actual: SessionGeneration,
    },
    SessionIdentityMismatch {
        expected: SessionInstanceId,
        actual: SessionInstanceId,
    },
    PlanSnapshotMismatch {
        expected: u64,
        actual: u64,
    },
    PluginBindingMismatch {
        plugin: Option<PluginKey>,
        reason: &'static str,
    },
    SourceIdentityMismatch {
        plugin: PluginKey,
    },
    PluginOrderViolation {
        expected_min_plan_index: usize,
        actual_plan_index: usize,
    },
    PluginAlreadyIngested {
        plugin: PluginKey,
    },
    PluginAlreadyActive {
        active_plugin: PluginKey,
        requested_plugin: PluginKey,
    },
    NoActivePlugin,
    ActivePluginMismatch {
        expected: PluginKey,
        actual: PluginKey,
    },
    MissingTes4Record {
        plugin: PluginKey,
    },
    DuplicateTes4Record {
        plugin: PluginKey,
        record_seq: u64,
    },
    UnexpectedFileHeaderRecord {
        plugin: PluginKey,
        record_seq: u64,
        record_type: FourCc,
    },
    RecordSequenceNotMonotonic {
        plugin: PluginKey,
        previous: u64,
        actual: u64,
    },
    RecordSequenceGap {
        plugin: PluginKey,
        expected: u64,
        actual: u64,
    },
    EventSequenceMismatch {
        plugin: PluginKey,
        expected: u64,
        actual: u64,
    },
    RecordSpanMismatch {
        plugin: PluginKey,
        reason: &'static str,
    },
    FormIdFactMismatch {
        plugin: PluginKey,
        reason: &'static str,
    },
    IndexConflict {
        reason: &'static str,
    },
    InvalidEditorId {
        reason: &'static str,
    },
    IncompletePluginStream {
        plugin: PluginKey,
        consumed_bytes: u64,
        expected_bytes: u64,
    },
    GroupNestingMismatch {
        reason: &'static str,
    },
    GroupCloseMismatch {
        expected_group_id: Option<u64>,
        actual_group_id: u64,
    },
    UnclosedGroupsAtPluginEnd {
        plugin: PluginKey,
        remaining: usize,
    },
    ActivePluginNotFinished {
        plugin: PluginKey,
    },
    BuilderPoisoned,
    PluginLimitExceeded {
        count: usize,
        limit: usize,
    },
    FormLimitExceeded {
        count: usize,
        limit: usize,
    },
    VersionLimitExceeded {
        count: usize,
        limit: usize,
    },
    UnkeyedRecordLimitExceeded {
        count: usize,
        limit: usize,
    },
    GroupLimitExceeded {
        count: usize,
        limit: usize,
    },
    GroupDepthLimitExceeded {
        depth: usize,
        limit: usize,
    },
    VersionsPerFormLimitExceeded {
        count: usize,
        limit: usize,
    },
    EdidBudgetExceeded {
        requested: u64,
        limit: u64,
    },
    MemoryBudgetExceeded {
        requested: u64,
        limit: u64,
    },
    SlotIndexOverflow {
        kind: HandleKind,
    },
    OffsetOverflow,
    AllocationFailed {
        requested: usize,
    },
    InvalidConfiguration {
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryError {
    pub kind: RegistryErrorKind,
    pub position: Option<Position>,
    pub record_seq: Option<u64>,
    pub record_type: Option<FourCc>,
}

impl RegistryError {
    pub const fn new(kind: RegistryErrorKind) -> Self {
        Self {
            kind,
            position: None,
            record_seq: None,
            record_type: None,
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
}

impl fmt::Display for RegistryError {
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
        Ok(())
    }
}

impl std::error::Error for RegistryError {}

impl From<HandleError> for RegistryError {
    fn from(err: HandleError) -> Self {
        Self::new(RegistryErrorKind::Handle(err))
    }
}

impl From<FieldError> for RegistryError {
    fn from(err: FieldError) -> Self {
        let pos = err.position;
        let seq = err.record_seq;
        let ty = err.record_type;
        let mut out = Self::new(RegistryErrorKind::Field(err));
        out.position = pos;
        out.record_seq = seq;
        out.record_type = ty;
        out
    }
}

impl From<KeyError> for RegistryError {
    fn from(err: KeyError) -> Self {
        Self::new(RegistryErrorKind::Key(err))
    }
}

impl From<SourceError> for RegistryError {
    fn from(err: SourceError) -> Self {
        Self::new(RegistryErrorKind::Source(err))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PrepRegistryError {
    PrepFields(PrepFieldsError),
    Registry(RegistryError),
}

impl fmt::Display for PrepRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PrepFields(err) => write!(f, "prep-fields error: {}", err),
            Self::Registry(err) => write!(f, "registry error: {}", err),
        }
    }
}

impl std::error::Error for PrepRegistryError {}

impl From<PrepFieldsError> for PrepRegistryError {
    fn from(err: PrepFieldsError) -> Self {
        Self::PrepFields(err)
    }
}

impl From<RegistryError> for PrepRegistryError {
    fn from(err: RegistryError) -> Self {
        Self::Registry(err)
    }
}
