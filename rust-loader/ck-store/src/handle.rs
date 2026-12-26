use std::mem::size_of;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};

use ck_keys::SessionGeneration;

use crate::error::{HandleError, HandleKind, RegistryError, RegistryErrorKind};

static NEXT_STORE_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoreInstanceId(u64);

impl StoreInstanceId {
    pub(crate) fn allocate() -> Self {
        Self(NEXT_STORE_INSTANCE_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlotGeneration(u32);

impl SlotGeneration {
    pub const INVALID: Self = Self(0);
    pub const FIRST: Self = Self(1);
    pub const MAX: Self = Self(u32::MAX);

    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }

    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }

    pub const fn as_non_zero(self) -> Option<NonZeroU32> {
        NonZeroU32::new(self.0)
    }

    pub const fn checked_next(self) -> Option<Self> {
        if self.0 == 0 {
            return None;
        }
        match self.0.checked_add(1) {
            Some(next) => Some(Self(next)),
            None => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginIdx(pub u16);

impl PluginIdx {
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawHandle {
    store_id: StoreInstanceId,
    session_generation: SessionGeneration,
    slot_index: u32,
    slot_generation: SlotGeneration,
}

impl RawHandle {
    pub const fn new(
        store_id: StoreInstanceId,
        session_generation: SessionGeneration,
        slot_index: u32,
        slot_generation: SlotGeneration,
    ) -> Self {
        Self {
            store_id,
            session_generation,
            slot_index,
            slot_generation,
        }
    }

    pub const fn store_id(self) -> StoreInstanceId {
        self.store_id
    }

    pub const fn session_generation(self) -> SessionGeneration {
        self.session_generation
    }

    pub const fn slot_index(self) -> u32 {
        self.slot_index
    }

    pub const fn slot_generation(self) -> SlotGeneration {
        self.slot_generation
    }
}

macro_rules! define_typed_handle {
    ($name:ident, $kind:expr) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(RawHandle);

        impl $name {
            pub const KIND: HandleKind = $kind;

            pub const fn from_raw_parts(
                store_id: StoreInstanceId,
                session_generation: SessionGeneration,
                slot_index: u32,
                slot_generation: SlotGeneration,
            ) -> Self {
                Self(RawHandle::new(
                    store_id,
                    session_generation,
                    slot_index,
                    slot_generation,
                ))
            }

            pub(crate) const fn from_raw(raw: RawHandle) -> Self {
                Self(raw)
            }

            pub(crate) const fn into_raw(self) -> RawHandle {
                self.0
            }

            pub const fn store_id(self) -> StoreInstanceId {
                self.0.store_id()
            }

            pub const fn session_generation(self) -> SessionGeneration {
                self.0.session_generation()
            }

            pub const fn slot_index(self) -> u32 {
                self.0.slot_index()
            }

            pub const fn slot_generation(self) -> SlotGeneration {
                self.0.slot_generation()
            }
        }
    };
}

define_typed_handle!(FormHandle, HandleKind::Form);
define_typed_handle!(VersionHandle, HandleKind::Version);
define_typed_handle!(GroupHandle, HandleKind::Group);
define_typed_handle!(UnkeyedRecordHandle, HandleKind::UnkeyedRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleSlotState {
    Occupied,
    Vacant,
    Retired,
}

#[derive(Debug)]
enum SlotEntry<T> {
    Occupied {
        generation: SlotGeneration,
        value: T,
    },
    Vacant {
        next_generation: SlotGeneration,
    },
    Retired,
}

#[derive(Debug)]
pub struct SlotTable<T> {
    kind: HandleKind,
    store_id: StoreInstanceId,
    session_generation: SessionGeneration,
    initial_generation: SlotGeneration,
    slots: Vec<SlotEntry<T>>,
    free_list: Vec<u32>,
    occupied_count: usize,
    retired_count: usize,
}

impl<T> SlotTable<T> {
    pub fn new(
        kind: HandleKind,
        store_id: StoreInstanceId,
        session_generation: SessionGeneration,
    ) -> Self {
        Self {
            kind,
            store_id,
            session_generation,
            initial_generation: SlotGeneration::FIRST,
            slots: Vec::new(),
            free_list: Vec::new(),
            occupied_count: 0,
            retired_count: 0,
        }
    }

    pub fn with_initial_generation(
        kind: HandleKind,
        store_id: StoreInstanceId,
        session_generation: SessionGeneration,
        initial_generation: SlotGeneration,
    ) -> Result<Self, RegistryError> {
        if !initial_generation.is_valid() {
            return Err(RegistryError::new(
                RegistryErrorKind::InvalidConfiguration {
                    reason: "initial slot generation must be non-zero",
                },
            ));
        }
        Ok(Self {
            kind,
            store_id,
            session_generation,
            initial_generation,
            slots: Vec::new(),
            free_list: Vec::new(),
            occupied_count: 0,
            retired_count: 0,
        })
    }

    pub const fn slot_entry_size() -> usize {
        size_of::<SlotEntry<T>>()
    }

    pub const fn kind(&self) -> HandleKind {
        self.kind
    }

    pub const fn store_id(&self) -> StoreInstanceId {
        self.store_id
    }

    pub const fn session_generation(&self) -> SessionGeneration {
        self.session_generation
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub const fn occupied_count(&self) -> usize {
        self.occupied_count
    }

    pub const fn retired_count(&self) -> usize {
        self.retired_count
    }

    pub fn vacant_count(&self) -> usize {
        self.free_list.len()
    }

    pub fn slot_state(&self, slot_index: u32) -> Option<HandleSlotState> {
        self.slots
            .get(slot_index as usize)
            .map(|entry| match entry {
                SlotEntry::Occupied { .. } => HandleSlotState::Occupied,
                SlotEntry::Vacant { .. } => HandleSlotState::Vacant,
                SlotEntry::Retired => HandleSlotState::Retired,
            })
    }

    pub fn allocate(&mut self, value: T) -> Result<RawHandle, RegistryError> {
        if let Some(slot_index) = self.free_list.pop() {
            let idx = slot_index as usize;
            let gen = match self.slots[idx] {
                SlotEntry::Vacant { next_generation } => next_generation,
                _ => {
                    return Err(RegistryError::new(
                        RegistryErrorKind::InvalidConfiguration {
                            reason: "free list pointed to non-vacant slot",
                        },
                    ));
                }
            };
            self.slots[idx] = SlotEntry::Occupied {
                generation: gen,
                value,
            };
            self.occupied_count += 1;
            return Ok(RawHandle::new(
                self.store_id,
                self.session_generation,
                slot_index,
                gen,
            ));
        }

        let slot_index = u32::try_from(self.slots.len()).map_err(|_| {
            RegistryError::new(RegistryErrorKind::SlotIndexOverflow { kind: self.kind })
        })?;
        self.slots.try_reserve(1).map_err(|_| {
            RegistryError::new(RegistryErrorKind::AllocationFailed {
                requested: self.slots.len().saturating_add(1),
            })
        })?;
        let gen = self.initial_generation;
        self.slots.push(SlotEntry::Occupied {
            generation: gen,
            value,
        });
        self.occupied_count += 1;
        Ok(RawHandle::new(
            self.store_id,
            self.session_generation,
            slot_index,
            gen,
        ))
    }

    pub fn allocate_with_handle(
        &mut self,
        build_value: impl FnOnce(RawHandle) -> T,
    ) -> Result<RawHandle, RegistryError> {
        if let Some(slot_index) = self.free_list.pop() {
            let idx = slot_index as usize;
            let gen = match self.slots[idx] {
                SlotEntry::Vacant { next_generation } => next_generation,
                _ => {
                    return Err(RegistryError::new(
                        RegistryErrorKind::InvalidConfiguration {
                            reason: "free list pointed to non-vacant slot",
                        },
                    ));
                }
            };
            let handle = RawHandle::new(self.store_id, self.session_generation, slot_index, gen);
            let value = build_value(handle);
            self.slots[idx] = SlotEntry::Occupied {
                generation: gen,
                value,
            };
            self.occupied_count += 1;
            return Ok(handle);
        }

        let slot_index = u32::try_from(self.slots.len()).map_err(|_| {
            RegistryError::new(RegistryErrorKind::SlotIndexOverflow { kind: self.kind })
        })?;
        self.slots.try_reserve(1).map_err(|_| {
            RegistryError::new(RegistryErrorKind::AllocationFailed {
                requested: self.slots.len().saturating_add(1),
            })
        })?;
        let gen = self.initial_generation;
        let handle = RawHandle::new(self.store_id, self.session_generation, slot_index, gen);
        let value = build_value(handle);
        self.slots.push(SlotEntry::Occupied {
            generation: gen,
            value,
        });
        self.occupied_count += 1;
        Ok(handle)
    }

    fn validate_handle_index(&self, handle: RawHandle) -> Result<usize, HandleError> {
        if handle.session_generation() != self.session_generation {
            return Err(HandleError::SessionGenerationMismatch {
                kind: self.kind,
                expected: self.session_generation,
                actual: handle.session_generation(),
            });
        }
        if handle.store_id() != self.store_id {
            return Err(HandleError::StoreInstanceMismatch {
                kind: self.kind,
                expected: self.store_id,
                actual: handle.store_id(),
            });
        }
        if !handle.slot_generation().is_valid() {
            return Err(HandleError::InvalidGeneration {
                kind: self.kind,
                slot_index: handle.slot_index(),
            });
        }
        let idx = handle.slot_index() as usize;
        if idx >= self.slots.len() {
            return Err(HandleError::SlotOutOfRange {
                kind: self.kind,
                slot_index: handle.slot_index(),
                slot_count: self.slots.len(),
            });
        }
        Ok(idx)
    }

    pub fn get(&self, handle: RawHandle) -> Result<&T, HandleError> {
        let idx = self.validate_handle_index(handle)?;
        match &self.slots[idx] {
            SlotEntry::Occupied { generation, value } => {
                if *generation != handle.slot_generation() {
                    return Err(HandleError::StaleGeneration {
                        kind: self.kind,
                        slot_index: handle.slot_index(),
                        expected: *generation,
                        actual: handle.slot_generation(),
                    });
                }
                Ok(value)
            }
            SlotEntry::Vacant { .. } => Err(HandleError::SlotVacant {
                kind: self.kind,
                slot_index: handle.slot_index(),
            }),
            SlotEntry::Retired => Err(HandleError::SlotRetired {
                kind: self.kind,
                slot_index: handle.slot_index(),
            }),
        }
    }

    pub fn get_mut(&mut self, handle: RawHandle) -> Result<&mut T, HandleError> {
        let idx = self.validate_handle_index(handle)?;
        match &mut self.slots[idx] {
            SlotEntry::Occupied { generation, value } => {
                if *generation != handle.slot_generation() {
                    return Err(HandleError::StaleGeneration {
                        kind: self.kind,
                        slot_index: handle.slot_index(),
                        expected: *generation,
                        actual: handle.slot_generation(),
                    });
                }
                Ok(value)
            }
            SlotEntry::Vacant { .. } => Err(HandleError::SlotVacant {
                kind: self.kind,
                slot_index: handle.slot_index(),
            }),
            SlotEntry::Retired => Err(HandleError::SlotRetired {
                kind: self.kind,
                slot_index: handle.slot_index(),
            }),
        }
    }

    pub fn remove(&mut self, handle: RawHandle) -> Result<(T, HandleSlotState), HandleError> {
        let idx = self.validate_handle_index(handle)?;
        match &self.slots[idx] {
            SlotEntry::Occupied { generation, .. } => {
                if *generation != handle.slot_generation() {
                    return Err(HandleError::StaleGeneration {
                        kind: self.kind,
                        slot_index: handle.slot_index(),
                        expected: *generation,
                        actual: handle.slot_generation(),
                    });
                }
            }
            SlotEntry::Vacant { .. } => {
                return Err(HandleError::SlotVacant {
                    kind: self.kind,
                    slot_index: handle.slot_index(),
                });
            }
            SlotEntry::Retired => {
                return Err(HandleError::SlotRetired {
                    kind: self.kind,
                    slot_index: handle.slot_index(),
                });
            }
        }

        let next_entry = match handle.slot_generation().checked_next() {
            Some(next_generation) => SlotEntry::Vacant { next_generation },
            None => SlotEntry::Retired,
        };
        let prev = std::mem::replace(&mut self.slots[idx], next_entry);
        let value = match prev {
            SlotEntry::Occupied { value, .. } => value,
            _ => unreachable!("validated occupied slot"),
        };
        self.occupied_count -= 1;

        match &self.slots[idx] {
            SlotEntry::Vacant { .. } => {
                self.free_list.push(handle.slot_index());
                Ok((value, HandleSlotState::Vacant))
            }
            SlotEntry::Retired => {
                self.retired_count += 1;
                Ok((value, HandleSlotState::Retired))
            }
            SlotEntry::Occupied { .. } => unreachable!("slot replaced with vacant or retired"),
        }
    }
}
