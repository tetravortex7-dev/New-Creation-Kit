use crate::abi::{
    CkBridgeAbiInfo, CkBridgeFirstChunkInput, CkBridgeFirstChunkOutput, CkBridgeSessionConfig,
    CkBridgeSessionHandle, CK_BRIDGE_ABI_VERSION, CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH,
    CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH, CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
    CK_BRIDGE_DETAIL_MISALIGNED_POINTER, CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN,
    CK_BRIDGE_DETAIL_NULL_INPUT, CK_BRIDGE_DETAIL_PANIC_CAUGHT, CK_BRIDGE_DETAIL_RESERVED_NONZERO,
    CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS, CK_BRIDGE_FIRST_CHUNK_SIZE, CK_BRIDGE_STATUS_ABI_MISMATCH,
    CK_BRIDGE_STATUS_FAULT, CK_BRIDGE_STATUS_INVALID_ARGUMENT, CK_BRIDGE_STATUS_OK,
    CK_BRIDGE_STATUS_UNSUPPORTED,
};
use crate::flags::extract_first_chunk_flags;
use crate::session::global_sessions;
use std::mem::{align_of, size_of};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::slice;

fn is_aligned<T>(ptr: *const T) -> bool {
    (ptr as usize) % align_of::<T>() == 0
}

fn ranges_overlap(start_a: usize, len_a: usize, start_b: usize, len_b: usize) -> Option<bool> {
    let end_a = start_a.checked_add(len_a)?;
    let end_b = start_b.checked_add(len_b)?;
    if len_a == 0 || len_b == 0 {
        return Some(false);
    }
    Some(start_a < end_b && start_b < end_a)
}

#[allow(unsafe_code)]
fn validate_output_slot(output: *mut CkBridgeFirstChunkOutput) -> Result<(), u32> {
    if output.is_null() || !is_aligned(output) {
        return Err(CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    }
    let declared_size = unsafe { (*output).struct_size };
    if declared_size != size_of::<CkBridgeFirstChunkOutput>() as u32 {
        return Err(CK_BRIDGE_STATUS_ABI_MISMATCH);
    }
    Ok(())
}

fn check_input_output_disjoint(
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> Result<(), u32> {
    if input.is_null() {
        return Ok(());
    }
    match ranges_overlap(
        input as usize,
        size_of::<CkBridgeFirstChunkInput>(),
        output as usize,
        size_of::<CkBridgeFirstChunkOutput>(),
    ) {
        Some(false) => Ok(()),
        Some(true) | None => Err(CK_BRIDGE_STATUS_INVALID_ARGUMENT),
    }
}

#[allow(unsafe_code)]
fn write_output(output: *mut CkBridgeFirstChunkOutput, value: CkBridgeFirstChunkOutput) -> u32 {
    unsafe {
        output.write(value);
    }
    value.status
}

#[allow(unsafe_code)]
fn read_first_chunk_flags_checked(
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> u32 {
    if let Err(status) = validate_output_slot(output) {
        return status;
    }
    if let Err(status) = check_input_output_disjoint(input, output) {
        return status;
    }

    if input.is_null() {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                CK_BRIDGE_DETAIL_NULL_INPUT,
            ),
        );
    }
    if !is_aligned(input) {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                CK_BRIDGE_DETAIL_MISALIGNED_POINTER,
            ),
        );
    }

    let output_addr = output as usize;
    let output_len = size_of::<CkBridgeFirstChunkOutput>();
    let input_val = unsafe { *input };

    if input_val.abi_version != CK_BRIDGE_ABI_VERSION {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_ABI_MISMATCH,
                CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH,
            ),
        );
    }
    if input_val.struct_size != size_of::<CkBridgeFirstChunkInput>() as u32 {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_ABI_MISMATCH,
                CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH,
            ),
        );
    }
    if input_val.reserved != 0 {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                CK_BRIDGE_DETAIL_RESERVED_NONZERO,
            ),
        );
    }
    if input_val.request_flags != 0 {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_UNSUPPORTED,
                CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS,
            ),
        );
    }

    if input_val.bytes_len > isize::MAX as u64 {
        return write_output(
            output,
            CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
            ),
        );
    }

    let total_len = match usize::try_from(input_val.bytes_len) {
        Ok(len) => len,
        Err(_) => {
            return write_output(
                output,
                CkBridgeFirstChunkOutput::with_error(
                    CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                    CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
                ),
            );
        }
    };

    let chunk_slice: &[u8] = if total_len == 0 {
        &[]
    } else {
        if input_val.bytes.is_null() {
            return write_output(
                output,
                CkBridgeFirstChunkOutput::with_error(
                    CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                    CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN,
                ),
            );
        }
        let bytes_addr = input_val.bytes as usize;
        match ranges_overlap(bytes_addr, total_len, output_addr, output_len) {
            Some(false) => {}
            Some(true) => return CK_BRIDGE_STATUS_INVALID_ARGUMENT,
            None => {
                return write_output(
                    output,
                    CkBridgeFirstChunkOutput::with_error(
                        CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                        CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
                    ),
                );
            }
        }
        let read_len = total_len.min(CK_BRIDGE_FIRST_CHUNK_SIZE as usize);
        unsafe { slice::from_raw_parts(input_val.bytes, read_len) }
    };

    let result = extract_first_chunk_flags(chunk_slice);
    write_output(output, result)
}

