use std::mem::size_of;

use ck_keys::{
    FormNamespaceClass, KeyProfile, SessionFormKey, SessionGeneration, SessionPluginSlot,
};

use crate::error::{HandleKind, RegistryError, RegistryErrorKind};
use crate::handle::FormHandle;
use crate::limits::MemoryAccounting;

const PAGE_BITS: u32 = 10;
const CHUNK_BITS: u32 = 8;
const PAGE_SIZE: usize = 1 << PAGE_BITS;
const CHUNK_SIZE: usize = 1 << CHUNK_BITS;
const ROOT_SIZE: usize = 1 << (24 - PAGE_BITS - CHUNK_BITS);

type SparseEntry = (u16, u32);

#[derive(Debug, Default)]
enum Node {
    #[default]
    Empty,
    One {
        key: u16,
        value: u32,
    },
    Sparse(Vec<SparseEntry>),
    Dense(Vec<u32>),
}

fn conflict(reason: &'static str) -> RegistryError {
    RegistryError::new(RegistryErrorKind::IndexConflict { reason })
}

fn allocation_bytes<T>(capacity: usize) -> Result<u64, RegistryError> {
    (capacity as u64)
        .checked_mul(size_of::<T>() as u64)
        .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))
}

fn new_vec<T>(capacity: usize, memory: &MemoryAccounting) -> Result<Vec<T>, RegistryError> {
    memory.check_combined(allocation_bytes::<T>(capacity)?, 0, 0)?;
    let mut vec = Vec::new();
    vec.try_reserve_exact(capacity).map_err(|_| {
        RegistryError::new(RegistryErrorKind::AllocationFailed {
            requested: capacity,
        })
    })?;
    memory.check_combined(allocation_bytes::<T>(vec.capacity())?, 0, 0)?;
    Ok(vec)
}

fn grow_vec<T>(
    vec: &mut Vec<T>,
    needed: usize,
    maximum: usize,
    memory: &mut MemoryAccounting,
) -> Result<(), RegistryError> {
    if needed <= vec.capacity() {
        return Ok(());
    }
    let target = vec
        .capacity()
        .max(1)
        .saturating_mul(2)
        .max(needed)
        .min(maximum);
    if target < needed {
        return Err(RegistryError::new(RegistryErrorKind::OffsetOverflow));
    }
    let old_bytes = allocation_bytes::<T>(vec.capacity())?;
    memory.check_combined(allocation_bytes::<T>(target)?, 0, 0)?;
    vec.try_reserve_exact(target - vec.len()).map_err(|_| {
        RegistryError::new(RegistryErrorKind::AllocationFailed { requested: target })
    })?;
    memory.replace_index_allocation(old_bytes, allocation_bytes::<T>(vec.capacity())?)
}

impl Node {
    fn visit_indices(&self, mut visit: impl FnMut(usize)) {
        match self {
            Self::Empty => {}
            Self::One { value, .. } => visit((*value - 1) as usize),
            Self::Sparse(entries) => {
                for &(_, value) in entries {
                    visit((value - 1) as usize);
                }
            }
            Self::Dense(entries) => {
                for &value in entries {
                    if value != 0 {
                        visit((value - 1) as usize);
                    }
                }
            }
        }
    }

    fn get(&self, key: u16) -> Option<u32> {
        match self {
            Self::Empty => None,
            Self::One { key: k, value } => (*k == key).then_some(*value),
            Self::Sparse(entries) => entries
                .binary_search_by_key(&key, |e| e.0)
                .ok()
                .map(|i| entries[i].1),
            Self::Dense(entries) => entries.get(usize::from(key)).copied().filter(|&v| v != 0),
        }
    }

