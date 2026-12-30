use std::fmt;

use ck_format::FourCc;

use crate::{
    ClasV131Fields, MiscFields, MiscV131Fields, NpcFields, NpcV131Fields, RaceV131Fields,
    StatLegacyFields, StatV131Fields, TypedEditorId, TypedFloatBits, TypedOpaqueField, TypedRawU32,
    MAX_TYPED_BODY_BYTES, MAX_TYPED_EDID_BYTES, MAX_TYPED_OPAQUE_FIELDS, MAX_TYPED_SUBRECORDS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedInspectLimits {
    pub max_body_bytes: u64,
    pub max_edid_bytes: usize,
    pub max_subrecords: usize,
    pub max_opaque_fields: usize,
    pub max_result_bytes: usize,
}

impl TypedInspectLimits {
    pub const fn default_limits() -> Self {
        Self {
            max_body_bytes: MAX_TYPED_BODY_BYTES,
            max_edid_bytes: MAX_TYPED_EDID_BYTES,
            max_subrecords: MAX_TYPED_SUBRECORDS,
            max_opaque_fields: MAX_TYPED_OPAQUE_FIELDS,
            max_result_bytes: MAX_TYPED_BODY_BYTES as usize,
        }
    }
}

impl Default for TypedInspectLimits {
    fn default() -> Self {
        Self::default_limits()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedFieldOffset {
    SourceFile(u64),
    DecodedBody(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedFieldFraming {
    pub subrecord_index: usize,
    pub tag: FourCc,
    pub offset: TypedFieldOffset,
    pub data_len: u64,
    pub extended_size: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobV131Fields {
    pub edid: Option<TypedEditorId>,
    pub fltv: Option<TypedFloatBits>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactFields {
    pub edid: Option<TypedEditorId>,
    pub data: Option<TypedRawU32>,
    pub crgr: Option<TypedRawU32>,
    pub vend: Option<TypedRawU32>,
    pub venc: Option<TypedRawU32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvifV131Fields {
    pub edid: Option<TypedEditorId>,
    pub nam0: Option<TypedRawU32>,
    pub avfl: Option<TypedRawU32>,
    pub nam1: Option<TypedRawU32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KywdV131Fields {
    pub edid: Option<TypedEditorId>,
    pub cnam: Option<TypedRawU32>,
    pub tnam: Option<TypedRawU32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedRecordKind {
    SndrV131(crate::SndrV131Fields),
    SndrLegacy(crate::SndrV131Fields),
    SounV131(crate::SounV131Fields),
    SounLegacy(crate::SounV131Fields),
    AddnV131(crate::AddnV131Fields),
    AddnLegacy(crate::AddnV131Fields),
    TxstV131(crate::TxstV131Fields),
    TxstLegacy(crate::TxstV131Fields),
    TreeV126(crate::TreeV126Fields),
    DebrV131(crate::DebrV131Fields),
    FlorV131(crate::FlorV131Fields),
    MsttV131(crate::MsttV131Fields),
    MsttLegacy(crate::MsttFields),
    ScolV131(crate::ScolV131Fields),
    ScolLegacy(crate::ScolFields),
    GrasV131(crate::GrasV131Fields),
    FurnV131(crate::FurnV131Fields),
    FurnLegacy(crate::FurnLegacyFields),
    ContV131(crate::ContV131Fields),
    ContLegacy(crate::ContFields),
    ActiV131(crate::ActiV131Fields),
    ActiLegacy(crate::ActiFields),
    DoorV131(crate::DoorFields),
    DoorLegacy(crate::DoorFields),
    StatV131(StatV131Fields),
    StatLegacy(StatLegacyFields),
    MiscV131(MiscV131Fields),
    MiscLegacy(MiscFields),
    NpcV131(NpcV131Fields),
    NpcLegacy(NpcFields),
    ClasV131(ClasV131Fields),
    RaceV131(RaceV131Fields),
    FactV131(FactV131Fields),
    FactLegacy(FactFields),
    AvifV131(AvifV131Fields),
    DobjV131(crate::DobjV131Fields),
    GmstV131(crate::GmstV131Fields),
    GlobV131(GlobV131Fields),
    KywdV131(KywdV131Fields),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedRecordInspectOutput {
    pub record_type: FourCc,
    pub internal_version: u16,
    pub is_compressed: bool,
    pub decoded_body_bytes: u64,
    pub total_subrecords: usize,
    pub fields: TypedRecordKind,
    pub opaque_fields: Vec<TypedOpaqueField>,
    pub total_opaque_fields: usize,
    pub opaque_fields_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedInspectErrorKind {
    UnsupportedSndrLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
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
    UnsupportedRecordType {
        record_type: FourCc,
        internal_version: u16,
    },
    UnsupportedInternalVersion {
        record_type: FourCc,
        internal_version: u16,
        supported_version: u16,
        supported_versions: &'static [u16],
    },
    SourceMismatch,
    BodyBudgetExceeded {
        requested_bytes: u64,
        budget_bytes: u64,
    },
    EdidBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    ResultBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    SubrecordCountLimitExceeded {
        limit: usize,
    },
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedInspectError {
    pub kind: TypedInspectErrorKind,
    pub detail: String,
}

impl TypedInspectError {
    pub fn new(kind: TypedInspectErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for TypedInspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for TypedInspectError {}

pub type FactV131Fields = FactFields;
