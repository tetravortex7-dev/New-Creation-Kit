#![forbid(unsafe_code)]

mod counts;
pub mod error;
pub mod extract;
pub mod materialize;
pub mod prep;
pub mod reconstruct;
pub mod schema;
pub mod types;

pub use ck_format::{FOURCC_DATA, FOURCC_GRUP, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4, FOURCC_XXXX};
pub use error::{FieldError, FieldErrorKind, PrepFieldsError};
pub use extract::{extract_record_view, RecordExtractContext};
pub use materialize::{materialize_record, MaterializeBudget, OpaqueRetention};
pub use prep::{
    run_prep_fields, run_prep_fields_with_session, FieldStreamEvent, PluginPrepBinding,
    PrepFieldSummary, PrepFieldsStats,
};
pub use reconstruct::{reconstruct_body_from_owned, reconstruct_body_from_view};
pub use schema::{
    Cardinality, FieldKind, FieldRule, LocalizedTableKind, OrderConstraint, RecordSchema,
    SchemaCoverage, SchemaMatch, SchemaRegistry, SchemaRegistryBuilder, VersionSpec,
};
pub use types::{
    EditorIdOwned, EditorIdView, FieldEntryOwned, FieldEntryView, FieldPath, FieldPathSegment,
    FieldValueOwned, FieldValueView, FormIdFact, GroupFrame, LocalizedStringOwned,
    LocalizedStringView, OpaqueBlockReason, OpaqueFieldOwned, OpaqueFieldView, RecordBodyOwned,
    RecordBodyView, RecordFactsOwned, RecordFactsView, RecordFormIdFact, RemapSafety, SpanSpace,
    SubrecordFraming, MAX_FIELD_PATH_DEPTH,
};

pub const FOURCC_LCTN: ck_format::FourCc = ck_format::FourCc(*b"LCTN");
pub const FOURCC_EDID: ck_format::FourCc = ck_format::FourCc(*b"EDID");
pub const FALLOUT4_INTERNAL_VERSION: u16 = 131;