    fn insert(
        &mut self,
        key: u16,
        value: u32,
        span: usize,
        memory: &mut MemoryAccounting,
    ) -> Result<(), RegistryError> {
        if usize::from(key) >= span || value == 0 {
            return Err(conflict("paged index key or ordinal out of range"));
        }
        match self {
            Self::Empty => *self = Self::One { key, value },
            Self::One {
                key: previous,
                value: prior,
            } => {
                if *previous == key {
                    return Err(conflict("duplicate paged index entry"));
                }
                let mut entries = new_vec::<SparseEntry>(2, memory)?;
                memory.replace_index_allocation(
                    0,
                    allocation_bytes::<SparseEntry>(entries.capacity())?,
                )?;
                if *previous < key {
                    entries.extend([(*previous, *prior), (key, value)]);
                } else {
                    entries.extend([(key, value), (*previous, *prior)]);
                }
                *self = Self::Sparse(entries);
            }
            Self::Sparse(entries) => {
                let pos = match entries.binary_search_by_key(&key, |e| e.0) {
                    Ok(_) => return Err(conflict("duplicate paged index entry")),
                    Err(pos) => pos,
                };
                if entries.len() == entries.capacity() {
                    let next = entries.capacity().saturating_mul(2).max(2).min(span);
                    if allocation_bytes::<SparseEntry>(next)? >= allocation_bytes::<u32>(span)? {
                        let old_bytes = allocation_bytes::<SparseEntry>(entries.capacity())?;
                        let mut dense = new_vec::<u32>(span, memory)?;
                        dense.resize(span, 0);
                        for &(offset, ordinal) in entries.iter() {
                            dense[usize::from(offset)] = ordinal;
                        }
                        dense[usize::from(key)] = value;
                        memory.replace_index_allocation(
                            old_bytes,
                            allocation_bytes::<u32>(dense.capacity())?,
                        )?;
                        *self = Self::Dense(dense);
                        return Ok(());
                    }
                    let needed = entries.len() + 1;
                    grow_vec(entries, needed, span, memory)?;
                }
                entries.insert(pos, (key, value));
            }
            Self::Dense(entries) => {
                let slot = &mut entries[usize::from(key)];
                if *slot != 0 {
                    return Err(conflict("duplicate paged index entry"));
                }
                *slot = value;
            }
        }
        Ok(())
    }
}

fn encoded_ordinal(index: usize) -> Result<u32, RegistryError> {
    u32::try_from(index)
        .ok()
        .and_then(|i| i.checked_add(1))
        .ok_or_else(|| {
            RegistryError::new(RegistryErrorKind::SlotIndexOverflow {
                kind: HandleKind::Form,
            })
        })
}

fn append_node(nodes: &mut Vec<Node>, memory: &mut MemoryAccounting) -> Result<u32, RegistryError> {
    let ordinal = encoded_ordinal(nodes.len())?;
    let needed = nodes.len() + 1;
    grow_vec(nodes, needed, u32::MAX as usize, memory)?;
    nodes.push(Node::Empty);
    Ok(ordinal)
}

#[derive(Debug)]
pub(crate) struct FormIndex {
    generation: SessionGeneration,
    regular_count: usize,
    light_count: usize,
    regular_max: u32,
    light_max: u32,
    roots: Vec<Node>,
    chunks: Vec<Node>,
    pages: Vec<Node>,
}

impl FormIndex {
    pub(crate) fn new(
        generation: SessionGeneration,
        profile: KeyProfile,
        regular_count: usize,
        light_count: usize,
        memory: &mut MemoryAccounting,
    ) -> Result<Self, RegistryError> {
        let count = regular_count
            .checked_add(light_count)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        let mut roots = new_vec::<Node>(count, memory)?;
        memory.replace_index_allocation(0, allocation_bytes::<Node>(roots.capacity())?)?;
        roots.resize_with(count, Node::default);
        Ok(Self {
            generation,
            regular_count,
            light_count,
            regular_max: profile.regular_max_local(),
            light_max: profile.light_max_local(),
            roots,
            chunks: Vec::new(),
            pages: Vec::new(),
        })
    }

    fn root_index(&self, plugin: SessionPluginSlot) -> Option<usize> {
        if plugin.generation() != self.generation {
            return None;
        }
        let slot = usize::from(plugin.slot_index());
        match plugin.class() {
            FormNamespaceClass::Regular if slot < self.regular_count => Some(slot),
            FormNamespaceClass::Light if slot < self.light_count => Some(self.regular_count + slot),
            _ => None,
        }
    }

