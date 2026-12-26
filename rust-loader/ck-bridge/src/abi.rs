use std::mem::{align_of, offset_of, size_of};

pub const CK_BRIDGE_ABI_VERSION_MAJOR: u16 = 1;
pub const CK_BRIDGE_ABI_VERSION_MINOR: u16 = 0;
pub const CK_BRIDGE_ABI_VERSION: u32 =
    ((CK_BRIDGE_ABI_VERSION_MAJOR as u32) << 16) | (CK_BRIDGE_ABI_VERSION_MINOR as u32);

pub const CK_BRIDGE_FIRST_CHUNK_SIZE: u32 = ck_format::RECORD_HEADER_SIZE as u32;

pub const CK_BRIDGE_CAP_FIRST_CHUNK_FLAGS: u32 = 1 << 0;
pub const CK_BRIDGE_CAP_SESSION_LIFECYCLE: u32 = 1 << 1;
pub const CK_BRIDGE_CAPABILITIES_SUPPORTED: u32 =
    CK_BRIDGE_CAP_FIRST_CHUNK_FLAGS | CK_BRIDGE_CAP_SESSION_LIFECYCLE;

pub const CK_BRIDGE_FLAG_ESM: u32 = ck_format::FILE_FLAG_ESM;
pub const CK_BRIDGE_FLAG_CHECKED: u32 = 0x0000_0004;
pub const CK_BRIDGE_FLAG_ACTIVE: u32 = 0x0000_0008;
pub const CK_BRIDGE_FLAG_LOCALIZED: u32 = ck_format::FILE_FLAG_LOCALIZED;
pub const CK_BRIDGE_FLAG_ESL: u32 = ck_format::FILE_FLAG_ESL;
pub const CK_BRIDGE_KNOWN_TES4_FLAGS_MASK: u32 = ck_format::KNOWN_TES4_FILE_FLAGS_MASK;
pub const CK_BRIDGE_KNOWN_CKPE_FLAGS_MASK: u32 = CK_BRIDGE_FLAG_ESM
    | CK_BRIDGE_FLAG_CHECKED
    | CK_BRIDGE_FLAG_ACTIVE
    | CK_BRIDGE_FLAG_LOCALIZED
    | CK_BRIDGE_FLAG_ESL;

pub const CK_BRIDGE_MODE_DISABLED: u32 = 0;
pub const CK_BRIDGE_MODE_VERIFY_SHADOW: u32 = 1;
pub const CK_BRIDGE_MODE_CONSUME: u32 = 2;

pub const CK_BRIDGE_STATUS_OK: u32 = 0;
pub const CK_BRIDGE_STATUS_INVALID_ARGUMENT: u32 = 1;
pub const CK_BRIDGE_STATUS_ABI_MISMATCH: u32 = 2;
pub const CK_BRIDGE_STATUS_UNSUPPORTED: u32 = 3;
pub const CK_BRIDGE_STATUS_MALFORMED: u32 = 4;
pub const CK_BRIDGE_STATUS_STALE_SOURCE: u32 = 5;
pub const CK_BRIDGE_STATUS_CANCELLED: u32 = 6;
pub const CK_BRIDGE_STATUS_BUDGET_EXCEEDED: u32 = 7;
pub const CK_BRIDGE_STATUS_FAULT: u32 = 8;
pub const CK_BRIDGE_STATUS_INVALID_HANDLE: u32 = 9;
pub const CK_BRIDGE_STATUS_REENTRANT_CALL: u32 = 10;