pub fn run_catching_output<F>(output: *mut CkBridgeFirstChunkOutput, f: F) -> u32
where
    F: FnOnce() -> u32,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(status) => status,
        Err(_) => {
            if validate_output_slot(output).is_ok() {
                write_output(
                    output,
                    CkBridgeFirstChunkOutput::with_error(
                        CK_BRIDGE_STATUS_FAULT,
                        CK_BRIDGE_DETAIL_PANIC_CAUGHT,
                    ),
                )
            } else {
                CK_BRIDGE_STATUS_FAULT
            }
        }
    }
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn ck_bridge_query_abi(out_info: *mut CkBridgeAbiInfo) -> u32 {
    match catch_unwind(AssertUnwindSafe(|| {
        if out_info.is_null() || !is_aligned(out_info) {
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }
        let declared_size = unsafe { (*out_info).struct_size };
        if declared_size != size_of::<CkBridgeAbiInfo>() as u32 {
            return CK_BRIDGE_STATUS_ABI_MISMATCH;
        }
        unsafe {
            out_info.write(CkBridgeAbiInfo::current());
        }
        CK_BRIDGE_STATUS_OK
    })) {
        Ok(status) => status,
        Err(_) => CK_BRIDGE_STATUS_FAULT,
    }
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn ck_bridge_read_first_chunk_flags(
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> u32 {
    run_catching_output(output, || read_first_chunk_flags_checked(input, output))
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn ck_bridge_session_open(
    config: *const CkBridgeSessionConfig,
    out_handle: *mut CkBridgeSessionHandle,
) -> u32 {
    match catch_unwind(AssertUnwindSafe(|| {
        if out_handle.is_null() || !is_aligned(out_handle) {
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }
        if config.is_null() || !is_aligned(config) {
            unsafe {
                out_handle.write(CkBridgeSessionHandle::invalid());
            }
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }
        match ranges_overlap(
            config as usize,
            size_of::<CkBridgeSessionConfig>(),
            out_handle as usize,
            size_of::<CkBridgeSessionHandle>(),
        ) {
            Some(false) => {}
            Some(true) | None => return CK_BRIDGE_STATUS_INVALID_ARGUMENT,
        }
        let cfg = unsafe { *config };
        match global_sessions().open(cfg) {
            Ok(handle) => {
                unsafe {
                    out_handle.write(handle);
                }
                CK_BRIDGE_STATUS_OK
            }
            Err(err) => {
                unsafe {
                    out_handle.write(CkBridgeSessionHandle::invalid());
                }
                err.status
            }
        }
    })) {
        Ok(status) => status,
        Err(_) => CK_BRIDGE_STATUS_FAULT,
    }
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn ck_bridge_session_read_first_chunk_flags(
    handle: CkBridgeSessionHandle,
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> u32 {
    run_catching_output(output, || {
        if let Err(status) = validate_output_slot(output) {
            return status;
        }
        if let Err(status) = check_input_output_disjoint(input, output) {
            return status;
        }
        let _lease = match global_sessions().enter_call(handle) {
            Ok(lease) => lease,
            Err(err) => {
                return write_output(
                    output,
                    CkBridgeFirstChunkOutput::with_error(err.status, err.detail),
                );
            }
        };
        read_first_chunk_flags_checked(input, output)
    })
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn ck_bridge_session_close(handle: CkBridgeSessionHandle) -> u32 {
    match catch_unwind(AssertUnwindSafe(|| match global_sessions().close(handle) {
        Ok(()) => CK_BRIDGE_STATUS_OK,
        Err(err) => err.status,
    })) {
        Ok(status) => status,
        Err(_) => CK_BRIDGE_STATUS_FAULT,
    }
}
