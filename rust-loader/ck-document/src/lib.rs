#![forbid(unsafe_code)]

mod command;
mod document;
mod open;
mod profile;
mod types;

#[cfg(test)]
mod tests;

pub use ck_session::Phase;
pub use ck_store::FormHandle;
pub use ck_validate::Scope;
pub use command::{Command, CommandOutput, Error, UnsupportedFeature};
pub use document::Document;
pub use profile::{
    apply_stage_overrides, build_stage_limits, validate_batch, validate_max_generations,
    validate_session_budget, validate_workers, LoadProfile, FULL_COMPATIBLE_BATCH,
    FULL_COMPATIBLE_WORKERS, FULL_MAX_FORMS, FULL_REGISTRY_BYTES, FULL_SINGLE_GEN_SESSION_BUDGET,
    FULL_STRUCTURAL_BYTES, FULL_TWO_GEN_SESSION_BUDGET, MAX_EXPLICIT_GENERATIONS,
    MAX_EXPLICIT_SESSION_BUDGET, MIN_EXPLICIT_SESSION_BUDGET, STRICT_SESSION_BUDGET,
    STRICT_SOURCE_BUDGET,
};
pub use types::{
    CancelControl, CandidateDiagnostics, DocumentConfig, DocumentRevision, DocumentStatus,
    FormSummary, OpenReport, OpenRequest, PluginInput, PluginSource, PluginSummary, SaveAsReport,
    SaveAsRequest, SaveReopenReport, ScopeCounts, ValidationDiagnostic,
};