    pub(crate) fn visit_ordinals(
        &self,
        plugin: SessionPluginSlot,
        mut visit: impl FnMut(usize),
    ) -> Result<(), RegistryError> {
        let root = self
            .root_index(plugin)
            .ok_or_else(|| conflict("paged index plugin out of range"))?;
        self.roots[root].visit_indices(|chunk| {
            self.chunks[chunk].visit_indices(|page| {
                self.pages[page].visit_indices(&mut visit);
            });
        });
        Ok(())
    }

    fn address(&self, key: SessionFormKey) -> Option<(usize, u16, u16, u16)> {
        let root = self.root_index(key.plugin_slot())?;
        let local = key.local().raw();
        let max_local = match key.class() {
            FormNamespaceClass::Regular => self.regular_max,
            FormNamespaceClass::Light => self.light_max,
        };
        if local > max_local {
            return None;
        }
        let high = (local >> (PAGE_BITS + CHUNK_BITS)) as u16;
        let low = ((local >> PAGE_BITS) & (CHUNK_SIZE as u32 - 1)) as u16;
        let offset = (local & (PAGE_SIZE as u32 - 1)) as u16;
        Some((root, high, low, offset))
    }

    fn ordinal(&self, key: SessionFormKey) -> Option<u32> {
        let (root, high, low, offset) = self.address(key)?;
        let chunk = self.roots.get(root)?.get(high)?;
        let page = self.chunks.get((chunk - 1) as usize)?.get(low)?;
        self.pages.get((page - 1) as usize)?.get(offset)
    }

    pub(crate) fn get(&self, key: SessionFormKey, form_order: &[FormHandle]) -> Option<FormHandle> {
        let ordinal = self.ordinal(key)?;
        form_order.get((ordinal - 1) as usize).copied()
    }

