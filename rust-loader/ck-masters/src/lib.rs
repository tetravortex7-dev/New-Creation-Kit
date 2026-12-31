#![forbid(unsafe_code)]

pub mod catalog;
pub mod closure;
pub mod empty_esp;
pub mod error;
pub mod identity;
pub mod metadata;
pub mod order;
pub mod plan;
pub mod policy;

pub use catalog::{CatalogCandidate, CatalogLookup, CatalogPlugin, CatalogPluginId, PluginCatalog};
pub use error::{MasterError, MasterErrorKind};
pub use identity::{
    parse_master_key, parse_plugin_key, NameError, NamePolicyVersion, PluginExtension, PluginKey,
    RawMasterName, SourceRevision,
};
pub use metadata::{
    extract_plugin_metadata_from_bytes, extract_plugin_metadata_from_tes4, MasterDataMeta,
    MasterRefMeta, PluginHeaderFlags, PluginMetadata,
};
pub use order::{resolve_standalone, validate_supplied_order, validate_supplied_order_strs};
pub use plan::{
    LoadOrderPlan, OrderProvenance, PlanDiagnostic, PluginRole, PluginSelection, PluginSlotClass,
    ResolvedMasterRef, ResolvedPlugin, SelectionEntry, SelectionOrigin, SlotCountSummary,
};
pub use policy::{
    ImplicitDependencyPolicy, MastNulPolicy, MasterPolicy, SlotLimits, DEFAULT_MAX_LIGHT_PLUGINS,
    DEFAULT_MAX_MASTERS_PER_PLUGIN, DEFAULT_MAX_REGULAR_PLUGINS, FALLOUT4_BASE_MASTERS,
};
