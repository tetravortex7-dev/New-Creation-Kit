use std::collections::HashMap;
use std::mem::size_of;

use ck_format::FourCc;
use ck_keys::StableFormKey;

use crate::builder::{FormRegistryBuilder, HASH_BUCKET_OVERHEAD_BYTES};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{FormHandle, GroupHandle};
use crate::input::plugin_key_heap_bytes;
use crate::registry::{FormRegistry, TypeBucket};

impl FormRegistryBuilder {
    pub fn build(mut self) -> Result<FormRegistry, RegistryError> {
        if self.poisoned {
            return Err(RegistryError::new(RegistryErrorKind::BuilderPoisoned));
        }
        if let Some(active) = &self.active_plugin {
            let plugin = self.plugins[active.plugin_idx.as_usize()].key.clone();
            return Err(RegistryError::new(
                RegistryErrorKind::ActivePluginNotFinished { plugin },
            ));
        }

        let mut orphan_count: usize = 0;
        for &gh in &self.groups_in_order {
            let node = self.groups.get(gh.into_raw()).expect("valid group handle");
            if let Some(target) = &node.parent_target {
                if let Some(parent_key) = target.stable_key() {
                    if !crate::registry::compact_key(&self.plugins, &self.plugin_by_key, parent_key)
                        .is_some_and(|key| self.form_by_session_key.contains_key(&key))
                    {
                        orphan_count += 1;
                    }
                }
            }
        }

        let mut final_bytes: u64 = 0;
        let form_order_bytes = (self.form_order.len() as u64)
            .checked_mul(size_of::<FormHandle>() as u64)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        final_bytes = final_bytes
            .checked_add(form_order_bytes)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;

        let types_bytes = (self.type_buckets.len() as u64)
            .checked_mul(
                (size_of::<TypeBucket>() + size_of::<FourCc>() + size_of::<(FourCc, usize)>())
                    as u64
                    + HASH_BUCKET_OVERHEAD_BYTES,
            )
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        final_bytes = final_bytes
            .checked_add(types_bytes)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;

        for key in self.edid_exact.keys() {
            let delta = (size_of::<Box<[u8]>>() as u64).saturating_add(key.len() as u64);
            final_bytes = final_bytes
                .checked_add(delta)
                .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        }
        for key in self.child_groups_by_parent_key.keys() {
            let delta = (size_of::<StableFormKey>() as u64)
                .saturating_add(plugin_key_heap_bytes(key.namespace()));
            final_bytes = final_bytes
                .checked_add(delta)
                .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        }
        let orphan_bytes = (orphan_count as u64)
            .checked_mul(size_of::<GroupHandle>() as u64)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        final_bytes = final_bytes
            .checked_add(orphan_bytes)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;

        self.memory.charge_total(final_bytes)?;

        let mut form_order_by_stable_key = Vec::new();
        form_order_by_stable_key
            .try_reserve_exact(self.form_order.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: self.form_order.len(),
                })
            })?;
        form_order_by_stable_key.extend_from_slice(&self.form_order);
        form_order_by_stable_key.sort_by(|a, b| {
            let fa = self.forms.get(a.into_raw()).expect("valid form handle");
            let fb = self.forms.get(b.into_raw()).expect("valid form handle");
            fa.stable_key.cmp(&fb.stable_key)
        });

        self.type_buckets.sort_by_key(|b| b.record_type.0);
        let mut final_buckets = Vec::new();
        final_buckets
            .try_reserve_exact(self.type_buckets.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: self.type_buckets.len(),
                })
            })?;
        let mut type_index = HashMap::new();
        type_index
            .try_reserve(self.type_buckets.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: self.type_buckets.len(),
                })
            })?;
        let mut types_in_order = Vec::new();
        types_in_order
            .try_reserve_exact(self.type_buckets.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: self.type_buckets.len(),
                })
            })?;
        for (idx, bucket) in self.type_buckets.into_iter().enumerate() {
            type_index.insert(bucket.record_type, idx);
            types_in_order.push(bucket.record_type);
            final_buckets.push(bucket.into_final());
        }

        let mut edid_exact_keys_sorted: Vec<Box<[u8]>> = Vec::new();
        edid_exact_keys_sorted
            .try_reserve_exact(self.edid_exact.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: self.edid_exact.len(),
                })
            })?;
        for key in self.edid_exact.keys() {
            edid_exact_keys_sorted.push(key.clone());
        }
        edid_exact_keys_sorted.sort();

        let mut parent_keys_with_child_groups: Vec<StableFormKey> = Vec::new();
        parent_keys_with_child_groups
            .try_reserve_exact(self.child_groups_by_parent_key.len())
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: self.child_groups_by_parent_key.len(),
                })
            })?;
        for key in self.child_groups_by_parent_key.keys() {
            parent_keys_with_child_groups.push(key.clone());
        }
        parent_keys_with_child_groups.sort();

        let mut orphan_parent_groups = Vec::new();
        orphan_parent_groups
            .try_reserve_exact(orphan_count)
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: orphan_count,
                })
            })?;
        for &gh in &self.groups_in_order {
            let node = self.groups.get(gh.into_raw()).expect("valid group handle");
            if let Some(target) = &node.parent_target {
                if let Some(parent_key) = target.stable_key() {
                    if !crate::registry::compact_key(&self.plugins, &self.plugin_by_key, parent_key)
                        .is_some_and(|key| self.form_by_session_key.contains_key(&key))
                    {
                        orphan_parent_groups.push(gh);
                    }
                }
            }
        }

        Ok(FormRegistry::from_parts(
            self.store_id,
            self.session_instance_id,
            self.session_generation,
            self.plan_snapshot_id,
            self.key_profile,
            self.name_policy,
            self.order_provenance,
            self.mast_nul_policy,
            self.active_plugin_plan_idx,
            self.limits,
            self.memory,
            self.plugins,
            self.plugin_by_key,
            self.forms,
            self.form_order,
            form_order_by_stable_key,
            self.form_by_session_key,
            self.versions,
            self.version_order,
            self.unkeyed_records,
            self.unkeyed_order,
            self.groups,
            self.groups_in_order,
            self.child_groups_by_parent_key,
            parent_keys_with_child_groups,
            orphan_parent_groups,
            self.unresolved_parent_groups,
            final_buckets,
            type_index,
            types_in_order,
            self.edid_exact,
            self.edid_ascii_ci,
            edid_exact_keys_sorted,
            self.empty_edid_versions,
        ))
    }
}
