use crate::command::Error;
use crate::inspector::{RecordFlagsDetail, UsageEvidenceStatus};
use crate::read_model::{FormTypeSummary, SharedName};
use crate::types::DocumentRevision;
use ck_fields::{
    ActiV131Fields, AddnV131Fields, AvifV131Fields, ClasV131Fields, ContV131Fields, DebrV131Fields,
    DobjV131Fields, DoorFields, FactV131Fields, FlorV131Fields, FurnLegacyFields, FurnV131Fields,
    GlobV131Fields, GmstV131Fields, GrasV131Fields, KywdV131Fields, MiscFields, MiscV131Fields,
    MsttFields, MsttV131Fields, NpcFields, NpcV131Fields, RaceV131Fields, ScolV131Fields,
    SounV131Fields, StatLegacyFields, StatV131Fields, TreeV126Fields, TxstV131Fields,
    TypedInspectError, TypedInspectErrorKind, TypedOpaqueField,
};
use ck_format::FourCc;
use ck_keys::FormNamespaceClass;
use ck_store::{FormHandle, VersionHandle, VersionParseState, VersionRecord, WinnerOutcome};
use ck_validate::Scope;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedRecordErrorKind {
    UnsupportedSounLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedAddnLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedTxstLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedTreeLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedDebrLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedFlorLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedMsttLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedScolLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedGrasLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedFurnLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedContLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedActiLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedDoorLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedStatLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedMiscLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedNpcLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedClasLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedFactLayout {
        internal_version: u16,
        tag: FourCc,
        missing: bool,
    },
    SourceBindingMismatch,
    DecodeFailed {
        offset: u64,
    },
    MalformedSubrecordFraming {
        offset: u64,
    },
    DuplicateField {
        tag: FourCc,
        subrecord_index: usize,
        offset: u64,
    },
    WrongFieldWidth {
        tag: FourCc,
        subrecord_index: usize,
        expected: u64,
        actual: u64,
        offset: u64,
    },
    SubrecordCountLimitExceeded {
        limit: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedRecordError {
    pub record_type: FourCc,
    pub internal_version: u16,
    pub plugin: SharedName,
    pub record_seq: u64,
    pub header_offset: u64,
    pub kind: TypedRecordErrorKind,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedInspectionCoverage {
    PartialObservedFraming,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedInspectionUnavailable {
    Inactive {
        winner: WinnerOutcome,
        reason: &'static str,
    },
    Blocked {
        reason: &'static str,
    },
    UnsupportedRecordType {
        record_type: FourCc,
        internal_version: u16,
        reason: &'static str,
    },
    UnsupportedInternalVersion {
        record_type: FourCc,
        internal_version: u16,
        supported_version: u16,
        supported_versions: &'static [u16],
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedInspectionPayload {
    SounV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: SounV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    SounLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: SounV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    AddnV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: AddnV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    AddnLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: AddnV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    TxstV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: TxstV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    TxstLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: TxstV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    TreeV126 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: TreeV126Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    DebrV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: DebrV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FlorV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: FlorV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    MsttV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: MsttV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    MsttLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: MsttFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ScolV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ScolV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ScolLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ck_fields::ScolFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    GrasV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: GrasV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FurnV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: FurnV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FurnLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: FurnLegacyFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ContV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ContV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ContLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ck_fields::ContFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ActiV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ActiV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ActiLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ck_fields::ActiFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    DoorV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: DoorFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    DoorLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: DoorFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    StatV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: StatV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    StatLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: StatLegacyFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    MiscV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: MiscV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    MiscLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: MiscFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    NpcV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: NpcV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    NpcLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: NpcFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ClasV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ClasV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    RaceV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: RaceV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    DobjV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: DobjV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    GmstV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: GmstV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    GlobV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: GlobV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FactV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: FactV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FactLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ck_fields::FactFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    AvifV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: AvifV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    KywdV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: KywdV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    Unavailable(TypedInspectionUnavailable),
}

#[derive(Debug, Clone)]
pub struct TypedFormInspector {
    pub revision: DocumentRevision,
    pub canonical_row: usize,
    pub handle: FormHandle,
    pub namespace: SharedName,
    pub namespace_class: FormNamespaceClass,
    pub local_id: u32,
    pub defining_plugin: Option<SharedName>,
    pub form_type: FormTypeSummary,
    pub scope: Scope,
    pub usage: UsageEvidenceStatus,
    pub winner: WinnerOutcome,
    pub winner_version: Option<VersionHandle>,
    pub winner_source_plugin: Option<SharedName>,
    pub winner_plugin_index: Option<usize>,
    pub winner_plugin_localized: Option<bool>,
    pub winner_raw_form_id: Option<u32>,
    pub winner_record_type: Option<FourCc>,
    pub winner_internal_version: Option<u16>,
    pub winner_flags: Option<RecordFlagsDetail>,
    pub winner_parse_state: Option<VersionParseState>,
    pub winner_is_compressed: Option<bool>,
    pub winner_record_seq: Option<u64>,
    pub winner_header_offset: Option<u64>,
    pub winner_payload_len: Option<u64>,
    pub total_versions: usize,
    pub read_only: bool,
    pub coverage: TypedInspectionCoverage,
    pub payload: TypedInspectionPayload,
    pub result_bytes: usize,
}

pub(super) fn map_typed_inspect_error(
    err: TypedInspectError,
    ver: &VersionRecord,
    plugin: SharedName,
) -> Error {
    match err.kind {
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => Error::ResultBudgetExceeded {
            requested_bytes: usize::try_from(requested_bytes).unwrap_or(usize::MAX),
            budget_bytes: usize::try_from(budget_bytes).unwrap_or(usize::MAX),
        },
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        other => {
            let kind = match other {
                TypedInspectErrorKind::UnsupportedSounLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedSounLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedAddnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedAddnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedTxstLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedTxstLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedTreeLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedTreeLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedDebrLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedDebrLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFlorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedFlorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedMsttLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedMsttLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedScolLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedScolLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedGrasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedGrasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFurnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedFurnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedActiLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedActiLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedDoorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedDoorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedStatLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedStatLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedMiscLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedMiscLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedNpcLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedNpcLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedClasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedClasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                } => TypedRecordErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                },
                TypedInspectErrorKind::SourceMismatch
                | TypedInspectErrorKind::UnsupportedRecordType { .. }
                | TypedInspectErrorKind::UnsupportedInternalVersion { .. } => {
                    TypedRecordErrorKind::SourceBindingMismatch
                }
                TypedInspectErrorKind::DecodeFailed { offset } => {
                    TypedRecordErrorKind::DecodeFailed { offset }
                }
                TypedInspectErrorKind::MalformedSubrecordFraming { offset } => {
                    TypedRecordErrorKind::MalformedSubrecordFraming { offset }
                }
                TypedInspectErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset,
                } => TypedRecordErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset,
                },
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual,
                    offset,
                } => TypedRecordErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual,
                    offset,
                },
                TypedInspectErrorKind::SubrecordCountLimitExceeded { limit } => {
                    TypedRecordErrorKind::SubrecordCountLimitExceeded { limit }
                }
                TypedInspectErrorKind::BodyBudgetExceeded { .. }
                | TypedInspectErrorKind::EdidBudgetExceeded { .. }
                | TypedInspectErrorKind::ResultBudgetExceeded { .. } => unreachable!(),
            };
            Error::MalformedRecord(TypedRecordError {
                record_type: ver.record_type(),
                internal_version: ver.raw_header.internal_version,
                plugin,
                record_seq: ver.record_seq,
                header_offset: ver.header_span.offset,
                kind,
                detail: err.detail,
            })
        }
    }
}
