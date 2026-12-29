pub use super::flor::{FlorFieldDiffs, FlorVersionDiff};
pub use super::model_data::{GrasFieldDiffs, GrasVersionDiff};
pub use super::model_data::{MsttFieldDiffs, MsttVersionDiff};
use crate::inspector::{RecordFlagsDetail, UsageEvidenceStatus};
use crate::read_model::{FormTypeSummary, SharedName};
use crate::selection::FormSelection;
use crate::typed_inspector::TypedInspectionCoverage;
use crate::types::DocumentRevision;
use ck_fields::{
    ActiV131Fields, AvifV131Fields, ClasV131Fields, ContV131Fields, DobjV131Fields, DoorFields,
    FactV131Fields, FlorV131Fields, FurnLegacyFields, FurnV131Fields, GlobV131Fields,
    GmstV131Fields, GrasV131Fields, KywdV131Fields, MiscFields, MiscV131Fields, MsttV131Fields,
    NpcFields, NpcV131Fields, RaceV131Fields, StatLegacyFields, StatV131Fields, TypedOpaqueField,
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
pub struct GmstV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl GmstV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub fltv: TypedFieldDifference,
}

impl GlobV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.fltv.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
    pub mnam: TypedFieldDifference,
    pub wbdt: TypedFieldDifference,
}

impl FurnFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.pnam.is_different()
            || self.fnam.is_different()
            || self.mnam.is_different()
            || self.wbdt.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub qnam: TypedFieldDifference,
}

impl ContFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.data.is_different()
            || self.snam.is_different()
            || self.qnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub vnam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
}

impl ActiFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.pnam.is_different()
            || self.snam.is_different()
            || self.vnam.is_different()
            || self.fnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub anam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
}

impl DoorFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.snam.is_different()
            || self.anam.is_different()
            || self.fnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub dnam: TypedFieldDifference,
}

pub type StatV131FieldDiffs = StatFieldDiffs;

impl StatFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.dnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiscFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

pub type MiscV131FieldDiffs = MiscFieldDiffs;

impl MiscFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.obnd.is_different() || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpcFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub acbs: TypedFieldDifference,
    pub aidt: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub dnam: TypedFieldDifference,
}

pub type NpcV131FieldDiffs = NpcFieldDiffs;

impl NpcFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.acbs.is_different()
            || self.aidt.is_different()
            || self.data.is_different()
            || self.dnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClasV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub full: TypedFieldDifference,
    pub desc: TypedFieldDifference,
    pub prps: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl ClasV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.full.is_different()
            || self.desc.is_different()
            || self.prps.is_different()
            || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub bod2: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub unam: TypedFieldDifference,
}

impl RaceV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.data.is_different()
            || self.bod2.is_different()
            || self.pnam.is_different()
            || self.unam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactFieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub crgr: TypedFieldDifference,
    pub vend: TypedFieldDifference,
    pub venc: TypedFieldDifference,
}

pub type FactV131FieldDiffs = FactFieldDiffs;
impl FactFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.data.is_different()
            || self.crgr.is_different()
            || self.vend.is_different()
            || self.venc.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvifV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub nam0: TypedFieldDifference,
    pub avfl: TypedFieldDifference,
    pub nam1: TypedFieldDifference,
}

impl AvifV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.nam0.is_different()
            || self.avfl.is_different()
            || self.nam1.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KywdV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub cnam: TypedFieldDifference,
    pub tnam: TypedFieldDifference,
}

impl KywdV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.cnam.is_different() || self.tnam.is_different()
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
    FlorV131(Box<FlorVersionDiff>),
    MsttV131(Box<MsttVersionDiff>),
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
