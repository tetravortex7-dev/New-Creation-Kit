#![forbid(unsafe_code)]

mod declared_esp;
pub use declared_esp::InitializedEsp;
mod own_form;
pub use ck_edit::{OwnFormError, OwnFormPlan};
pub use own_form::OwnFormReservation;
mod active_masters;
pub use active_masters::ActiveMasterList;
mod batch;
mod scalar;
mod typed_scalar;
pub use typed_scalar::{ScalarValue, TypedScalar, TypedScalarField};
#[cfg(test)]
mod scalar_tests;
#[cfg(test)]
mod typed_scalar_tests;
pub use ck_edit::{MAX_SCALAR_EDITS, SCALAR_HISTORY_BYTES, SCALAR_REPLAY_BYTES};
pub use scalar::{ScalarEdit, ScalarField, ScalarTarget};
#[cfg(test)]
mod acti_tests;
#[cfg(test)]
mod addn_tests;
#[cfg(test)]
mod avif_tests;
#[cfg(test)]
mod clas_tests;
#[cfg(test)]
mod cont_tests;
#[cfg(test)]
mod debr_tests;
#[cfg(test)]
mod dobj_tests;
#[cfg(test)]
mod door_tests;
#[cfg(test)]
mod fact_edit_tests;
#[cfg(test)]
mod fact_tests;
#[cfg(test)]
mod flor_tests;
#[cfg(test)]
mod furn_tests;
mod glob;
#[cfg(test)]
mod glob_tests;
mod gmst;
mod gmst_lookup;
#[cfg(test)]
mod gras_tests;
#[cfg(test)]
mod misc_tests;
#[cfg(test)]
mod mstt_tests;
#[cfg(test)]
mod npc_tests;
#[cfg(test)]
mod race_tests;
#[cfg(test)]
mod scol_tests;
#[cfg(test)]
mod sndr_tests;
#[cfg(test)]
mod soun_tests;
#[cfg(test)]
mod stat_tests;
#[cfg(test)]
mod test_sha256;
#[cfg(test)]
mod tree_tests;
#[cfg(test)]
mod txst_tests;
pub use gmst_lookup::*;
mod avif;
mod fact;
pub use ck_edit::FactChange;
#[cfg(test)]
mod gmst_string_tests;
#[cfg(test)]
mod gmst_tests;
mod kywd;
#[cfg(test)]
mod kywd_save_tests;
#[cfg(test)]
mod kywd_tests;
pub use ck_edit::{
    AvifChange, AvifField, GlobChange, GmstChange, GmstNumericKind, KywdChange, KywdField,
};
mod all_pending_changes;
#[cfg(test)]
mod all_pending_changes_tests;
mod catalog;
mod command;
mod creation;
mod flst_edit;
mod glob_copy;
#[cfg(test)]
mod register_c29;
pub use ck_edit::{FlstEditError, MAX_FLST_IMAGE_BYTES, MAX_FLST_SLOTS};
pub use flst_edit::FlstEditResult;
pub use glob_copy::{EdidChange, GlobCopy, GlobEdidChange, MiscValueChange};
mod document;
mod edit_history;
mod history;
mod incoming;
mod inspector;
mod open;
mod outgoing;
mod validation;
pub use all_pending_changes::{
    AllPendingChangesCursor, AllPendingChangesPage, AllPendingChangesQuery, PendingChange,
    PendingScope,
};
pub use validation::*;
mod pending_changes;
mod profile;
mod read_model;
mod selection;
mod typed_inspector;
mod typed_version;
mod types;
mod version_compare;

pub use batch::BATCH_REPLAY_BUDGET_BYTES;
pub use ck_edit::{SlotCopies, BATCH_HISTORY_SLOT_BYTES, MAX_BATCH_SLOT_COPIES};
pub use version_compare::*;