pub const CK_BRIDGE_DETAIL_NONE: u32 = 0;
pub const CK_BRIDGE_DETAIL_NULL_INPUT: u32 = 1;
pub const CK_BRIDGE_DETAIL_NULL_OUTPUT: u32 = 2;
pub const CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN: u32 = 3;
pub const CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH: u32 = 4;
pub const CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH: u32 = 5;
pub const CK_BRIDGE_DETAIL_OUTPUT_SIZE_MISMATCH: u32 = 6;
pub const CK_BRIDGE_DETAIL_BUFFER_OVERLAP: u32 = 7;
pub const CK_BRIDGE_DETAIL_SHORT_CHUNK: u32 = 8;
pub const CK_BRIDGE_DETAIL_RESERVED_NONZERO: u32 = 9;
pub const CK_BRIDGE_DETAIL_LENGTH_OVERFLOW: u32 = 10;
pub const CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS: u32 = 11;
pub const CK_BRIDGE_DETAIL_PANIC_CAUGHT: u32 = 12;
pub const CK_BRIDGE_DETAIL_CLOSED_SESSION: u32 = 13;
pub const CK_BRIDGE_DETAIL_STALE_GENERATION: u32 = 14;
pub const CK_BRIDGE_DETAIL_REENTRANT: u32 = 15;
pub const CK_BRIDGE_DETAIL_FOREIGN_THREAD: u32 = 16;
pub const CK_BRIDGE_DETAIL_UNSUPPORTED_MODE: u32 = 17;
pub const CK_BRIDGE_DETAIL_SESSION_DISABLED: u32 = 18;
pub const CK_BRIDGE_DETAIL_SESSION_CAPACITY: u32 = 19;
pub const CK_BRIDGE_DETAIL_MISALIGNED_POINTER: u32 = 20;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CkBridgeAbiInfo {
    pub abi_version: u32,
    pub struct_size: u32,
    pub first_chunk_size: u32,
    pub capabilities: u32,
    pub input_struct_size: u32,
    pub output_struct_size: u32,
    pub session_config_size: u32,
    pub session_handle_size: u32,
}

