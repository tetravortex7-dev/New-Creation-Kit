#![forbid(unsafe_code)]

pub mod binding;
mod counts;
mod decode_field;
pub mod error;
pub mod extract;
mod groups;
pub mod materialize;
pub mod prep;
pub mod reconstruct;
pub mod schema;
pub mod types;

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
