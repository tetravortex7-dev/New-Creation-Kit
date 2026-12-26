use crate::abi::{
    CkBridgeSessionConfig, CkBridgeSessionHandle, CK_BRIDGE_ABI_VERSION,
    CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH, CK_BRIDGE_DETAIL_CLOSED_SESSION,
    CK_BRIDGE_DETAIL_FOREIGN_THREAD, CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH,
    CK_BRIDGE_DETAIL_REENTRANT, CK_BRIDGE_DETAIL_RESERVED_NONZERO,
    CK_BRIDGE_DETAIL_SESSION_CAPACITY, CK_BRIDGE_DETAIL_SESSION_DISABLED,
    CK_BRIDGE_DETAIL_STALE_GENERATION, CK_BRIDGE_DETAIL_UNSUPPORTED_MODE, CK_BRIDGE_MODE_CONSUME,
    CK_BRIDGE_MODE_DISABLED, CK_BRIDGE_MODE_VERIFY_SHADOW, CK_BRIDGE_STATUS_ABI_MISMATCH,
    CK_BRIDGE_STATUS_BUDGET_EXCEEDED, CK_BRIDGE_STATUS_FAULT, CK_BRIDGE_STATUS_INVALID_ARGUMENT,
    CK_BRIDGE_STATUS_INVALID_HANDLE, CK_BRIDGE_STATUS_REENTRANT_CALL, CK_BRIDGE_STATUS_UNSUPPORTED,
};
use std::mem::size_of;
use std::sync::{Mutex, OnceLock};
use std::thread::{self, ThreadId};

pub const MAX_SESSIONS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionError {
    pub status: u32,
    pub detail: u32,
}

#[derive(Debug, Clone, Copy)]
struct SessionSlot {
    generation: u32,
    active: bool,
    retired: bool,
    in_use: bool,
    mode: u32,
    owner_thread: Option<ThreadId>,
}

impl SessionSlot {
    const fn empty() -> Self {
        Self {
            generation: 0,
            active: false,
            retired: false,
            in_use: false,
            mode: CK_BRIDGE_MODE_DISABLED,
            owner_thread: None,
        }
    }
}

pub struct SessionTable {
    slots: Mutex<[SessionSlot; MAX_SESSIONS]>,
}

pub struct SessionCallLease<'a> {
    table: &'a SessionTable,
    slot_index: usize,
    generation: u32,
    mode: u32,
}

impl<'a> SessionCallLease<'a> {
    pub fn mode(&self) -> u32 {
        self.mode
    }
}

impl Drop for SessionCallLease<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.table.slots.lock() {
            let slot = &mut guard[self.slot_index];
            if slot.active && slot.generation == self.generation {
                slot.in_use = false;
            }
        }
    }
}

impl SessionTable {
    pub fn new() -> Self {
        Self {
            slots: Mutex::new([SessionSlot::empty(); MAX_SESSIONS]),
        }
    }

