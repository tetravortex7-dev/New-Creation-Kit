#![forbid(unsafe_code)]

pub mod builder;
pub mod error;
mod estimate;
mod finalize;
mod form_index;
mod groups;
pub mod handle;
mod index_ops;
mod ingest;
mod input;
pub mod limits;
pub mod pipeline;
pub mod policy;
pub mod registry;
mod resolve;
pub mod types;
mod version_chain;
pub use version_chain::VersionChain;

pub use builder::FormRegistryBuilder;
pub use error::{HandleError, HandleKind, PrepRegistryError, RegistryError, RegistryErrorKind};
pub use handle::{
    FormHandle, GroupHandle, HandleSlotState, PluginIdx, RawHandle, SlotGeneration, SlotTable,
    StoreInstanceId, UnkeyedRecordHandle, VersionHandle,
};
pub use limits::{
    FieldRetentionPolicy, MemoryAccounting, RegistryLimits, DEFAULT_MAX_EDID_BYTES_TOTAL,
    DEFAULT_MAX_FORMS, DEFAULT_MAX_GROUPS, DEFAULT_MAX_GROUP_DEPTH, DEFAULT_MAX_PLUGINS,
    DEFAULT_MAX_TOTAL_MEMORY_BYTES, DEFAULT_MAX_UNKEYED_RECORDS, DEFAULT_MAX_VERSIONS,
    DEFAULT_MAX_VERSIONS_PER_FORM,
};
pub use pipeline::{
    build_registry_from_prep, build_registry_from_prep_session, PrepRegistrySummary,
};
pub use policy::{
    AmbiguityReason, ConfirmedRuleTable, ConfirmedTypeRule, DeletedVersionPolicy,
    DuplicateInPluginPolicy, IgnoredVersionPolicy, InjectionPolicy, LayerOrderRule,
    StandaloneWinnerPolicy, TypeConflictPolicy, UnconfirmedWinnerReason, WinnerOutcome,
    WinnerPolicy, WinnerPolicyAuthority,
};
pub use registry::FormRegistry;
pub use types::{
    ChildGroupMergeStatus, ChildGroupOccurrence, ContributionKind, EdidLookupResult, EdidMatchMode,
    FormEntry, FormLayerSummary, FormTypeState, GroupChildItem, GroupNode, GroupParentRef,
    GroupParentResolution, ParentChildGroupsView, PluginIngestState, PluginRecord, ProvenEditorId,
    RawRecordFlags, RegistryStats, Tes4RecordSummary, UnkeyedRecord, VersionParseState,
    VersionRecord, KNOWN_INSPECTED_RECORD_FLAGS_MASK, RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED,
    RECORD_FLAG_INITIALLY_DISABLED, RECORD_FLAG_QUEST_OR_PERSISTENT,
};
