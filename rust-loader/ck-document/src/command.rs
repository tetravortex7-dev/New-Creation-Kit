use crate::types::{
    CancelControl, CandidateDiagnostics, DocumentRevision, HistoryStepReport, OpenReport,
    OpenRequest, SaveAsReport, SaveAsRequest, SaveReopenReport,
};
use ck_session::Phase;
use ck_store::FormHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedFeature {
    ActiveMasterListRole,
    SaveInPlace,
    VersionControl,
    CompactFormIds,
    ConvertToLightMaster,
    NativePreferences,
}

#[derive(Debug)]
pub enum Error {
    GmstLookup(crate::GmstLookupError),
    Creation(ck_edit::CreateGlobError),
    GlobEdid(ck_edit::CreateGlobError),
    FlstEdit(ck_edit::FlstEditError),
    OwnForm(ck_edit::OwnFormError),
    NoDocument,
    StaleRevision,
    StaleCursor,
    CursorFilterMismatch,
    StaleHandle,
    FormNotFound,
    NoSelection,
    InvalidQuery(String),
    BatchReplayBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    ResultBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    MalformedRecord(crate::typed_inspector::TypedRecordError),
    UnsavedChanges,
    InvalidSelection(String),
    SourceBudgetExceeded {
        plugin: String,
        size: u64,
        remaining: u64,
    },
    SourceLoad {
        plugin: String,
        detail: String,
    },
    Cancelled {
        phase: Phase,
        diagnostics: CandidateDiagnostics,
    },
    OpenFailed {
        phase: Phase,
        detail: String,
        diagnostics: CandidateDiagnostics,
    },
    Edit(ck_edit::Error),
    Save(ck_save::Error),
    ReopenFailedAfterSave {
        saved: SaveAsReport,
        source: Box<Error>,
    },
    RevisionExhausted,
    Unsupported(UnsupportedFeature),
}

impl From<ck_edit::Error> for Error {
    fn from(error: ck_edit::Error) -> Self {
        Self::Edit(error)
    }
}

impl From<ck_save::Error> for Error {
    fn from(error: ck_save::Error) -> Self {
        Self::Save(error)
    }
}

#[derive(Debug, Clone)]
pub enum Command {
    Open {
        request: OpenRequest,
        cancel: CancelControl,
    },
    Reload {
        revision: DocumentRevision,
        request: OpenRequest,
        cancel: CancelControl,
    },
    Close {
        discard_unsaved: bool,
    },
    ReplaceListSlot {
        revision: DocumentRevision,
        form: FormHandle,
        index: usize,
        original_value_from: usize,
    },
    SwapListSlots {
        revision: DocumentRevision,
        form: FormHandle,
        index_a: usize,
        index_b: usize,
    },
    BatchCopyListSlots {
        revision: DocumentRevision,
        form: FormHandle,
        copies: ck_edit::SlotCopies,
    },
    BatchSetScalars {
        revision: DocumentRevision,
        entries: Vec<crate::ScalarEdit>,
    },
    SetGlobFltv {
        revision: DocumentRevision,
        form: FormHandle,
        bits: u32,
    },
    SetGmstData {
        revision: DocumentRevision,
        form: FormHandle,
        bits: u32,
    },
    SetFactData {
        revision: DocumentRevision,
        form: FormHandle,
        value: u32,
    },
    SetAvifScalar {
        revision: DocumentRevision,
        form: FormHandle,
        field: ck_edit::AvifField,
        value: u32,
    },
    SetKywdScalar {
        revision: DocumentRevision,
        form: FormHandle,
        field: ck_edit::KywdField,
        value: u32,
    },
    CopyCurrentListSlot {
        revision: DocumentRevision,
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    },
    MoveListSlot {
        revision: DocumentRevision,
        form: FormHandle,
        from_index: usize,
        to_index: usize,
    },
    RevertFormChanges {
        revision: DocumentRevision,
        form: FormHandle,
    },
    RevertAllChanges {
        revision: DocumentRevision,
    },
    Undo {
        revision: DocumentRevision,
    },
    Redo {
        revision: DocumentRevision,
    },
    UndoSteps {
        revision: DocumentRevision,
        steps: usize,
    },
    RedoSteps {
        revision: DocumentRevision,
        steps: usize,
    },
    CreateForm {
        revision: DocumentRevision,
    },
    DuplicateForm {
        revision: DocumentRevision,
        form: FormHandle,
    },
    DeleteForm {
        revision: DocumentRevision,
        form: FormHandle,
    },
    RemoveOverride {
        revision: DocumentRevision,
        form: FormHandle,
    },
    SaveAs {
        revision: DocumentRevision,
        request: SaveAsRequest,
    },
    SaveAsAndReopen {
        revision: DocumentRevision,
        request: SaveAsRequest,
        cancel: CancelControl,
    },
    Unsupported(UnsupportedFeature),
}

#[derive(Debug, Clone)]
pub enum CommandOutput {
    Opened(OpenReport),
    Reloaded(OpenReport),
    Closed(DocumentRevision),
    Edited {
        revision: DocumentRevision,
        is_dirty: bool,
        change_count: usize,
    },
    BatchEdited {
        revision: DocumentRevision,
        changed_destinations: usize,
        change_count: usize,
        is_dirty: bool,
    },
    HistoryStepped(HistoryStepReport),
    Saved(SaveAsReport),
    SavedAndReopened(SaveReopenReport),
}
