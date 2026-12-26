use std::collections::BTreeSet;

use ck_masters::PluginKey;

use crate::error::KeyError;
use crate::profile::FormNamespaceClass;
use crate::session::KeySession;
use crate::types::{LocalFormNumber, StableFormKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeletedIdReusePolicy {
    DoNotReuse,
    AllowReuse,
}

#[derive(Debug, Clone, Default)]
pub struct NamespaceAllocationInput<'a> {
    pub observed_keys: &'a [StableFormKey],
    pub deleted_own_locals: &'a [LocalFormNumber],
    pub reserved_own_locals: &'a [LocalFormNumber],
    pub deleted_reuse: Option<DeletedIdReusePolicy>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamespaceAllocationReport {
    pub namespace: PluginKey,
    pub class: FormNamespaceClass,
    pub allocatable_range: Option<(u32, u32)>,
    pub total_allocatable_slots: Option<u32>,
    pub own_active_count: usize,
    pub own_deleted_count: usize,
    pub reserved_count: usize,
    pub ignored_foreign_overrides: usize,
    pub duplicate_own_locals: Vec<u32>,
    pub out_of_range_own_locals: Vec<u32>,
    pub occupied_allocatable_count: Option<u32>,
    pub free_slots: Option<u32>,
    pub can_allocate_more: Option<bool>,
}

pub fn evaluate_namespace_capacity(
    session: &KeySession,
    plugin: &PluginKey,
    input: &NamespaceAllocationInput<'_>,
) -> Result<NamespaceAllocationReport, KeyError> {
    let ns = session.plugin_by_key(plugin)?;
    let class = ns.slot.class();
    let allocatable_range = session.profile().confirmed_allocatable_range(class);
    let reuse_policy = input
        .deleted_reuse
        .unwrap_or(DeletedIdReusePolicy::DoNotReuse);

    let mut own_active = BTreeSet::new();
    let mut duplicate_own = BTreeSet::new();
    let mut ignored_foreign_overrides: usize = 0;

    for key in input.observed_keys {
        if key.namespace() == &ns.key {
            let local = key.local().raw();
            if !own_active.insert(local) {
                duplicate_own.insert(local);
            }
        } else {
            ignored_foreign_overrides += 1;
        }
    }

    let mut own_deleted = BTreeSet::new();
    for &local in input.deleted_own_locals {
        let raw = local.raw();
        own_active.remove(&raw);
        own_deleted.insert(raw);
    }

    let mut reserved = BTreeSet::new();
    for &local in input.reserved_own_locals {
        reserved.insert(local.raw());
    }

    let mut out_of_range = BTreeSet::new();
    let (total_allocatable_slots, occupied_allocatable_count, free_slots, can_allocate_more) =
        if let Some((min_id, max_id)) = allocatable_range {
            let total = max_id - min_id + 1;
            let mut occupied_in_range = BTreeSet::new();

            for &id in &own_active {
                if id >= min_id && id <= max_id {
                    occupied_in_range.insert(id);
                } else {
                    out_of_range.insert(id);
                }
            }
            for &id in &own_deleted {
                if id >= min_id && id <= max_id {
                    if reuse_policy == DeletedIdReusePolicy::DoNotReuse {
                        occupied_in_range.insert(id);
                    }
                } else {
                    out_of_range.insert(id);
                }
            }
            for &id in &reserved {
                if id >= min_id && id <= max_id {
                    occupied_in_range.insert(id);
                } else {
                    out_of_range.insert(id);
                }
            }

            let occupied = occupied_in_range.len() as u32;
            let free = total.saturating_sub(occupied);
            (Some(total), Some(occupied), Some(free), Some(free > 0))
        } else {
            (None, None, None, None)
        };

    Ok(NamespaceAllocationReport {
        namespace: ns.key.clone(),
        class,
        allocatable_range,
        total_allocatable_slots,
        own_active_count: own_active.len(),
        own_deleted_count: own_deleted.len(),
        reserved_count: reserved.len(),
        ignored_foreign_overrides,
        duplicate_own_locals: duplicate_own.into_iter().collect(),
        out_of_range_own_locals: out_of_range.into_iter().collect(),
        occupied_allocatable_count,
        free_slots,
        can_allocate_more,
    })
}
