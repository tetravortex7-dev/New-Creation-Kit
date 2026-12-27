use ck_fields::{MaterializeBudget, OpaqueRetention};

use crate::error::{RegistryError, RegistryErrorKind};

pub const DEFAULT_MAX_PLUGINS: usize = 4_096;
pub const DEFAULT_MAX_FORMS: usize = 2_000_000;
pub const DEFAULT_MAX_VERSIONS: usize = 4_000_000;
pub const DEFAULT_MAX_UNKEYED_RECORDS: usize = 65_536;
pub const DEFAULT_MAX_GROUPS: usize = 1_000_000;
pub const DEFAULT_MAX_GROUP_DEPTH: usize = 32;
pub const DEFAULT_MAX_VERSIONS_PER_FORM: usize = 4_096;
pub const DEFAULT_MAX_EDID_BYTES_TOTAL: u64 = 64 * 1024 * 1024;
pub const DEFAULT_MAX_TOTAL_MEMORY_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldRetentionPolicy {
    CompactProvenSummary,
    RetainOwnedFields {
        opaque_retention: OpaqueRetention,
        materialize_budget: MaterializeBudget,
    },
}

impl Default for FieldRetentionPolicy {
    fn default() -> Self {
        Self::CompactProvenSummary
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryLimits {
    pub max_plugins: usize,
    pub max_forms: usize,
    pub max_versions: usize,
    pub max_unkeyed_records: usize,
    pub max_groups: usize,
    pub max_group_depth: usize,
    pub max_versions_per_form: usize,
    pub max_edid_bytes_total: u64,
    pub max_total_memory_bytes: u64,
    pub compact_opaque_records: bool,
    pub field_retention: FieldRetentionPolicy,
}

impl RegistryLimits {
    pub const fn default_limits() -> Self {
        Self {
            max_plugins: DEFAULT_MAX_PLUGINS,
            max_forms: DEFAULT_MAX_FORMS,
            max_versions: DEFAULT_MAX_VERSIONS,
            max_unkeyed_records: DEFAULT_MAX_UNKEYED_RECORDS,
            max_groups: DEFAULT_MAX_GROUPS,
            max_group_depth: DEFAULT_MAX_GROUP_DEPTH,
            max_versions_per_form: DEFAULT_MAX_VERSIONS_PER_FORM,
            max_edid_bytes_total: DEFAULT_MAX_EDID_BYTES_TOTAL,
            max_total_memory_bytes: DEFAULT_MAX_TOTAL_MEMORY_BYTES,
            compact_opaque_records: false,
            field_retention: FieldRetentionPolicy::CompactProvenSummary,
        }
    }

    pub fn validate(&self) -> Result<(), RegistryError> {
        if self.max_plugins > usize::from(u16::MAX) {
            return Err(RegistryError::new(
                RegistryErrorKind::InvalidConfiguration {
                    reason: "max_plugins exceeds u16::MAX",
                },
            ));
        }
        Ok(())
    }
}

impl Default for RegistryLimits {
    fn default() -> Self {
        Self::default_limits()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryAccounting {
    used_edid_bytes: u64,
    max_edid_bytes: u64,
    used_total_bytes: u64,
    max_total_bytes: u64,
}

impl MemoryAccounting {
    pub const fn new(max_edid_bytes: u64, max_total_bytes: u64) -> Self {
        Self {
            used_edid_bytes: 0,
            max_edid_bytes,
            used_total_bytes: 0,
            max_total_bytes,
        }
    }

    pub const fn used_edid_bytes(&self) -> u64 {
        self.used_edid_bytes
    }

    pub const fn max_edid_bytes(&self) -> u64 {
        self.max_edid_bytes
    }

    pub const fn used_total_bytes(&self) -> u64 {
        self.used_total_bytes
    }

    pub const fn max_total_bytes(&self) -> u64 {
        self.max_total_bytes
    }

    pub const fn remaining_total_bytes(&self) -> u64 {
        self.max_total_bytes.saturating_sub(self.used_total_bytes)
    }

    pub fn charge_total(&mut self, bytes: u64) -> Result<(), RegistryError> {
        let next = self.used_total_bytes.checked_add(bytes).ok_or_else(|| {
            RegistryError::new(RegistryErrorKind::MemoryBudgetExceeded {
                requested: u64::MAX,
                limit: self.max_total_bytes,
            })
        })?;
        if next > self.max_total_bytes {
            return Err(RegistryError::new(
                RegistryErrorKind::MemoryBudgetExceeded {
                    requested: next,
                    limit: self.max_total_bytes,
                },
            ));
        }
        self.used_total_bytes = next;
        Ok(())
    }

    pub(crate) fn replace_index_allocation(
        &mut self,
        old_bytes: u64,
        new_bytes: u64,
    ) -> Result<(), RegistryError> {
        self.check_combined(new_bytes, 0, 0)?;
        let remaining_retained = self
            .used_total_bytes
            .checked_sub(old_bytes)
            .ok_or_else(|| {
                RegistryError::new(RegistryErrorKind::IndexConflict {
                    reason: "paged index allocation charge missing",
                })
            })?;
        self.used_total_bytes = remaining_retained
            .checked_add(new_bytes)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        Ok(())
    }

    pub fn charge_edid(
        &mut self,
        edid_bytes: u64,
        extra_index_bytes: u64,
    ) -> Result<(), RegistryError> {
        self.charge_combined(0, edid_bytes, extra_index_bytes)
    }

    pub fn check_combined(
        &self,
        other_total_bytes: u64,
        edid_bytes: u64,
        extra_edid_index_bytes: u64,
    ) -> Result<(u64, u64), RegistryError> {
        let next_edid = self
            .used_edid_bytes
            .checked_add(edid_bytes)
            .ok_or_else(|| {
                RegistryError::new(RegistryErrorKind::EdidBudgetExceeded {
                    requested: u64::MAX,
                    limit: self.max_edid_bytes,
                })
            })?;
        if next_edid > self.max_edid_bytes {
            return Err(RegistryError::new(RegistryErrorKind::EdidBudgetExceeded {
                requested: next_edid,
                limit: self.max_edid_bytes,
            }));
        }
        let edid_total = edid_bytes
            .checked_add(extra_edid_index_bytes)
            .ok_or_else(|| {
                RegistryError::new(RegistryErrorKind::MemoryBudgetExceeded {
                    requested: u64::MAX,
                    limit: self.max_total_bytes,
                })
            })?;
        let combined_delta = other_total_bytes.checked_add(edid_total).ok_or_else(|| {
            RegistryError::new(RegistryErrorKind::MemoryBudgetExceeded {
                requested: u64::MAX,
                limit: self.max_total_bytes,
            })
        })?;
        let next_total = self
            .used_total_bytes
            .checked_add(combined_delta)
            .ok_or_else(|| {
                RegistryError::new(RegistryErrorKind::MemoryBudgetExceeded {
                    requested: u64::MAX,
                    limit: self.max_total_bytes,
                })
            })?;
        if next_total > self.max_total_bytes {
            return Err(RegistryError::new(
                RegistryErrorKind::MemoryBudgetExceeded {
                    requested: next_total,
                    limit: self.max_total_bytes,
                },
            ));
        }
        Ok((next_edid, next_total))
    }

    pub fn charge_combined(
        &mut self,
        other_total_bytes: u64,
        edid_bytes: u64,
        extra_edid_index_bytes: u64,
    ) -> Result<(), RegistryError> {
        let (next_edid, next_total) =
            self.check_combined(other_total_bytes, edid_bytes, extra_edid_index_bytes)?;
        self.used_edid_bytes = next_edid;
        self.used_total_bytes = next_total;
        Ok(())
    }
}
