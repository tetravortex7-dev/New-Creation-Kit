use std::fmt;

use crate::identity::{NameError, NamePolicyVersion, PluginKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MasterErrorKind {
    PolicyMismatch {
        catalog_policy: NamePolicyVersion,
        requested_policy: NamePolicyVersion,
    },
    InvalidBaseMasterPolicyEntry {
        entry: String,
        reason: NameError,
    },
    InvalidPluginName {
        raw_bytes: Vec<u8>,
        reason: NameError,
    },
    InvalidMasterName {
        plugin: PluginKey,
        mast_index: usize,
        raw_bytes: Vec<u8>,
        reason: NameError,
    },
    DuplicateCatalogCandidate {
        first_raw: String,
        duplicate_raw: String,
    },
    CatalogCaseCollision {
        first_raw: String,
        colliding_raw: String,
    },
    SelectedPluginNotFound {
        raw_name: Vec<u8>,
    },
    SelectedCaseMismatch {
        raw_name: String,
        catalog_raw: String,
    },
    DuplicateSelection {
        key: PluginKey,
        first_index: usize,
        duplicate_index: usize,
    },
    MultipleActivePlugins {
        first: PluginKey,
        second: PluginKey,
    },
    MissingMaster {
        plugin: PluginKey,
        mast_index: usize,
        master_raw: Vec<u8>,
    },
    MasterCaseMismatch {
        plugin: PluginKey,
        mast_index: usize,
        master_raw: String,
        catalog_raw: String,
    },
    UnselectedMaster {
        plugin: PluginKey,
        mast_index: usize,
        master: PluginKey,
    },
    DuplicateMaster {
        plugin: PluginKey,
        master: PluginKey,
        first_mast_index: usize,
        duplicate_mast_index: usize,
    },
    SelfDependency {
        plugin: PluginKey,
        mast_index: usize,
    },
    DependencyCycle {
        cycle: Vec<PluginKey>,
    },
    BaseMasterCannotBeActive {
        plugin: PluginKey,
    },
    ActiveEsmDisallowed {
        plugin: PluginKey,
    },
    NonMasterDependency {
        plugin: PluginKey,
        mast_index: usize,
        master: PluginKey,
    },
    ActivePluginDependedUpon {
        active: PluginKey,
        dependent: PluginKey,
        mast_index: usize,
    },
    MasterListLimitExceeded {
        plugin: PluginKey,
        master_count: usize,
        limit: usize,
    },
    RegularSlotLimitExceeded {
        count: usize,
        limit: usize,
    },
    LightSlotLimitExceeded {
        count: usize,
        limit: usize,
    },
    SuppliedOrderInvalidName {
        position: usize,
        raw_bytes: Vec<u8>,
        reason: NameError,
    },
    SuppliedOrderPluginNotFound {
        position: usize,
        raw_name: Vec<u8>,
    },
    SuppliedOrderCaseMismatch {
        position: usize,
        raw_name: String,
        catalog_raw: String,
    },
    DuplicateInSuppliedOrder {
        key: PluginKey,
        first_position: usize,
        duplicate_position: usize,
    },
    SuppliedOrderMissingPlugin {
        key: PluginKey,
    },
    SuppliedOrderUnexpectedPlugin {
        key: PluginKey,
        position: usize,
    },
    SuppliedOrderPrecedenceViolation {
        plugin: PluginKey,
        plugin_position: usize,
        master: PluginKey,
        master_position: usize,
        mast_index: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterError {
    pub kind: MasterErrorKind,
    pub dependency_path: Vec<PluginKey>,
}

impl MasterError {
    pub const fn new(kind: MasterErrorKind) -> Self {
        Self {
            kind,
            dependency_path: Vec::new(),
        }
    }

    pub fn with_path(kind: MasterErrorKind, dependency_path: Vec<PluginKey>) -> Self {
        Self {
            kind,
            dependency_path,
        }
    }
}

impl fmt::Display for MasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if !self.dependency_path.is_empty() {
            write!(f, " [path: ")?;
            for (i, key) in self.dependency_path.iter().enumerate() {
                if i > 0 {
                    write!(f, " -> ")?;
                }
                write!(f, "{}", key)?;
            }
            write!(f, "]")?;
        }
        Ok(())
    }
}

impl std::error::Error for MasterError {}