#[cfg(test)]
mod catalog_regression_tests;
#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod history_steps_regression_tests;
#[cfg(test)]
mod history_steps_tests;
#[cfg(test)]
mod incoming_regression_tests;
#[cfg(test)]
mod incoming_tests;
#[cfg(test)]
mod inspector_tests;
#[cfg(test)]
mod move_slot_regression_tests;
#[cfg(test)]
mod move_slot_tests;
#[cfg(test)]
mod outgoing_tests;
#[cfg(test)]
mod pending_changes_regression_tests;
#[cfg(test)]
mod pending_changes_tests;
#[cfg(test)]
mod redo_regression_tests;
#[cfg(test)]
mod redo_tests;
#[cfg(test)]
mod revert_all_regression_tests;
#[cfg(test)]
mod revert_all_tests;
#[cfg(test)]
mod revert_form_regression_tests;
#[cfg(test)]
mod revert_form_tests;
#[cfg(test)]
mod swap_slots_regression_tests;
#[cfg(test)]
mod swap_slots_tests;
#[cfg(test)]
mod tests;

pub use catalog::{
    ActiveWinnerKind, CatalogCursor, CatalogPage, CatalogQuery, CatalogRow, CatalogScopeFilter,
    CatalogSearch, EditorIdAvailability, EditorIdMatch, WinnerSummary, DEFAULT_CATALOG_PAGE_SIZE,
    MAX_CATALOG_CANDIDATES_PER_CALL, MAX_CATALOG_PAGE_SIZE, MAX_FILTER_INPUT_LEN,
};
pub use ck_edit::{
    move_group_history_entry_bytes, revert_all_group_history_entry_bytes,
    DEFAULT_GROUP_HISTORY_BUDGET_BYTES, MOVE_GROUP_HISTORY_SLOT_BYTES,
    REVERT_ALL_GROUP_HISTORY_SLOT_BYTES, SWAP_GROUP_HISTORY_ENTRY_BYTES,
};
pub use ck_fields::{
    furn_wbdt_width, stat_dnam_width, ActiFields, ActiRaw, ActiV131Fields, AddnV131Fields,
    AvifV131Fields, ClasData, ClasPrps, ClasV131Fields, ContFields, ContRaw, ContV131Fields,
    DebrPair, DebrRaw, DebrV131Fields, DobjDnam, DobjEntry, DobjV131Fields, DoorFields, DoorRaw,
    FactFields, FactV131Fields, FlorRaw, FlorV131Fields, FurnLegacyFields, FurnLegacyWbdt, FurnRaw,
    FurnV131Fields, GlobV131Fields, GmstData, GmstV131Fields, GrasRaw, GrasV131Fields,
    KywdV131Fields, MiscData, MiscFields, MiscObnd, MiscRawBytes, MiscV131Fields, MsttFields,
    MsttRaw, MsttV131Fields, NpcAcbs, NpcAidt, NpcData, NpcDnam, NpcFields, NpcObnd, NpcRawBytes,
    NpcV131Fields, RaceData, RaceV131Fields, ScolFields, ScolPair, ScolRaw, ScolV131Fields,
    SndrV131Fields, SounV131Fields, StatDnam, StatDnam8, StatLegacyDnam, StatLegacyFields,
    StatModl, StatObnd, StatRawBytes, StatV131Fields, TreeRaw, TreeV126Fields, TxstV131Fields,
    TypedEditorId, TypedFieldFraming, TypedFieldOffset, TypedFloatBits, TypedOpaqueField,
    TypedRawU32, ACTI_SUPPORTED_INTERNAL_VERSIONS, CLAS_DATA_BYTES, CLAS_PRPS_LEN_56,
    CLAS_PRPS_LEN_64, CONT_SUPPORTED_INTERNAL_VERSIONS, DEBR_DATA_LEN_33, DEBR_DATA_LEN_40,
    DEBR_MODT_LEN_68, DEBR_MODT_LEN_80, DOOR_SUPPORTED_INTERNAL_VERSIONS, FOURCC_ACTI, FOURCC_ADDN,
    FOURCC_ANAM, FOURCC_CONT, FOURCC_DEBR, FOURCC_DOOR, FOURCC_FLOR, FOURCC_FNAM, FOURCC_FURN,
    FOURCC_GNAM, FOURCC_GRAS, FOURCC_LNAM, FOURCC_MNAM, FOURCC_MODT, FOURCC_MSTT, FOURCC_ONAM,
    FOURCC_PFIG, FOURCC_PFPC, FOURCC_QNAM, FOURCC_SCOL, FOURCC_SNAM, FOURCC_SNDR, FOURCC_SOUN,
    FOURCC_TREE, FOURCC_TXST, FOURCC_VNAM, FOURCC_WBDT, FURN_SUPPORTED_INTERNAL_VERSIONS,
    FURN_WBDT1_LEGACY_INTERNAL_VERSIONS, FURN_WBDT2_BYTES, FURN_WBDT2_INTERNAL_VERSIONS,
    FURN_WBDT_BYTES, MAX_TYPED_BODY_BYTES, MAX_TYPED_EDID_BYTES, MAX_TYPED_OPAQUE_FIELDS,
    MAX_TYPED_RACE_BODY_BYTES, MAX_TYPED_RACE_SUBRECORDS, MAX_TYPED_SUBRECORDS, MISC_DATA_BYTES,
    MISC_OBND_BYTES, MISC_SUPPORTED_INTERNAL_VERSIONS, MSTT_SUPPORTED_INTERNAL_VERSIONS,
    NPC_ACBS_BYTES, NPC_AIDT_BYTES, NPC_DATA_BYTES, NPC_DNAM_BYTES, NPC_OBND_BYTES,
    NPC_SUPPORTED_INTERNAL_VERSIONS, RACE_DATA_BYTES, SCOL_SUPPORTED_INTERNAL_VERSIONS,
    STAT_DNAM16_LEGACY_INTERNAL_VERSIONS, STAT_DNAM8_BYTES, STAT_DNAM8_INTERNAL_VERSIONS,
    STAT_DNAM_BYTES, STAT_OBND_BYTES, STAT_SUPPORTED_INTERNAL_VERSIONS,
};
pub use ck_format::FourCc;
pub use ck_keys::FormNamespaceClass;
pub use ck_session::Phase;
pub use ck_store::{
    AmbiguityReason, ContributionKind, FormHandle, VersionHandle, VersionParseState, WinnerOutcome,
};
pub use ck_validate::Scope;
pub use command::{Command, CommandOutput, Error, UnsupportedFeature};
pub use document::Document;
pub use incoming::{
    IncomingCursor, IncomingQuery, IncomingReference, IncomingReferenceCoverage,
    IncomingReferencesPage, IncomingScanStatus, IncomingTargetSummary,
    DEFAULT_INCOMING_FORM_CANDIDATES, DEFAULT_INCOMING_PAGE_SIZE, DEFAULT_INCOMING_SLOTS_SCANNED,
    MAX_INCOMING_FORM_CANDIDATES_PER_CALL, MAX_INCOMING_PAGE_SIZE, MAX_INCOMING_SLOTS_PER_CALL,
};
pub use inspector::{
    FormCapabilities, FormInspector, InspectorProjection, ProjectedFormListPage, ProjectedListSlot,
    RecordFlagsDetail, SemanticActionStatus, SemanticUnsupportedReason, SlotRange,
    SlotTargetOrigin, UsageEvidenceStatus, VersionInspection, DEFAULT_INSPECTOR_SLOT_LIMIT,
    MAX_INSPECTOR_SLOT_LIMIT, MAX_INSPECTOR_VERSIONS,
};
pub use outgoing::{
    OutgoingCursor, OutgoingFilter, OutgoingQuery, OutgoingReference, OutgoingReferencesPage,
    OutgoingScanStatus, OutgoingSource, ReferenceOffset, MAX_OUTGOING_FIELDS_PER_CALL,
    MAX_OUTGOING_PAGE_SIZE,
};
pub use pending_changes::{
    PendingChangesCoverage, PendingChangesCursor, PendingChangesPage, PendingChangesQuery,
    PendingSlotChange, PendingTargetRef, DEFAULT_PENDING_CHANGES_PAGE_SIZE,
    MAX_PENDING_CHANGES_PAGE_SIZE,
};
pub use profile::{
    apply_stage_overrides, build_stage_limits, validate_batch, validate_max_generations,
    validate_session_budget, validate_workers, LoadProfile, FULL_COMPATIBLE_BATCH,
    FULL_COMPATIBLE_WORKERS, FULL_MAX_FORMS, FULL_REGISTRY_BYTES, FULL_SINGLE_GEN_SESSION_BUDGET,
    FULL_STRUCTURAL_BYTES, FULL_TWO_GEN_SESSION_BUDGET, MAX_EXPLICIT_GENERATIONS,
    MAX_EXPLICIT_SESSION_BUDGET, MIN_EXPLICIT_SESSION_BUDGET, STRICT_SESSION_BUDGET,
    STRICT_SOURCE_BUDGET,
};
pub use read_model::{
    FormTypeSummary, ProvenEditorIdStatus, SharedName, MAX_CONFLICTING_TYPES_SHOWN,
    MAX_RESULT_ALLOCATION_BYTES,
};
pub use selection::FormSelection;
pub use typed_inspector::{
    TypedFormInspector, TypedInspectionCoverage, TypedInspectionPayload,
    TypedInspectionUnavailable, TypedRecordError, TypedRecordErrorKind,
};
pub use typed_version::{
    ActiFieldDiffs, ActiVersionDiff, AddnFieldDiffs, AddnVersionDiff, AvifV131FieldDiffs,
    ClasV131FieldDiffs, ContFieldDiffs, ContVersionDiff, DebrFieldDiffs, DebrVersionDiff,
    DoorFieldDiffs, FactFieldDiffs, FactV131FieldDiffs, FlorFieldDiffs, FlorVersionDiff,
    FurnFieldDiffs, FurnVersionDiff, GlobV131FieldDiffs, GmstV131FieldDiffs, GrasFieldDiffs,
    GrasVersionDiff, KywdV131FieldDiffs, MiscFieldDiffs, MiscV131FieldDiffs, MsttFieldDiffs,
    MsttVersionDiff, NpcFieldDiffs, NpcV131FieldDiffs, RaceV131FieldDiffs, ScolFieldDiffs,
    ScolVersionDiff, SndrFieldDiffs, SndrVersionDiff, SounFieldDiffs, SounVersionDiff,
    StatFieldDiffs, StatV131FieldDiffs, TreeFieldDiffs, TreeVersionDiff, TxstFieldDiffs,
    TxstVersionDiff, TypedFieldDifference, TypedVersionCompareCoverage, TypedVersionCompareOutcome,
    TypedVersionCompareUnavailable, TypedVersionComparison, TypedVersionInspector,
    TypedVersionMetadataDiffs, TypedVersionPayload, TypedVersionProvenance, TypedVersionSide,
    TypedVersionUnavailable,
};
pub use types::{
    CancelControl, CandidateDiagnostics, DocumentConfig, DocumentRevision, DocumentStatus,
    FormSummary, HistoryStepReport, OpenReport, OpenRequest, PluginInput, PluginSource,
    PluginSummary, SaveAsReport, SaveAsRequest, SaveReopenReport, ScopeCounts,
    ValidationDiagnostic,
};

#[cfg(test)]
mod copy_current_slot_tests;

#[cfg(test)]
mod version_compare_tests;

#[cfg(test)]
mod batch_tests;

#[cfg(test)]
mod typed_inspector_regression_tests;
#[cfg(test)]
mod typed_inspector_tests;
#[cfg(test)]
mod typed_version_regression_tests;
#[cfg(test)]
mod typed_version_tests;
