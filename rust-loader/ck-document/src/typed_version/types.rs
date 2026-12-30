pub use super::diffs::{
    ActiFieldDiffs, AvifV131FieldDiffs, ClasV131FieldDiffs, ContFieldDiffs, DoorFieldDiffs,
    FactFieldDiffs, FactV131FieldDiffs, FurnFieldDiffs, GlobV131FieldDiffs, GmstV131FieldDiffs,
    KywdV131FieldDiffs, MiscFieldDiffs, MiscV131FieldDiffs, NpcFieldDiffs, NpcV131FieldDiffs,
    RaceV131FieldDiffs, StatFieldDiffs, StatV131FieldDiffs,
};
pub use super::flor::{FlorFieldDiffs, FlorVersionDiff};
pub use super::model_data::{
    AddnFieldDiffs, AddnVersionDiff, DebrFieldDiffs, DebrVersionDiff, GrasFieldDiffs,
    GrasVersionDiff, ScolFieldDiffs, ScolVersionDiff, SndrFieldDiffs, SndrVersionDiff,
    SounFieldDiffs, SounVersionDiff, TreeFieldDiffs, TreeVersionDiff, TxstFieldDiffs,
    TxstVersionDiff,
};
pub use super::model_data::{MsttFieldDiffs, MsttVersionDiff};
use crate::inspector::{RecordFlagsDetail, UsageEvidenceStatus};
use crate::read_model::{FormTypeSummary, SharedName};
use crate::selection::FormSelection;
use crate::typed_inspector::TypedInspectionCoverage;
use crate::types::DocumentRevision;
use ck_fields::{
    ActiV131Fields, AddnV131Fields, AvifV131Fields, ClasV131Fields, ContV131Fields, DebrV131Fields,
    DobjV131Fields, DoorFields, FactV131Fields, FlorV131Fields, FurnLegacyFields, FurnV131Fields,
    GlobV131Fields, GmstV131Fields, GrasV131Fields, KywdV131Fields, MiscFields, MiscV131Fields,
    MsttFields, MsttV131Fields, NpcFields, NpcV131Fields, RaceV131Fields, ScolV131Fields,
    SndrV131Fields, SounV131Fields, StatLegacyFields, StatV131Fields, TreeV126Fields,
    TxstV131Fields, TypedOpaqueField,
};
use ck_format::FourCc;
use ck_keys::FormNamespaceClass;
use ck_store::{ContributionKind, FormHandle, VersionHandle, VersionParseState, WinnerOutcome};
use ck_validate::Scope;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedVersionProvenance {
    pub version_index: usize,
    pub handle: VersionHandle,
    pub plugin_name: SharedName,
    pub plugin_index: usize,
    pub load_order_index: u32,
    pub is_active_plugin: bool,
    pub plugin_localized: bool,
    pub is_winner: bool,
    pub is_tombstone: bool,
    pub contribution_kind: ContributionKind,
    pub raw_form_id: u32,
    pub record_type: FourCc,
    pub internal_version: u16,
    pub flags: RecordFlagsDetail,
    pub parse_state: VersionParseState,
    pub is_compressed: bool,
    pub record_seq: u64,
    pub header_offset: u64,
    pub payload_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionUnavailable {
    Blocked {
        reason: &'static str,
    },
    IgnoredVersion {
        reason: &'static str,
    },
    DeletedVersion {
        is_tombstone: bool,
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
pub enum TypedVersionPayload {
    SndrV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: SndrV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    SndrLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: SndrV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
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
    Unavailable(TypedVersionUnavailable),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedVersionSide {
    pub provenance: TypedVersionProvenance,
    pub coverage: TypedInspectionCoverage,
    pub payload: TypedVersionPayload,
}

#[derive(Debug, Clone)]
pub struct TypedVersionInspector {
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
    pub total_versions: usize,
    pub read_only: bool,
    pub version: TypedVersionSide,
    pub result_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedFieldDifference {
    BothAbsent,
    Same,
    DifferentValue,
    AddedOnRight,
    RemovedOnRight,
}

impl TypedFieldDifference {
    pub const fn is_equal(self) -> bool {
        matches!(self, Self::BothAbsent | Self::Same)
    }

    pub const fn is_different(self) -> bool {
        !self.is_equal()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedVersionMetadataDiffs {
    pub same_version_handle: bool,
    pub contributing_plugin: bool,
    pub record_type: bool,
    pub internal_version: bool,
    pub flags: bool,
    pub compression: bool,
    pub parse_state: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedVersionCompareCoverage {
    KnownFieldsOnly,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionCompareUnavailable {
    IncompatibleFactLayouts {
        left_version: u16,
        right_version: u16,
        reason: &'static str,
    },
    Blocked {
        reason: &'static str,
    },
    IncompatibleRecordTypes {
        left_type: FourCc,
        right_type: FourCc,
        reason: &'static str,
    },
    SideUnavailable {
        left_available: bool,
        right_available: bool,
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnVersionDiff {
    pub fields: FurnFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContVersionDiff {
    pub fields: ContFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiVersionDiff {
    pub fields: ActiFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionCompareOutcome {
    SndrV131(Box<SndrVersionDiff>),
    SndrLegacy(Box<SndrVersionDiff>),
    SounV131(Box<SounVersionDiff>),
    SounLegacy(Box<SounVersionDiff>),
    AddnV131(Box<AddnVersionDiff>),
    AddnLegacy(Box<AddnVersionDiff>),
    TxstV131(Box<TxstVersionDiff>),
    TxstLegacy(Box<TxstVersionDiff>),
    TreeV126(Box<TreeVersionDiff>),
    DebrV131(Box<DebrVersionDiff>),
    FlorV131(Box<FlorVersionDiff>),
    MsttV131(Box<MsttVersionDiff>),
    MsttLegacy(Box<MsttVersionDiff>),
    ScolV131(Box<ScolVersionDiff>),
    ScolLegacy(Box<ScolVersionDiff>),
    GrasV131(Box<GrasVersionDiff>),
    FurnV131(Box<FurnVersionDiff>),
    FurnLegacy(Box<FurnVersionDiff>),
    ContV131(Box<ContVersionDiff>),
    ContLegacy(Box<ContVersionDiff>),
    ActiV131(Box<ActiVersionDiff>),
    ActiLegacy(Box<ActiVersionDiff>),
    DoorV131 {
        fields: DoorFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    DoorLegacy {
        fields: DoorFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    StatV131 {
        fields: StatV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    StatLegacy {
        fields: StatFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    MiscV131 {
        fields: MiscV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    MiscLegacy {
        fields: MiscFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    NpcV131 {
        fields: NpcV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    NpcLegacy {
        fields: NpcFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    ClasV131 {
        fields: ClasV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    RaceV131 {
        fields: RaceV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    DobjV131 {
        dnam: TypedFieldDifference,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    GmstV131 {
        fields: GmstV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    GlobV131 {
        fields: GlobV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    FactV131 {
        fields: FactV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    FactLegacy {
        fields: FactFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    AvifV131 {
        fields: AvifV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    KywdV131 {
        fields: KywdV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    Unavailable(TypedVersionCompareUnavailable),
}

#[derive(Debug, Clone)]
pub struct TypedVersionComparison {
    pub revision: DocumentRevision,
    pub source: FormSelection,
    pub defining_plugin: Option<SharedName>,
    pub form_type: FormTypeSummary,
    pub scope: Scope,
    pub usage: UsageEvidenceStatus,
    pub winner: WinnerOutcome,
    pub total_versions: usize,
    pub read_only: bool,
    pub full_record_equality_claimed: bool,
    pub metadata_differences: TypedVersionMetadataDiffs,
    pub coverage: TypedVersionCompareCoverage,
    pub outcome: TypedVersionCompareOutcome,
    pub sides: [TypedVersionSide; 2],
    pub result_bytes: usize,
}
