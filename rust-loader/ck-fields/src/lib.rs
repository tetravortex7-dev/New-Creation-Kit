#![forbid(unsafe_code)]

pub mod binding;
mod counts;
mod decode_field;
mod dobj;
pub mod error;
pub mod extract;
pub use dobj::{DobjDnam, DobjEntry, DobjV131Fields};
mod single_glob_esp;
pub use single_glob_esp::{build_single_glob_esp, SingleGlobEsp, SingleGlobEspError};
mod glob_edid;
pub use glob_edid::{
    build_glob_v131_edid_candidate, build_kywd_v131_edid_candidate, build_misc_v131_edid_candidate,
    kywd_v131_edid, misc_v131_edid, GlobEdidError,
};
mod new_glob;
pub use new_glob::{
    build_glob_v131_candidate, build_glob_v131_group_candidate, GlobCandidate, GlobCandidateError,
    GlobGroupCandidate, MAX_GLOB_EDID_LEN,
};
mod gmst;
mod groups;
pub mod materialize;
pub mod prep;
pub mod reconstruct;
pub mod schema;
pub use gmst::{GmstData, GmstV131Fields};
mod fact;
pub use fact::{same_fact_layout, supported_internal_versions, unsupported_version_reason};
mod clas;
pub use clas::{
    ClasData, ClasPrps, ClasV131Fields, CLAS_DATA_BYTES, CLAS_PRPS_LEN_56, CLAS_PRPS_LEN_64,
    FOURCC_CLAS, FOURCC_DESC, FOURCC_FULL, FOURCC_PRPS,
};
mod flor;
pub use flor::{FlorRaw, FlorV131Fields, FOURCC_FLOR, FOURCC_PFIG};
mod sndr;
mod sndr_legacy;
pub use sndr::{SndrV131Fields, FOURCC_GNAM, FOURCC_LNAM, FOURCC_SNDR};
mod soun;
pub use soun::{SounV131Fields, FOURCC_SOUN};
mod addn;
pub use addn::{AddnV131Fields, FOURCC_ADDN};
mod txst;
pub use txst::{TxstV131Fields, FOURCC_TXST};
mod tree;
pub use tree::{TreeRaw, TreeV126Fields, FOURCC_PFPC, FOURCC_TREE};
mod debr;
mod model_data;
mod scol;
pub use debr::{
    DebrPair, DebrRaw, DebrV131Fields, DEBR_DATA_LEN_33, DEBR_DATA_LEN_40, DEBR_MODT_LEN_68,
    DEBR_MODT_LEN_80, FOURCC_DEBR, FOURCC_MODT,
};
pub use model_data::{
    GrasRaw, GrasV131Fields, ModelFields, MsttFields, MsttRaw, MsttV131Fields, FOURCC_GRAS,
    FOURCC_MSTT, MSTT_SUPPORTED_INTERNAL_VERSIONS,
};
pub use scol::{
    ScolFields, ScolPair, ScolRaw, ScolV131Fields, FOURCC_ONAM, FOURCC_SCOL,
    SCOL_SUPPORTED_INTERNAL_VERSIONS,
};
mod furn;
pub use furn::{
    furn_wbdt_width, FurnLegacyFields, FurnLegacyWbdt, FurnRaw, FurnV131Fields, FOURCC_FURN,
    FOURCC_MNAM, FOURCC_WBDT, FURN_SUPPORTED_INTERNAL_VERSIONS,
    FURN_WBDT1_LEGACY_INTERNAL_VERSIONS, FURN_WBDT2_BYTES, FURN_WBDT2_INTERNAL_VERSIONS,
    FURN_WBDT_BYTES,
};
mod cont;
pub use cont::{
    ContFields, ContRaw, ContV131Fields, CONT_SUPPORTED_INTERNAL_VERSIONS, FOURCC_CONT, FOURCC_QNAM,
};
mod acti;
pub use acti::{
    ActiFields, ActiRaw, ActiV131Fields, ACTI_SUPPORTED_INTERNAL_VERSIONS, FOURCC_ACTI, FOURCC_VNAM,
};
mod door;
pub use door::{
    DoorFields, DoorRaw, DOOR_SUPPORTED_INTERNAL_VERSIONS, FOURCC_ANAM, FOURCC_DOOR, FOURCC_FNAM,
    FOURCC_SNAM,
};
mod stat;
pub use stat::{
    stat_dnam_width, StatDnam, StatDnam8, StatLegacyDnam, StatLegacyFields, StatModl, StatObnd,
    StatRawBytes, StatV131Fields, FOURCC_MODL, FOURCC_STAT, STAT_DNAM16_LEGACY_INTERNAL_VERSIONS,
    STAT_DNAM8_BYTES, STAT_DNAM8_INTERNAL_VERSIONS, STAT_DNAM_BYTES, STAT_OBND_BYTES,
    STAT_SUPPORTED_INTERNAL_VERSIONS,
};
mod misc;
pub use misc::{
    MiscData, MiscFields, MiscObnd, MiscRawBytes, MiscV131Fields, FOURCC_MISC, MISC_DATA_BYTES,
    MISC_OBND_BYTES, MISC_SUPPORTED_INTERNAL_VERSIONS,
};
mod npc;
pub use npc::{
    NpcAcbs, NpcAidt, NpcData, NpcDnam, NpcFields, NpcObnd, NpcRawBytes, NpcV131Fields,
    FOURCC_ACBS, FOURCC_AIDT, FOURCC_NPC, FOURCC_OBND, NPC_ACBS_BYTES, NPC_AIDT_BYTES,
    NPC_DATA_BYTES, NPC_DNAM_BYTES, NPC_OBND_BYTES, NPC_SUPPORTED_INTERNAL_VERSIONS,
};
mod race;
pub use race::{
    RaceData, RaceV131Fields, FOURCC_BOD2, FOURCC_PNAM, FOURCC_RACE, FOURCC_UNAM,
    MAX_TYPED_RACE_BODY_BYTES, MAX_TYPED_RACE_SUBRECORDS, RACE_DATA_BYTES,
};
pub mod typed_inspect;
pub mod types;

