use std::fmt;
use std::mem::size_of;
use std::ops::Deref;
use std::slice;

use crate::{MemoryAccounting, RegistryError, RegistryErrorKind, VersionHandle};

#[derive(Clone, PartialEq, Eq, Default)]
enum Storage {
    #[default]
    Empty,
    Inline(VersionHandle),
    Heap(Vec<VersionHandle>),
}

#[derive(Clone, PartialEq, Eq, Default)]
pub struct VersionChain(Storage);

impl VersionChain {
    pub fn as_slice(&self) -> &[VersionHandle] {
        match &self.0 {
            Storage::Empty => &[],
            Storage::Inline(handle) => slice::from_ref(handle),
            Storage::Heap(handles) => handles,
        }
    }

    pub fn heap_capacity(&self) -> usize {
        match &self.0 {
            Storage::Heap(handles) => handles.capacity(),
            _ => 0,
        }
    }

    pub(crate) fn reserve_one(
        &mut self,
        memory: &mut MemoryAccounting,
        max_versions: usize,
    ) -> Result<(), RegistryError> {
        if self.len() >= max_versions {
            return Err(RegistryError::new(
                RegistryErrorKind::VersionsPerFormLimitExceeded {
                    count: self.len().saturating_add(1),
                    limit: max_versions,
                },
            ));
        }
        match &mut self.0 {
            Storage::Empty => (),
            Storage::Inline(first) => {
                let mut handles = Vec::new();
                reserve_capacity(&mut handles, 2, memory)?;
                handles.push(*first);
                self.0 = Storage::Heap(handles);
            }
            Storage::Heap(handles) if handles.len() == handles.capacity() => {
                let cap = handles.capacity();
                let target = cap
                    .saturating_mul(2)
                    .min(max_versions)
                    .max(cap.saturating_add(1));
                reserve_capacity(handles, target, memory)?;
            }
            Storage::Heap(_) => (),
        }
        Ok(())
    }

    pub(crate) fn push_reserved(&mut self, handle: VersionHandle) {
        match &mut self.0 {
            Storage::Empty => self.0 = Storage::Inline(handle),
            Storage::Heap(handles) => {
                assert!(handles.len() < handles.capacity());
                handles.push(handle);
            }
            Storage::Inline(_) => unreachable!("contribution capacity must be reserved"),
        }
    }
}

impl Deref for VersionChain {
    type Target = [VersionHandle];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl AsRef<[VersionHandle]> for VersionChain {
    fn as_ref(&self) -> &[VersionHandle] {
        self.as_slice()
    }
}

impl<'a> IntoIterator for &'a VersionChain {
    type Item = &'a VersionHandle;
    type IntoIter = slice::Iter<'a, VersionHandle>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl fmt::Debug for VersionChain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_slice().fmt(f)
    }
}

fn reserve_capacity(
    handles: &mut Vec<VersionHandle>,
    target: usize,
    memory: &mut MemoryAccounting,
) -> Result<(), RegistryError> {
    let old = handles.capacity();
    let charge = |capacity: usize| {
        (capacity.saturating_sub(old) as u64)
            .checked_mul(size_of::<VersionHandle>() as u64)
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))
    };
    memory.check_combined(charge(target)?, 0, 0)?;
    let requested = target - handles.len();
    handles
        .try_reserve_exact(requested)
        .map_err(|_| RegistryError::new(RegistryErrorKind::AllocationFailed { requested }))?;
    memory.charge_total(charge(handles.capacity())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RawHandle, SlotGeneration, StoreInstanceId};
    use ck_keys::SessionGeneration;

    #[test]
    fn inline_promotes_only_after_budget_and_preserves_order() {
        let id = StoreInstanceId::allocate();
        let handle = |index| {
            VersionHandle::from_raw(RawHandle::new(
                id,
                SessionGeneration::new(1),
                index,
                SlotGeneration::FIRST,
            ))
        };
        let bytes = size_of::<VersionHandle>() as u64;
        let mut chain = VersionChain::default();
        let mut memory = MemoryAccounting::new(0, 0);
        chain.reserve_one(&mut memory, 3).unwrap();
        chain.push_reserved(handle(0));
        assert_eq!(chain.as_slice(), &[handle(0)]);
        assert_eq!(chain.heap_capacity(), 0);
        assert_eq!(memory.used_total_bytes(), 0);

        assert!(matches!(
            chain.reserve_one(&mut memory, 1).unwrap_err().kind,
            RegistryErrorKind::VersionsPerFormLimitExceeded { count: 2, limit: 1 }
        ));
        let mut short = MemoryAccounting::new(0, 2 * bytes - 1);
        assert!(matches!(
            chain.reserve_one(&mut short, 3).unwrap_err().kind,
            RegistryErrorKind::MemoryBudgetExceeded { .. }
        ));
        assert_eq!(chain.as_slice(), &[handle(0)]);
        assert_eq!(chain.heap_capacity(), 0);

        let mut budget = MemoryAccounting::new(0, 3 * bytes);
        chain.reserve_one(&mut budget, 3).unwrap();
        chain.push_reserved(handle(1));
        assert_eq!(
            budget.used_total_bytes(),
            chain.heap_capacity() as u64 * bytes
        );
        chain.reserve_one(&mut budget, 3).unwrap();
        chain.push_reserved(handle(2));
        assert_eq!(chain.as_slice(), &[handle(0), handle(1), handle(2)]);
        assert_eq!(
            budget.used_total_bytes(),
            chain.heap_capacity() as u64 * bytes
        );
        assert!(matches!(
            chain.reserve_one(&mut budget, 3).unwrap_err().kind,
            RegistryErrorKind::VersionsPerFormLimitExceeded { count: 4, limit: 3 }
        ));
        assert_eq!(
            (&chain).into_iter().copied().collect::<Vec<_>>(),
            chain.as_slice()
        );
    }
}
