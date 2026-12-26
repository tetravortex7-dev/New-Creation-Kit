use std::fmt;

use ck_masters::{NamePolicyVersion, PluginKey, SourceRevision};

use crate::profile::{FormNamespaceClass, RuntimeEncodingPolicy};
use crate::types::{MastTableVersion, RawFormRole, SessionGeneration};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    InvalidProfile {
        reason: &'static str,
    },
    InvalidPlanStructure {
        reason: &'static str,
    },
    DuplicatePluginInPlan {
        plugin: PluginKey,
    },
    DuplicateMasterInPlan {
        plugin: PluginKey,
        master: PluginKey,
        first_mast_index: usize,
        duplicate_mast_index: usize,
    },
    MasterTableExceedsRegularRange {
        plugin: PluginKey,
        master_count: usize,
        max_allowed: usize,
    },
    RegularSlotLimitExceeded {
        count: usize,
        max_slot: u16,
    },
    LightSlotLimitExceeded {
        count: usize,
        max_slot: u16,
    },
    PolicyMismatch {
        session_policy: NamePolicyVersion,
        requested_policy: NamePolicyVersion,
    },
    PluginNotInSession {
        plugin: PluginKey,
    },
    TargetPluginNotInMasterTable {
        source_plugin: PluginKey,
        target_plugin: PluginKey,
    },
    SourceRevisionMismatch {
        plugin: PluginKey,
        expected: Option<SourceRevision>,
        actual: Option<SourceRevision>,
    },
    MastTableMismatch {
        plugin: PluginKey,
        expected: MastTableVersion,
        actual: MastTableVersion,
    },
    LocalIdZeroNotAllowed {
        target_plugin: Option<PluginKey>,
        target_class: FormNamespaceClass,
    },
    LocalIdExceedsNamespaceWidth {
        target_plugin: Option<PluginKey>,
        target_class: FormNamespaceClass,
        local_value: u32,
        max_allowed: u32,
        upper_nonzero_bits: u32,
    },
    LocalIdBelowNamespaceMin {
        target_plugin: Option<PluginKey>,
        target_class: FormNamespaceClass,
        local_value: u32,
        min_allowed: u32,
    },
    UnconfirmedLightLowerBound {
        target_plugin: Option<PluginKey>,
        hedr_version_bits: Option<u32>,
        local_value: u32,
        threshold: u32,
    },
    SessionGenerationMismatch {
        expected: SessionGeneration,
        actual: SessionGeneration,
    },
    SessionGenerationExhausted,
    SlotOutOfRange {
        class: FormNamespaceClass,
        slot_index: u16,
        available_count: usize,
    },
    StandaloneOrderNotRuntimeConfirmed,
    UnconfirmedRuntimeEncoding {
        policy: RuntimeEncodingPolicy,
        class: FormNamespaceClass,
    },
    NullRuntimeFormId,
    DynamicRuntimeFormIdNotPersistent {
        raw: u32,
    },
    MalformedRuntimeFormId {
        raw: u32,
        reason: &'static str,
    },
    InvalidEncodeContext {
        role: RawFormRole,
    },
    NullEncodedFormId,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProfile { reason } => write!(f, "invalid key profile: {}", reason),
            Self::InvalidPlanStructure { reason } => {
                write!(f, "invalid load order plan structure: {}", reason)
            }
            Self::DuplicatePluginInPlan { plugin } => {
                write!(f, "duplicate plugin {} in load order plan", plugin)
            }
            Self::DuplicateMasterInPlan {
                plugin,
                master,
                first_mast_index,
                duplicate_mast_index,
            } => write!(
                f,
                "duplicate master {} in plugin {} at MAST indices {} and {}",
                master, plugin, first_mast_index, duplicate_mast_index
            ),
            Self::MasterTableExceedsRegularRange {
                plugin,
                master_count,
                max_allowed,
            } => write!(
                f,
                "plugin {} has {} masters, exceeding max {}",
                plugin, master_count, max_allowed
            ),
            Self::RegularSlotLimitExceeded { count, max_slot } => write!(
                f,
                "regular plugin count {} exceeds max slot 0x{:02X}",
                count, max_slot
            ),
            Self::LightSlotLimitExceeded { count, max_slot } => write!(
                f,
                "light plugin count {} exceeds max slot 0x{:03X}",
                count, max_slot
            ),
            Self::PolicyMismatch {
                session_policy,
                requested_policy,
            } => write!(
                f,
                "name policy mismatch: session {:?}, requested {:?}",
                session_policy, requested_policy
            ),
            Self::PluginNotInSession { plugin } => {
                write!(f, "plugin {} is not present in session", plugin)
            }
            Self::TargetPluginNotInMasterTable {
                source_plugin,
                target_plugin,
            } => write!(
                f,
                "target plugin {} is not in master table of {}",
                target_plugin, source_plugin
            ),
            Self::SourceRevisionMismatch {
                plugin,
                expected,
                actual,
            } => write!(
                f,
                "source revision mismatch for {}: expected {:?}, actual {:?}",
                plugin, expected, actual
            ),
            Self::MastTableMismatch { plugin, .. } => {
                write!(f, "MAST table mismatch for plugin {}", plugin)
            }
            Self::LocalIdZeroNotAllowed {
                target_plugin,
                target_class,
            } => write!(
                f,
                "local form number 0 is not allowed for {:?} ({:?})",
                target_plugin, target_class
            ),
            Self::LocalIdExceedsNamespaceWidth {
                target_plugin,
                target_class,
                local_value,
                max_allowed,
                upper_nonzero_bits,
            } => write!(
                f,
                "local form number 0x{:06X} exceeds {:?} max 0x{:06X} (upper bits 0x{:06X}) for {:?}",
                local_value, target_class, max_allowed, upper_nonzero_bits, target_plugin
            ),
            Self::LocalIdBelowNamespaceMin {
                target_plugin,
                target_class,
                local_value,
                min_allowed,
            } => write!(
                f,
                "local form number 0x{:06X} is below {:?} min 0x{:06X} for {:?}",
                local_value, target_class, min_allowed, target_plugin
            ),
            Self::UnconfirmedLightLowerBound {
                target_plugin,
                hedr_version_bits,
                local_value,
                threshold,
            } => write!(
                f,
                "local form number 0x{:03X} below unconfirmed light threshold 0x{:03X} for {:?} (hedr {:?})",
                local_value, threshold, target_plugin, hedr_version_bits
            ),
            Self::SessionGenerationMismatch { expected, actual } => write!(
                f,
                "session generation mismatch: expected {}, actual {}",
                expected.raw(),
                actual.raw()
            ),
            Self::SessionGenerationExhausted => write!(f, "session generation counter exhausted"),
            Self::SlotOutOfRange {
                class,
                slot_index,
                available_count,
            } => write!(
                f,
                "{:?} slot 0x{:03X} is out of range (available {})",
                class, slot_index, available_count
            ),
            Self::StandaloneOrderNotRuntimeConfirmed => write!(
                f,
                "standalone load order is not a policy-confirmed external runtime order"
            ),
            Self::UnconfirmedRuntimeEncoding { policy, class } => write!(
                f,
                "runtime ID encoding is not confirmed for {:?} under policy {:?}",
                class, policy
            ),
            Self::NullRuntimeFormId => write!(f, "runtime form ID 0x00000000 is null"),
            Self::DynamicRuntimeFormIdNotPersistent { raw } => write!(
                f,
                "runtime form ID 0x{:08X} is in dynamic 0xFF range and not persistent",
                raw
            ),
            Self::MalformedRuntimeFormId { raw, reason } => {
                write!(f, "malformed runtime form ID 0x{:08X}: {}", raw, reason)
            }
            Self::InvalidEncodeContext { role } => {
                write!(f, "cannot encode stable key into raw context role {:?}", role)
            }
            Self::NullEncodedFormId => {
                write!(f, "encoded form ID collides with null 0x00000000")
            }
        }
    }
}

impl std::error::Error for KeyError {}