#[cfg(test)]
mod acti_tests;
#[cfg(test)]
mod addn_tests;
#[cfg(test)]
mod clas_tests;
#[cfg(test)]
mod cont_tests;
#[cfg(test)]
mod debr_tests;
#[cfg(test)]
mod door_tests;
#[cfg(test)]
mod flor_tests;
#[cfg(test)]
mod furn_tests;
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
mod tree_tests;
#[cfg(test)]
mod txst_tests;
#[cfg(test)]
mod typed_inspect_tests;

pub use binding::{
    inspect_plugin_source, BoundPluginContext, PluginPrepBinding, PluginSourceSnapshot,
    TrustedPlanSnapshot,
};
pub use ck_format::{FOURCC_DATA, FOURCC_GRUP, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4, FOURCC_XXXX};
pub use error::{FieldError, FieldErrorKind, PrepFieldsError};
pub use extract::{extract_record_view, extract_record_view_with_limits};
pub use materialize::{
    materialize_record, MaterializeBudget, OpaqueRetention, DEFAULT_MAX_STRUCTURAL_BYTES,
};
pub use prep::{
    run_prep_fields, run_prep_fields_with_session, FieldStreamEvent, PrepFieldSummary,
    PrepFieldsStats,
};
pub use reconstruct::{reconstruct_body_from_owned, reconstruct_body_from_view};
pub use schema::{
    Cardinality, FieldKind, FieldRule, LocalizedTableKind, OrderConstraint, RecordSchema,
    SchemaCoverage, SchemaMatch, SchemaRegistry, SchemaRegistryBuilder, VersionSpec,
};
pub use typed_inspect::{
    inspect_typed_record_from_memory_source, inspect_typed_record_in_plugin,
    inspect_typed_record_view, is_supported_typed_record_type, AvifV131Fields, FactFields,
    FactV131Fields, GlobV131Fields, KywdV131Fields, TypedEditorId, TypedFieldFraming,
    TypedFieldOffset, TypedFloatBits, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRawU32, TypedRecordInspectOutput, TypedRecordKind, FOURCC_AVIF,
    FOURCC_CNAM, FOURCC_DNAM, FOURCC_DOBJ, FOURCC_FACT, FOURCC_FLTV, FOURCC_GLOB, FOURCC_GMST,
    FOURCC_KYWD, FOURCC_TNAM, MAX_TYPED_BODY_BYTES, MAX_TYPED_EDID_BYTES, MAX_TYPED_OPAQUE_FIELDS,
    MAX_TYPED_SUBRECORDS,
};
pub use types::{
    EditorIdOwned, EditorIdView, ExtractLimits, FieldEntryOwned, FieldEntryView, FieldPath,
    FieldPathSegment, FieldValueOwned, FieldValueView, FormIdFact, GroupFrame,
    LocalizedStringOwned, LocalizedStringView, OpaqueBlockReason, OpaqueFieldOwned,
    OpaqueFieldView, RecordBodyOwned, RecordBodyView, RecordFactsOwned, RecordFactsView,
    RecordFormIdFact, RemapSafety, SpanSpace, SubrecordFraming, DEFAULT_MAX_FIELDS_PER_RECORD,
    DEFAULT_MAX_FORM_REFS_PER_ARRAY, DEFAULT_MAX_FORM_REFS_PER_RECORD, DEFAULT_MAX_GROUP_DEPTH,
    MAX_FIELD_PATH_DEPTH,
};

pub const FOURCC_LCTN: ck_format::FourCc = ck_format::FourCc(*b"LCTN");
pub const FOURCC_EDID: ck_format::FourCc = ck_format::FourCc(*b"EDID");
pub const FALLOUT4_INTERNAL_VERSION: u16 = 131;