impl CkBridgeAbiInfo {
    pub const fn current() -> Self {
        Self {
            abi_version: CK_BRIDGE_ABI_VERSION,
            struct_size: size_of::<Self>() as u32,
            first_chunk_size: CK_BRIDGE_FIRST_CHUNK_SIZE,
            capabilities: CK_BRIDGE_CAPABILITIES_SUPPORTED,
            input_struct_size: size_of::<CkBridgeFirstChunkInput>() as u32,
            output_struct_size: size_of::<CkBridgeFirstChunkOutput>() as u32,
            session_config_size: size_of::<CkBridgeSessionConfig>() as u32,
            session_handle_size: size_of::<CkBridgeSessionHandle>() as u32,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CkBridgeFirstChunkInput {
    pub abi_version: u32,
    pub struct_size: u32,
    pub bytes: *const u8,
    pub bytes_len: u64,
    pub request_flags: u32,
    pub reserved: u32,
}

impl CkBridgeFirstChunkInput {
    pub const fn new(bytes: *const u8, bytes_len: u64) -> Self {
        Self {
            abi_version: CK_BRIDGE_ABI_VERSION,
            struct_size: size_of::<Self>() as u32,
            bytes,
            bytes_len,
            request_flags: 0,
            reserved: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CkBridgeFirstChunkOutput {
    pub abi_version: u32,
    pub struct_size: u32,
    pub status: u32,
    pub detail: u32,
    pub raw_flags: u32,
    pub known_flags: u32,
    pub unknown_flags: u32,
    pub bytes_consumed: u32,
    pub tag: [u8; 4],
    pub is_tes4_tag: u8,
    pub has_esm_flag: u8,
    pub has_esl_flag: u8,
    pub has_localized_flag: u8,
}

impl CkBridgeFirstChunkOutput {
    pub const fn empty() -> Self {
        Self {
            abi_version: CK_BRIDGE_ABI_VERSION,
            struct_size: size_of::<Self>() as u32,
            status: CK_BRIDGE_STATUS_OK,
            detail: CK_BRIDGE_DETAIL_NONE,
            raw_flags: 0,
            known_flags: 0,
            unknown_flags: 0,
            bytes_consumed: 0,
            tag: [0; 4],
            is_tes4_tag: 0,
            has_esm_flag: 0,
            has_esl_flag: 0,
            has_localized_flag: 0,
        }
    }

    pub const fn with_error(status: u32, detail: u32) -> Self {
        Self {
            abi_version: CK_BRIDGE_ABI_VERSION,
            struct_size: size_of::<Self>() as u32,
            status,
            detail,
            raw_flags: 0,
            known_flags: 0,
            unknown_flags: 0,
            bytes_consumed: 0,
            tag: [0; 4],
            is_tes4_tag: 0,
            has_esm_flag: 0,
            has_esl_flag: 0,
            has_localized_flag: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CkBridgeSessionConfig {
    pub abi_version: u32,
    pub struct_size: u32,
    pub mode: u32,
    pub reserved: u32,
}

impl CkBridgeSessionConfig {
    pub const fn new(mode: u32) -> Self {
        Self {
            abi_version: CK_BRIDGE_ABI_VERSION,
            struct_size: size_of::<Self>() as u32,
            mode,
            reserved: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CkBridgeSessionHandle {
    pub slot: u32,
    pub generation: u32,
}

impl CkBridgeSessionHandle {
    pub const fn invalid() -> Self {
        Self {
            slot: 0,
            generation: 0,
        }
    }
}

const _: () = {
    assert!(size_of::<CkBridgeAbiInfo>() == 32);
    assert!(align_of::<CkBridgeAbiInfo>() == 4);
    assert!(offset_of!(CkBridgeAbiInfo, abi_version) == 0);
    assert!(offset_of!(CkBridgeAbiInfo, struct_size) == 4);
    assert!(offset_of!(CkBridgeAbiInfo, first_chunk_size) == 8);
    assert!(offset_of!(CkBridgeAbiInfo, capabilities) == 12);
    assert!(offset_of!(CkBridgeAbiInfo, input_struct_size) == 16);
    assert!(offset_of!(CkBridgeAbiInfo, output_struct_size) == 20);
    assert!(offset_of!(CkBridgeAbiInfo, session_config_size) == 24);
    assert!(offset_of!(CkBridgeAbiInfo, session_handle_size) == 28);

    assert!(size_of::<CkBridgeFirstChunkOutput>() == 40);
    assert!(align_of::<CkBridgeFirstChunkOutput>() == 4);
    assert!(offset_of!(CkBridgeFirstChunkOutput, abi_version) == 0);
    assert!(offset_of!(CkBridgeFirstChunkOutput, struct_size) == 4);
    assert!(offset_of!(CkBridgeFirstChunkOutput, status) == 8);
    assert!(offset_of!(CkBridgeFirstChunkOutput, detail) == 12);
    assert!(offset_of!(CkBridgeFirstChunkOutput, raw_flags) == 16);
    assert!(offset_of!(CkBridgeFirstChunkOutput, known_flags) == 20);
    assert!(offset_of!(CkBridgeFirstChunkOutput, unknown_flags) == 24);
    assert!(offset_of!(CkBridgeFirstChunkOutput, bytes_consumed) == 28);
    assert!(offset_of!(CkBridgeFirstChunkOutput, tag) == 32);
    assert!(offset_of!(CkBridgeFirstChunkOutput, is_tes4_tag) == 36);
    assert!(offset_of!(CkBridgeFirstChunkOutput, has_esm_flag) == 37);
    assert!(offset_of!(CkBridgeFirstChunkOutput, has_esl_flag) == 38);
    assert!(offset_of!(CkBridgeFirstChunkOutput, has_localized_flag) == 39);

    assert!(size_of::<CkBridgeSessionConfig>() == 16);
    assert!(align_of::<CkBridgeSessionConfig>() == 4);
    assert!(offset_of!(CkBridgeSessionConfig, abi_version) == 0);
    assert!(offset_of!(CkBridgeSessionConfig, struct_size) == 4);
    assert!(offset_of!(CkBridgeSessionConfig, mode) == 8);
    assert!(offset_of!(CkBridgeSessionConfig, reserved) == 12);

    assert!(size_of::<CkBridgeSessionHandle>() == 8);
    assert!(align_of::<CkBridgeSessionHandle>() == 4);
    assert!(offset_of!(CkBridgeSessionHandle, slot) == 0);
    assert!(offset_of!(CkBridgeSessionHandle, generation) == 4);
};

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<CkBridgeFirstChunkInput>() == 32);
    assert!(align_of::<CkBridgeFirstChunkInput>() == 8);
    assert!(offset_of!(CkBridgeFirstChunkInput, abi_version) == 0);
    assert!(offset_of!(CkBridgeFirstChunkInput, struct_size) == 4);
    assert!(offset_of!(CkBridgeFirstChunkInput, bytes) == 8);
    assert!(offset_of!(CkBridgeFirstChunkInput, bytes_len) == 16);
    assert!(offset_of!(CkBridgeFirstChunkInput, request_flags) == 24);
    assert!(offset_of!(CkBridgeFirstChunkInput, reserved) == 28);
};