    pub fn open(
        &self,
        config: CkBridgeSessionConfig,
    ) -> Result<CkBridgeSessionHandle, SessionError> {
        if config.abi_version != CK_BRIDGE_ABI_VERSION {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_ABI_MISMATCH,
                detail: CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH,
            });
        }
        if config.struct_size != size_of::<CkBridgeSessionConfig>() as u32 {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_ABI_MISMATCH,
                detail: CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH,
            });
        }
        if config.reserved != 0 {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                detail: CK_BRIDGE_DETAIL_RESERVED_NONZERO,
            });
        }
        if !matches!(
            config.mode,
            CK_BRIDGE_MODE_DISABLED | CK_BRIDGE_MODE_VERIFY_SHADOW | CK_BRIDGE_MODE_CONSUME
        ) {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_UNSUPPORTED,
                detail: CK_BRIDGE_DETAIL_UNSUPPORTED_MODE,
            });
        }

        let mut guard = self.slots.lock().map_err(|_| SessionError {
            status: CK_BRIDGE_STATUS_FAULT,
            detail: 0,
        })?;

        for (index, slot) in guard.iter_mut().enumerate() {
            if slot.active || slot.retired {
                continue;
            }
            let next_generation = match slot.generation.checked_add(1) {
                Some(gen) => gen,
                None => {
                    slot.retired = true;
                    continue;
                }
            };
            slot.generation = next_generation;
            slot.active = true;
            slot.in_use = false;
            slot.mode = config.mode;
            slot.owner_thread = Some(thread::current().id());
            return Ok(CkBridgeSessionHandle {
                slot: index as u32,
                generation: next_generation,
            });
        }

        Err(SessionError {
            status: CK_BRIDGE_STATUS_BUDGET_EXCEEDED,
            detail: CK_BRIDGE_DETAIL_SESSION_CAPACITY,
        })
    }

    pub fn enter_call(
        &self,
        handle: CkBridgeSessionHandle,
    ) -> Result<SessionCallLease<'_>, SessionError> {
        let slot_index = validate_slot_index(handle)?;
        let mut guard = self.slots.lock().map_err(|_| SessionError {
            status: CK_BRIDGE_STATUS_FAULT,
            detail: 0,
        })?;
        let slot = &mut guard[slot_index];
        validate_active_slot(slot, handle)?;
        if slot.in_use {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_REENTRANT_CALL,
                detail: CK_BRIDGE_DETAIL_REENTRANT,
            });
        }
        if slot.mode == CK_BRIDGE_MODE_DISABLED {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_UNSUPPORTED,
                detail: CK_BRIDGE_DETAIL_SESSION_DISABLED,
            });
        }
        slot.in_use = true;
        Ok(SessionCallLease {
            table: self,
            slot_index,
            generation: handle.generation,
            mode: slot.mode,
        })
    }

    pub fn close(&self, handle: CkBridgeSessionHandle) -> Result<(), SessionError> {
        let slot_index = validate_slot_index(handle)?;
        let mut guard = self.slots.lock().map_err(|_| SessionError {
            status: CK_BRIDGE_STATUS_FAULT,
            detail: 0,
        })?;
        let slot = &mut guard[slot_index];
        validate_active_slot(slot, handle)?;
        if slot.in_use {
            return Err(SessionError {
                status: CK_BRIDGE_STATUS_REENTRANT_CALL,
                detail: CK_BRIDGE_DETAIL_REENTRANT,
            });
        }
        slot.active = false;
        slot.owner_thread = None;
        slot.mode = CK_BRIDGE_MODE_DISABLED;
        if slot.generation == u32::MAX {
            slot.retired = true;
        }
        Ok(())
    }
}

impl Default for SessionTable {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_slot_index(handle: CkBridgeSessionHandle) -> Result<usize, SessionError> {
    if handle.generation == 0 {
        return Err(SessionError {
            status: CK_BRIDGE_STATUS_INVALID_HANDLE,
            detail: CK_BRIDGE_DETAIL_STALE_GENERATION,
        });
    }
    let idx = handle.slot as usize;
    if idx >= MAX_SESSIONS {
        return Err(SessionError {
            status: CK_BRIDGE_STATUS_INVALID_HANDLE,
            detail: CK_BRIDGE_DETAIL_CLOSED_SESSION,
        });
    }
    Ok(idx)
}

fn validate_active_slot(
    slot: &SessionSlot,
    handle: CkBridgeSessionHandle,
) -> Result<(), SessionError> {
    if !slot.active {
        let detail = if slot.generation >= handle.generation && slot.generation != 0 {
            CK_BRIDGE_DETAIL_CLOSED_SESSION
        } else {
            CK_BRIDGE_DETAIL_STALE_GENERATION
        };
        return Err(SessionError {
            status: CK_BRIDGE_STATUS_INVALID_HANDLE,
            detail,
        });
    }
    if slot.generation != handle.generation {
        return Err(SessionError {
            status: CK_BRIDGE_STATUS_INVALID_HANDLE,
            detail: CK_BRIDGE_DETAIL_STALE_GENERATION,
        });
    }
    if slot.owner_thread != Some(thread::current().id()) {
        return Err(SessionError {
            status: CK_BRIDGE_STATUS_INVALID_HANDLE,
            detail: CK_BRIDGE_DETAIL_FOREIGN_THREAD,
        });
    }
    Ok(())
}

static GLOBAL_SESSIONS: OnceLock<SessionTable> = OnceLock::new();

pub fn global_sessions() -> &'static SessionTable {
    GLOBAL_SESSIONS.get_or_init(SessionTable::new)
}
