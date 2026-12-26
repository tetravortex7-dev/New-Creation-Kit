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

fn ranges_overlap_u128(start_a: usize, len_a: u64, start_b: usize, len_b: usize) -> bool {
    if len_a == 0 || len_b == 0 {
        return false;
    }
    let a0 = start_a as u128;
    let a1 = a0 + (len_a as u128);
    let b0 = start_b as u128;
    let b1 = b0 + (len_b as u128);
    a0 < b1 && b0 < a1
}

#[allow(unsafe_code)]
unsafe fn validate_output_slot(output: *mut CkBridgeFirstChunkOutput) -> Result<(), u32> {
    if output.is_null() || !is_aligned(output) {
        return Err(CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    }
    let declared_size = unsafe { (*output).struct_size };
    if declared_size != size_of::<CkBridgeFirstChunkOutput>() as u32 {
        return Err(CK_BRIDGE_STATUS_ABI_MISMATCH);
    }
    Ok(())
}

#[allow(unsafe_code)]
unsafe fn write_output(
    output: *mut CkBridgeFirstChunkOutput,
    value: CkBridgeFirstChunkOutput,
) -> u32 {
    unsafe {
        output.write(value);
    }
    value.status
}

enum PreparedRead {
    Ready(CkBridgeFirstChunkInput),
    WritableError { status: u32, detail: u32 },
}

#[allow(unsafe_code)]
unsafe fn prepare_read_request(
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> Result<PreparedRead, u32> {
    unsafe { validate_output_slot(output) }?;

    if input.is_null() {
        return Ok(PreparedRead::WritableError {
            status: CK_BRIDGE_STATUS_INVALID_ARGUMENT,
            detail: CK_BRIDGE_DETAIL_NULL_INPUT,
        });
    }

    let input_addr = input as usize;
    let output_addr = output as usize;
    let input_len = size_of::<CkBridgeFirstChunkInput>() as u64;
    let output_len = size_of::<CkBridgeFirstChunkOutput>();

    if ranges_overlap_u128(input_addr, input_len, output_addr, output_len) {
        return Err(CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    }

    if !is_aligned(input) {
        return Ok(PreparedRead::WritableError {
            status: CK_BRIDGE_STATUS_INVALID_ARGUMENT,
            detail: CK_BRIDGE_DETAIL_MISALIGNED_POINTER,
        });
    }

    let declared_in_size = unsafe { (*input).struct_size };
    if (declared_in_size as u64) > input_len
        && ranges_overlap_u128(input_addr, declared_in_size as u64, output_addr, output_len)
    {
        return Err(CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    }
    if declared_in_size != input_len as u32 {
        return Ok(PreparedRead::WritableError {
            status: CK_BRIDGE_STATUS_ABI_MISMATCH,
            detail: CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH,
        });
    }

    let input_val = unsafe { *input };

    if !input_val.bytes.is_null()
        && input_val.bytes_len > 0
        && ranges_overlap_u128(
            input_val.bytes as usize,
            input_val.bytes_len,
            output_addr,
            output_len,
        )
    {
        return Err(CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    }

    Ok(PreparedRead::Ready(input_val))
}

#[allow(unsafe_code)]
unsafe fn execute_validated_read(
    input_val: CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> u32 {
    if input_val.abi_version != CK_BRIDGE_ABI_VERSION {
        return unsafe {
            write_output(
                output,
                CkBridgeFirstChunkOutput::with_error(
                    CK_BRIDGE_STATUS_ABI_MISMATCH,
                    CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH,
                ),
            )
        };
    }
    if input_val.reserved != 0 {
        return unsafe {
            write_output(
                output,
                CkBridgeFirstChunkOutput::with_error(
                    CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                    CK_BRIDGE_DETAIL_RESERVED_NONZERO,
                ),
            )
        };
    }
    if input_val.request_flags != 0 {
        return unsafe {
            write_output(
                output,
                CkBridgeFirstChunkOutput::with_error(
                    CK_BRIDGE_STATUS_UNSUPPORTED,
                    CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS,
                ),
            )
        };
    }

    if input_val.bytes_len > isize::MAX as u64 {
        return unsafe {
            write_output(
                output,
                CkBridgeFirstChunkOutput::with_error(
                    CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                    CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
                ),
            )
        };
    }

    let total_len = match usize::try_from(input_val.bytes_len) {
        Ok(len) => len,
        Err(_) => {
            return unsafe {
                write_output(
                    output,
                    CkBridgeFirstChunkOutput::with_error(
                        CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                        CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
                    ),
                )
            };
        }
    };

    let chunk_slice: &[u8] = if total_len == 0 {
        &[]
    } else {
        if input_val.bytes.is_null() {
            return unsafe {
                write_output(
                    output,
                    CkBridgeFirstChunkOutput::with_error(
                        CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                        CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN,
                    ),
                )
            };
        }
        let bytes_addr = input_val.bytes as usize;
        if bytes_addr.checked_add(total_len).is_none() {
            return unsafe {
                write_output(
                    output,
                    CkBridgeFirstChunkOutput::with_error(
                        CK_BRIDGE_STATUS_INVALID_ARGUMENT,
                        CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
                    ),
                )
            };
        }
        let read_len = total_len.min(CK_BRIDGE_FIRST_CHUNK_SIZE as usize);
        unsafe { slice::from_raw_parts(input_val.bytes, read_len) }
    };

    let result = extract_first_chunk_flags(chunk_slice);
    unsafe { write_output(output, result) }
}

#[allow(unsafe_code)]
pub unsafe fn run_catching_output<F>(output: *mut CkBridgeFirstChunkOutput, f: F) -> u32
where
    F: FnOnce() -> u32,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(status) => status,
        Err(_) => {
            if unsafe { validate_output_slot(output) }.is_ok() {
                unsafe {
                    write_output(
                        output,
                        CkBridgeFirstChunkOutput::with_error(
                            CK_BRIDGE_STATUS_FAULT,
                            CK_BRIDGE_DETAIL_PANIC_CAUGHT,
                        ),
                    )
                }
            } else {
                CK_BRIDGE_STATUS_FAULT
            }
        }
    }
}

#[allow(unsafe_code)]
#[no_mangle]
pub unsafe extern "C" fn ck_bridge_query_abi(out_info: *mut CkBridgeAbiInfo) -> u32 {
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
pub unsafe extern "C" fn ck_bridge_read_first_chunk_flags(
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> u32 {
    let prepared = match catch_unwind(AssertUnwindSafe(|| unsafe {
        prepare_read_request(input, output)
    })) {
        Ok(Ok(req)) => req,
        Ok(Err(status)) => return status,
        Err(_) => return CK_BRIDGE_STATUS_FAULT,
    };

    unsafe {
        run_catching_output(output, || match prepared {
            PreparedRead::WritableError { status, detail } => {
                write_output(output, CkBridgeFirstChunkOutput::with_error(status, detail))
            }
            PreparedRead::Ready(input_val) => execute_validated_read(input_val, output),
        })
    }
}

#[allow(unsafe_code)]
#[no_mangle]
pub unsafe extern "C" fn ck_bridge_session_open(
    config: *const CkBridgeSessionConfig,
    out_handle: *mut CkBridgeSessionHandle,
) -> u32 {
    match catch_unwind(AssertUnwindSafe(|| {
        if out_handle.is_null() || !is_aligned(out_handle) {
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }
        if config.is_null() {
            unsafe {
                out_handle.write(CkBridgeSessionHandle::invalid());
            }
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }

        let cfg_addr = config as usize;
        let out_addr = out_handle as usize;
        let cfg_len = size_of::<CkBridgeSessionConfig>() as u64;
        let out_len = size_of::<CkBridgeSessionHandle>();

        if ranges_overlap_u128(cfg_addr, cfg_len, out_addr, out_len) {
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }
        if !is_aligned(config) {
            unsafe {
                out_handle.write(CkBridgeSessionHandle::invalid());
            }
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }

        let declared_cfg_size = unsafe { (*config).struct_size };
        if (declared_cfg_size as u64) > cfg_len
            && ranges_overlap_u128(cfg_addr, declared_cfg_size as u64, out_addr, out_len)
        {
            return CK_BRIDGE_STATUS_INVALID_ARGUMENT;
        }
        if declared_cfg_size != cfg_len as u32 {
            unsafe {
                out_handle.write(CkBridgeSessionHandle::invalid());
            }
            return CK_BRIDGE_STATUS_ABI_MISMATCH;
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
pub unsafe extern "C" fn ck_bridge_session_read_first_chunk_flags(
    handle: CkBridgeSessionHandle,
    input: *const CkBridgeFirstChunkInput,
    output: *mut CkBridgeFirstChunkOutput,
) -> u32 {
    let prepared = match catch_unwind(AssertUnwindSafe(|| unsafe {
        prepare_read_request(input, output)
    })) {
        Ok(Ok(req)) => req,
        Ok(Err(status)) => return status,
        Err(_) => return CK_BRIDGE_STATUS_FAULT,
    };

    unsafe {
        run_catching_output(output, || {
            let _lease = match global_sessions().enter_call(handle) {
                Ok(lease) => lease,
                Err(err) => {
                    return write_output(
                        output,
                        CkBridgeFirstChunkOutput::with_error(err.status, err.detail),
                    );
                }
            };
            match prepared {
                PreparedRead::WritableError { status, detail } => {
                    write_output(output, CkBridgeFirstChunkOutput::with_error(status, detail))
                }
                PreparedRead::Ready(input_val) => execute_validated_read(input_val, output),
            }
        })
    }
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