    pub(crate) fn insert_new(
        &mut self,
        key: SessionFormKey,
        ordinal: usize,
        memory: &mut MemoryAccounting,
    ) -> Result<(), RegistryError> {
        let (root, high, low, offset) = self
            .address(key)
            .ok_or_else(|| conflict("paged index session key out of range"))?;
        let encoded = encoded_ordinal(ordinal)?;
        let chunk = match self.roots[root].get(high) {
            Some(chunk) => chunk,
            None => {
                let chunk = append_node(&mut self.chunks, memory)?;
                self.roots[root].insert(high, chunk, ROOT_SIZE, memory)?;
                chunk
            }
        };
        let chunk = &mut self.chunks[(chunk - 1) as usize];
        let page = match chunk.get(low) {
            Some(page) => page,
            None => {
                let page = append_node(&mut self.pages, memory)?;
                chunk.insert(low, page, CHUNK_SIZE, memory)?;
                page
            }
        };
        self.pages[(page - 1) as usize].insert(offset, encoded, PAGE_SIZE, memory)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ck_keys::LocalFormNumber;

    use super::*;
    use crate::handle::{SlotGeneration, StoreInstanceId};

    fn key(
        generation: SessionGeneration,
        class: FormNamespaceClass,
        slot: u16,
        local: u32,
    ) -> SessionFormKey {
        SessionFormKey::from_parts(
            generation,
            class,
            slot,
            LocalFormNumber::from_regular_24(local).unwrap(),
        )
    }

    fn allocated(index: &FormIndex) -> u64 {
        let heap = |node: &Node| match node {
            Node::Sparse(entries) => allocation_bytes::<SparseEntry>(entries.capacity()).unwrap(),
            Node::Dense(entries) => allocation_bytes::<u32>(entries.capacity()).unwrap(),
            _ => 0,
        };
        [&index.roots, &index.chunks, &index.pages]
            .into_iter()
            .map(|nodes| {
                allocation_bytes::<Node>(nodes.capacity()).unwrap()
                    + nodes.iter().map(heap).sum::<u64>()
            })
            .sum()
    }

    #[test]
    fn paged_lookup_matches_full_hashmap_and_capacity_accounting() {
        let gen = SessionGeneration::new(150);
        let mut memory = MemoryAccounting::new(0, 4 << 20);
        let mut index = FormIndex::new(
            gen,
            KeyProfile::fallout4_candidate_conservative(),
            4,
            3,
            &mut memory,
        )
        .unwrap();
        let store = StoreInstanceId::allocate();
        let mut oracle = HashMap::new();
        let mut order = Vec::new();
        let mut keys = Vec::new();
        for i in 0u32..1024 {
            keys.push(key(
                gen,
                FormNamespaceClass::Regular,
                0,
                0x800 + (i * 513) % 1024,
            ));
        }
        for i in 0u32..768 {
            keys.push(key(
                gen,
                FormNamespaceClass::Light,
                0,
                0x800 + (i * 257) % 1024,
            ));
        }
        for i in 0u32..1024 {
            let local = 1 + ((i.wrapping_mul(0x1f123b)) & 0x00FF_FFFE);
            keys.push(key(gen, FormNamespaceClass::Regular, (i % 4) as u16, local));
        }
        for slot in 0..4 {
            keys.push(key(gen, FormNamespaceClass::Regular, slot, 0xFFFFFF));
            keys.push(key(gen, FormNamespaceClass::Regular, slot, 0xFFF));
        }
        for slot in 0..3 {
            keys.push(key(gen, FormNamespaceClass::Light, slot, 0xFFF));
        }
        for k in keys {
            if oracle.contains_key(&k) {
                continue;
            }
            let ordinal = order.len();
            let handle =
                FormHandle::from_raw_parts(store, gen, ordinal as u32, SlotGeneration::FIRST);
            index.insert_new(k, ordinal, &mut memory).unwrap();
            order.push(handle);
            oracle.insert(k, handle);
            assert_eq!(index.get(k, &order), Some(handle));
            assert_eq!(memory.used_total_bytes(), allocated(&index));
        }
        for (&k, &expected) in &oracle {
            assert_eq!(index.get(k, &order), Some(expected));
        }
        for local in (1..0xFFFFFF).step_by(7777) {
            for slot in 0..4 {
                let k = key(gen, FormNamespaceClass::Regular, slot, local);
                assert_eq!(index.get(k, &order), oracle.get(&k).copied());
            }
        }
        for bad in [
            key(
                SessionGeneration::new(151),
                FormNamespaceClass::Regular,
                0,
                0x801,
            ),
            key(gen, FormNamespaceClass::Regular, 4, 0x801),
            key(gen, FormNamespaceClass::Light, 3, 0x801),
            key(gen, FormNamespaceClass::Light, 0, 0x1000),
        ] {
            assert!(index.get(bad, &order).is_none());
            assert!(index.insert_new(bad, order.len(), &mut memory).is_err());
        }
        let k = key(gen, FormNamespaceClass::Regular, 0, 0xFFFFFF);
        assert!(index.insert_new(k, order.len(), &mut memory).is_err());
        assert_eq!(index.get(k, &order), oracle.get(&k).copied());
        assert_eq!(memory.used_total_bytes(), allocated(&index));
        assert!(index
            .pages
            .iter()
            .any(|node| matches!(node, Node::Dense(_))));
        assert!(index
            .pages
            .iter()
            .any(|node| matches!(node, Node::One { .. })));
    }

    #[test]
    fn sparse_to_dense_requires_actual_transient_peak_and_releases_old_capacity() {
        let span = PAGE_SIZE;
        let sparse_bytes = allocation_bytes::<SparseEntry>(256).unwrap();
        let dense_bytes = allocation_bytes::<u32>(span).unwrap();
        let mut short = MemoryAccounting::new(0, sparse_bytes + dense_bytes - 1);
        let mut exact = MemoryAccounting::new(0, sparse_bytes + dense_bytes);
        let mut a = Node::Empty;
        let mut b = Node::Empty;
        for k in 0u16..256 {
            a.insert(k, u32::from(k) + 1, span, &mut short).unwrap();
            b.insert(k, u32::from(k) + 1, span, &mut exact).unwrap();
        }
        assert_eq!(short.used_total_bytes(), sparse_bytes);
        assert!(matches!(
            a.insert(256, 257, span, &mut short).unwrap_err().kind,
            RegistryErrorKind::MemoryBudgetExceeded { .. }
        ));
        assert!(a.get(256).is_none());
        assert_eq!(a.get(255), Some(256));
        b.insert(256, 257, span, &mut exact).unwrap();
        assert!(matches!(b, Node::Dense(_)));
        assert_eq!(exact.used_total_bytes(), dense_bytes);
        assert_eq!(b.get(0), Some(1));
        assert_eq!(b.get(256), Some(257));
        assert!(b.get(1023).is_none());
    }

    #[test]
    fn singleton_extreme_ids_do_not_allocate_full_namespace_and_custom_light_width_keeps_bits() {
        let gen = SessionGeneration::new(155);
        let mut memory = MemoryAccounting::new(0, 16 * 1024);
        let profile = KeyProfile::fallout4_candidate_conservative().with_light_local_bits(24);
        let mut index = FormIndex::new(gen, profile, 2, 2, &mut memory).unwrap();
        let mut order = Vec::new();
        let store = StoreInstanceId::allocate();
        for (i, k) in [
            key(gen, FormNamespaceClass::Regular, 0, 0xFFFFFF),
            key(gen, FormNamespaceClass::Regular, 1, 0x800000),
            key(gen, FormNamespaceClass::Light, 0, 0xFFFFFF),
            key(gen, FormNamespaceClass::Light, 1, 0xFFF),
        ]
        .into_iter()
        .enumerate()
        {
            index.insert_new(k, i, &mut memory).unwrap();
            let h = FormHandle::from_raw_parts(store, gen, i as u32, SlotGeneration::FIRST);
            order.push(h);
            assert_eq!(index.get(k, &order), Some(h));
        }
        assert_eq!(index.pages.len(), 4);
        assert_eq!(index.chunks.len(), 4);
        assert!(index.pages.iter().all(|p| matches!(p, Node::One { .. })));
        assert!(index.chunks.iter().all(|p| matches!(p, Node::One { .. })));
        assert!(memory.used_total_bytes() < 1024);
        assert_eq!(memory.used_total_bytes(), allocated(&index));
        let invalid_ordinal = u32::MAX as usize;
        let k = key(gen, FormNamespaceClass::Light, 0, 1);
        assert!(index.insert_new(k, invalid_ordinal, &mut memory).is_err());
        assert!(index.get(k, &order).is_none());
    }

    #[test]
    fn local_order_crosses_dense_directories_and_sparse_boundaries() {
        use FormNamespaceClass::{Light, Regular};
        let gen = SessionGeneration::new(157);
        let mut memory = MemoryAccounting::new(0, 1 << 20);
        let profile = KeyProfile::fallout4_candidate_conservative().with_light_local_bits(24);
        let mut index = FormIndex::new(gen, profile, 2, 1, &mut memory).unwrap();
        let mut locals = vec![0xffffff, 0x3ffff, 1023, 1024, 0x40000, 1025];
        locals.extend((1..=300).rev().map(|i| i * 3));
        locals.extend((2..=255).rev().map(|i| i << 10));
        locals.extend((2..=63).rev().map(|i| i << 18));
        for (i, &local) in locals.iter().enumerate() {
            index
                .insert_new(key(gen, Light, 0, local), i, &mut memory)
                .unwrap();
        }
        index
            .insert_new(key(gen, Regular, 0, 1024), locals.len(), &mut memory)
            .unwrap();
        let before = memory.used_total_bytes();
        let mut actual = Vec::new();
        index
            .visit_ordinals(SessionPluginSlot::new(gen, Regular, 1), |i| {
                actual.push(locals[i])
            })
            .unwrap();
        assert!(actual.is_empty());
        index
            .visit_ordinals(SessionPluginSlot::new(gen, Light, 0), |i| {
                actual.push(locals[i])
            })
            .unwrap();
        locals.sort_unstable();
        assert_eq!(actual, locals);
        assert_eq!(memory.used_total_bytes(), before);
        for slot in [
            SessionPluginSlot::new(gen, Light, 1),
            SessionPluginSlot::new(SessionGeneration::new(158), Regular, 0),
        ] {
            assert!(index.visit_ordinals(slot, |_| panic!()).is_err());
        }
    }
}
