#![forbid(unsafe_code)]

pub mod capacity;
pub mod error;
pub mod profile;
mod resolver;
mod selection;
pub mod session;
pub mod types;

pub use capacity::{
    evaluate_namespace_capacity, DeletedIdReusePolicy, NamespaceAllocationInput,
    NamespaceAllocationReport,
};
pub use error::KeyError;
pub use profile::{
    FormNamespaceClass, KeyProfile, KeyProfileVersion, LightLowerBoundPolicy,
    RuntimeEncodingPolicy, RuntimeOrderAuthority, ZeroLocalPolicy,
};
pub use selection::{propose_fresh_form_key, CompleteFormOccupancy, FreshFormError};
pub use session::{KeySession, PluginKeyResolver, PluginNamespace};
pub use types::{
    FormProvenance, LocalFormNumber, MastTableVersion, NamespaceRelation, ProvenanceKind,
    RawFormContext, RawFormId, RawFormRole, RawResolution, ResolvedFormRef, RuntimeFormId,
    SessionFormKey, SessionGeneration, SessionInstanceId, SessionPluginSlot, StableFormKey,
    UnconfirmedRuleKind, UnresolvedStatus,
};

pub const REGULAR_LOCAL_BITS: u8 = 24;
pub const LIGHT_LOCAL_BITS: u8 = 12;
pub const REGULAR_LOCAL_MAX: u32 = 0x00FF_FFFF;
pub const LIGHT_LOCAL_MAX: u32 = 0x0000_0FFF;
pub const LIGHT_UPPER_ZERO_MASK: u32 = 0x00FF_F000;
pub const MAX_REGULAR_SLOT: u16 = 0x00FD;
pub const MAX_LIGHT_SLOT: u16 = 0x0FFF;
pub const MAX_PERSISTENT_MASTER_COUNT: usize = 0x00FD;
pub const LIGHT_RUNTIME_PREFIX: u8 = 0xFE;
pub const DYNAMIC_RUNTIME_PREFIX: u8 = 0xFF;
pub const CANDIDATE_LIGHT_LOWER_BOUND_THRESHOLD: u32 = 0x0000_0800;
