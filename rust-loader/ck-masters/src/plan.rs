use ck_format::HedrFields;

use crate::catalog::CatalogPluginId;
use crate::identity::{
    NamePolicyVersion, PluginExtension, PluginKey, RawMasterName, SourceRevision,
};
use crate::metadata::{MasterDataMeta, PluginHeaderFlags};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionEntry {
    pub raw_name: Vec<u8>,
    pub is_active: bool,
}

impl SelectionEntry {
    pub fn selected(raw_name: impl Into<Vec<u8>>) -> Self {
        Self {
            raw_name: raw_name.into(),
            is_active: false,
        }
    }

    pub fn active(raw_name: impl Into<Vec<u8>>) -> Self {
        Self {
            raw_name: raw_name.into(),
            is_active: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginSelection {
    pub entries: Vec<SelectionEntry>,
}

impl PluginSelection {
    pub fn new(entries: Vec<SelectionEntry>) -> Self {
        Self { entries }
    }

    pub fn from_names<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<Vec<u8>>,
    {
        Self {
            entries: names.into_iter().map(SelectionEntry::selected).collect(),
        }
    }

    pub fn with_active(mut self, raw_name: impl Into<Vec<u8>>) -> Self {
        self.entries.push(SelectionEntry::active(raw_name));
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderProvenance {
    StandaloneInputOrderTies,
    ValidatedSuppliedCkOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionOrigin {
    Explicit { input_index: usize },
    ImplicitDependency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginSlotClass {
    Regular,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginRole {
    pub is_active: bool,
    pub is_effective_master: bool,
    pub is_base_master: bool,
    pub selection_origin: SelectionOrigin,
    pub slot_class: PluginSlotClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMasterRef {
    pub mast_index: usize,
    pub target_key: PluginKey,
    pub target_catalog_id: CatalogPluginId,
    pub target_plan_index: usize,
    pub raw_name: RawMasterName,
    pub data: Option<MasterDataMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPlugin {
    pub plan_index: usize,
    pub catalog_id: CatalogPluginId,
    pub key: PluginKey,
    pub revision: Option<SourceRevision>,
    pub role: PluginRole,
    pub header_flags: PluginHeaderFlags,
    pub hedr: HedrFields,
    pub masters: Vec<ResolvedMasterRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanDiagnostic {
    HybridEsmEsl {
        plugin: PluginKey,
    },
    ExtensionFlagMismatch {
        plugin: PluginKey,
        extension: PluginExtension,
        flags: PluginHeaderFlags,
    },
    MastCaseDifference {
        plugin: PluginKey,
        mast_index: usize,
        mast_raw: String,
        catalog_raw: String,
    },
    SelectionCaseDifference {
        input_index: usize,
        selected_raw: String,
        catalog_raw: String,
    },
    SuppliedOrderCaseDifference {
        position: usize,
        supplied_raw: String,
        catalog_raw: String,
    },
    MastMissingTrailingNul {
        plugin: PluginKey,
        mast_index: usize,
    },
    ActiveEsmAllowedByPolicy {
        plugin: PluginKey,
    },
    NonMasterPromotedByPolicy {
        plugin: PluginKey,
        mast_index: usize,
        master: PluginKey,
    },
    StandaloneTieBreakUsed {
        tie_count: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotCountSummary {
    pub regular_count: usize,
    pub light_count: usize,
    pub total_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOrderPlan {
    pub provenance: OrderProvenance,
    pub policy_name_version: NamePolicyVersion,
    pub ordered_plugins: Vec<ResolvedPlugin>,
    pub active_plugin: Option<PluginKey>,
    pub active_plan_index: Option<usize>,
    pub slot_counts: SlotCountSummary,
    pub diagnostics: Vec<PlanDiagnostic>,
}

impl LoadOrderPlan {
    pub fn len(&self) -> usize {
        self.ordered_plugins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ordered_plugins.is_empty()
    }

    pub fn ordered_keys(&self) -> Vec<&PluginKey> {
        self.ordered_plugins.iter().map(|p| &p.key).collect()
    }

    pub fn find_by_key(&self, key: &PluginKey) -> Option<&ResolvedPlugin> {
        self.ordered_plugins.iter().find(|p| &p.key == key)
    }

    pub fn masters_of(&self, key: &PluginKey) -> Option<&[ResolvedMasterRef]> {
        self.find_by_key(key).map(|p| p.masters.as_slice())
    }
}
