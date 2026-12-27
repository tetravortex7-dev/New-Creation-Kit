#![forbid(unsafe_code)]

pub mod error;
pub mod format_bridge;
pub mod identity;
pub mod source;
pub mod window;

pub use ck_pal::{
    sha256, DescriptorSnapshot, FileIdentity, FileTimestamp, PalError, PalErrorKind, ShareMode,
    StorageLocality,
};
pub use error::{SourceError, SourceWalkError, StaleReason, UnprovenReason};
pub use format_bridge::{
    reconstruct_source_bytes, walk_source, walk_source_for_publication, SourceReconstructStats,
};
pub use identity::{
    compare_snapshots, validate_path_against_identity, CancelToken, FileObjectIdentity,
    ImmutabilityGuarantee, ObjectIdentity, ReusePolicy, SnapshotCoherence, SourceGeneration,
    SourceGenerationCounter, SourceIdentity, SourceInstanceId,
};
pub use source::{
    concrete_memory_source, prepare_reusable_source, read_available_at, read_exact_at,
    snapshot_coherent_within_budget, snapshot_source_within_budget, validate_for_publication,
    ByteSource, FileSource, MemorySource, ReusableSource, MAX_CONSECUTIVE_INTERRUPTS,
    SNAPSHOT_CHUNK_BYTES,
};
pub use window::{BudgetLease, ReadWindow, WindowBudget, WindowBudgetTracker, WindowStats};
