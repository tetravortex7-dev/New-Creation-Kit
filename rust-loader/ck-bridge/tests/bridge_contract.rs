use ck_bridge::{
    ck_bridge_query_abi, ck_bridge_read_first_chunk_flags, ck_bridge_session_close,
    ck_bridge_session_open, ck_bridge_session_read_first_chunk_flags, extract_first_chunk_flags,
    run_catching_output, CkBridgeAbiInfo, CkBridgeFirstChunkInput, CkBridgeFirstChunkOutput,
    CkBridgeSessionConfig, CkBridgeSessionHandle, SessionTable, CK_BRIDGE_ABI_VERSION,
    CK_BRIDGE_CAPABILITIES_SUPPORTED, CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH,
    CK_BRIDGE_DETAIL_CLOSED_SESSION, CK_BRIDGE_DETAIL_FOREIGN_THREAD,
    CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH, CK_BRIDGE_DETAIL_LENGTH_OVERFLOW,
    CK_BRIDGE_DETAIL_MISALIGNED_POINTER, CK_BRIDGE_DETAIL_NONE,
    CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN, CK_BRIDGE_DETAIL_NULL_INPUT,
    CK_BRIDGE_DETAIL_PANIC_CAUGHT, CK_BRIDGE_DETAIL_REENTRANT, CK_BRIDGE_DETAIL_RESERVED_NONZERO,
    CK_BRIDGE_DETAIL_SESSION_DISABLED, CK_BRIDGE_DETAIL_SHORT_CHUNK,
    CK_BRIDGE_DETAIL_STALE_GENERATION, CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS,
    CK_BRIDGE_DETAIL_UNSUPPORTED_MODE, CK_BRIDGE_FIRST_CHUNK_SIZE, CK_BRIDGE_FLAG_ACTIVE,
    CK_BRIDGE_FLAG_CHECKED, CK_BRIDGE_FLAG_ESL, CK_BRIDGE_FLAG_ESM, CK_BRIDGE_FLAG_LOCALIZED,
    CK_BRIDGE_KNOWN_TES4_FLAGS_MASK, CK_BRIDGE_MODE_CONSUME, CK_BRIDGE_MODE_DISABLED,
    CK_BRIDGE_MODE_VERIFY_SHADOW, CK_BRIDGE_STATUS_ABI_MISMATCH, CK_BRIDGE_STATUS_BUDGET_EXCEEDED,
    CK_BRIDGE_STATUS_FAULT, CK_BRIDGE_STATUS_INVALID_ARGUMENT, CK_BRIDGE_STATUS_INVALID_HANDLE,
    CK_BRIDGE_STATUS_MALFORMED, CK_BRIDGE_STATUS_OK, CK_BRIDGE_STATUS_REENTRANT_CALL,
    CK_BRIDGE_STATUS_UNSUPPORTED, MAX_SESSIONS,
};
use std::mem::{align_of, offset_of, size_of};
use std::ptr;
use std::thread;

fn make_chunk(tag: [u8; 4], size: u32, flags: u32, form_id: u32) -> [u8; 24] {
    let mut buf = [0u8; 24];
    buf[0..4].copy_from_slice(&tag);
    buf[4..8].copy_from_slice(&size.to_le_bytes());
    buf[8..12].copy_from_slice(&flags.to_le_bytes());
    buf[12..16].copy_from_slice(&form_id.to_le_bytes());
    buf[16..18].copy_from_slice(&0x1234u16.to_le_bytes());
    buf[18..20].copy_from_slice(&0x5678u16.to_le_bytes());
    buf[20..22].copy_from_slice(&131u16.to_le_bytes());
    buf[22..24].copy_from_slice(&0xABCDu16.to_le_bytes());
    buf
}

fn c_style_reference_get_type_file_flags(bytes: &[u8]) -> u32 {
    if bytes.len() < 24 {
        return 0;
    }
    u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]])
}

fn sentinel_output() -> CkBridgeFirstChunkOutput {
    CkBridgeFirstChunkOutput {
        abi_version: 0x1122_3344,
        struct_size: size_of::<CkBridgeFirstChunkOutput>() as u32,
        status: 0x5566_7788,
        detail: 0x99AA_BBCC,
        raw_flags: 0xDEAD_BEEF,
        known_flags: 0x1357_2468,
        unknown_flags: 0x8642_7531,
        bytes_consumed: 0xCAFE_BABE,
        tag: [0xA1, 0xB2, 0xC3, 0xD4],
        is_tes4_tag: 0x71,
        has_esm_flag: 0x72,
        has_esl_flag: 0x73,
        has_localized_flag: 0x74,
    }
}

#[test]
fn query_abi_reports_exact_sizes_and_rejects_mismatch() {
    let mut info = CkBridgeAbiInfo {
        abi_version: 0,
        struct_size: size_of::<CkBridgeAbiInfo>() as u32,
        first_chunk_size: 0,
        capabilities: 0,
        input_struct_size: 0,
        output_struct_size: 0,
        session_config_size: 0,
        session_handle_size: 0,
    };
    let status = unsafe { ck_bridge_query_abi(&mut info) };
    assert_eq!(status, CK_BRIDGE_STATUS_OK);
    assert_eq!(info.abi_version, CK_BRIDGE_ABI_VERSION);
    assert_eq!(info.struct_size, 32);
    assert_eq!(info.first_chunk_size, CK_BRIDGE_FIRST_CHUNK_SIZE);
    assert_eq!(info.capabilities, CK_BRIDGE_CAPABILITIES_SUPPORTED);
    assert_eq!(
        info.input_struct_size,
        size_of::<CkBridgeFirstChunkInput>() as u32
    );
    assert_eq!(info.output_struct_size, 40);
    assert_eq!(info.session_config_size, 16);
    assert_eq!(info.session_handle_size, 8);

    assert_eq!(
        unsafe { ck_bridge_query_abi(ptr::null_mut()) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );

    let mut bad_size = info;
    bad_size.struct_size = 28;
    assert_eq!(
        unsafe { ck_bridge_query_abi(&mut bad_size) },
        CK_BRIDGE_STATUS_ABI_MISMATCH
    );
}

#[test]
fn abi_layout_sizes_alignments_and_offsets_are_fixed() {
    assert_eq!(size_of::<CkBridgeAbiInfo>(), 32);
    assert_eq!(align_of::<CkBridgeAbiInfo>(), 4);
    assert_eq!(offset_of!(CkBridgeAbiInfo, session_handle_size), 28);

    assert_eq!(size_of::<CkBridgeFirstChunkOutput>(), 40);
    assert_eq!(align_of::<CkBridgeFirstChunkOutput>(), 4);
    assert_eq!(offset_of!(CkBridgeFirstChunkOutput, raw_flags), 16);
    assert_eq!(offset_of!(CkBridgeFirstChunkOutput, tag), 32);
    assert_eq!(offset_of!(CkBridgeFirstChunkOutput, has_localized_flag), 39);

    assert_eq!(size_of::<CkBridgeSessionConfig>(), 16);
    assert_eq!(align_of::<CkBridgeSessionConfig>(), 4);
    assert_eq!(size_of::<CkBridgeSessionHandle>(), 8);
    assert_eq!(align_of::<CkBridgeSessionHandle>(), 4);

    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(size_of::<CkBridgeFirstChunkInput>(), 32);
        assert_eq!(align_of::<CkBridgeFirstChunkInput>(), 8);
        assert_eq!(offset_of!(CkBridgeFirstChunkInput, bytes), 8);
        assert_eq!(offset_of!(CkBridgeFirstChunkInput, bytes_len), 16);
        assert_eq!(offset_of!(CkBridgeFirstChunkInput, reserved), 28);
    }
}

#[test]
fn flags_match_ckpe_for_known_unknown_and_esm_esl_combinations() {
    let cases = [
        0u32,
        CK_BRIDGE_FLAG_ESM,
        CK_BRIDGE_FLAG_ESL,
        CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL,
        CK_BRIDGE_FLAG_LOCALIZED,
        CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_LOCALIZED | CK_BRIDGE_FLAG_ESL,
        CK_BRIDGE_FLAG_CHECKED | CK_BRIDGE_FLAG_ACTIVE,
        0x0004_0000,
        0x8000_0000,
        0xDEAD_BEEF,
        0xFFFF_FFFF,
        CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL | 0xA5A5_0000,
    ];

    for flags in cases {
        let chunk = make_chunk(*b"TES4", 18, flags, 0);
        let input = CkBridgeFirstChunkInput::new(chunk.as_ptr(), chunk.len() as u64);
        let mut output = CkBridgeFirstChunkOutput::empty();
        let status = unsafe { ck_bridge_read_first_chunk_flags(&input, &mut output) };

        assert_eq!(status, CK_BRIDGE_STATUS_OK);
        assert_eq!(output.status, CK_BRIDGE_STATUS_OK);
        assert_eq!(output.detail, CK_BRIDGE_DETAIL_NONE);
        assert_eq!(
            output.raw_flags,
            c_style_reference_get_type_file_flags(&chunk)
        );
        assert_eq!(output.raw_flags, flags);
        assert_eq!(output.known_flags, flags & CK_BRIDGE_KNOWN_TES4_FLAGS_MASK);
        assert_eq!(
            output.unknown_flags,
            flags & !CK_BRIDGE_KNOWN_TES4_FLAGS_MASK
        );
        assert_eq!(output.bytes_consumed, 24);
        assert_eq!(output.tag, *b"TES4");
        assert_eq!(output.is_tes4_tag, 1);
        assert_eq!(
            output.has_esm_flag,
            u8::from((flags & CK_BRIDGE_FLAG_ESM) != 0)
        );
        assert_eq!(
            output.has_esl_flag,
            u8::from((flags & CK_BRIDGE_FLAG_ESL) != 0)
        );
        assert_eq!(
            output.has_localized_flag,
            u8::from((flags & CK_BRIDGE_FLAG_LOCALIZED) != 0)
        );
    }
}

#[test]
fn short_chunks_return_malformed_and_zero_flags() {
    let full = make_chunk(*b"TES4", 18, CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL, 0);
    for len in 0..24usize {
        let ptr = if len == 0 { ptr::null() } else { full.as_ptr() };
        let input = CkBridgeFirstChunkInput::new(ptr, len as u64);
        let mut output = CkBridgeFirstChunkOutput::empty();
        output.raw_flags = 0x1234_5678;
        let status = unsafe { ck_bridge_read_first_chunk_flags(&input, &mut output) };

        assert_eq!(status, CK_BRIDGE_STATUS_MALFORMED);
        assert_eq!(output.status, CK_BRIDGE_STATUS_MALFORMED);
        assert_eq!(output.detail, CK_BRIDGE_DETAIL_SHORT_CHUNK);
        assert_eq!(output.raw_flags, 0);
        assert_eq!(
            output.raw_flags,
            c_style_reference_get_type_file_flags(&full[..len])
        );
        assert_eq!(output.known_flags, 0);
        assert_eq!(output.unknown_flags, 0);
        assert_eq!(output.bytes_consumed, 0);
        assert_eq!(output.tag, [0; 4]);
        assert_eq!(output.is_tes4_tag, 0);
    }
}

#[test]
fn foreign_tags_preserve_exact_flags_without_whole_file_tes4_validation() {
    let foreign_tags = [*b"GRUP", *b"REFR", *b"FAKE", [0, 0, 0, 0], [0xFF; 4]];
    let flags = CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL | 0x55AA_0000;
    for tag in foreign_tags {
        let chunk = make_chunk(tag, 0xFFFF_FFFF, flags, 0xDEAD_BEEF);
        let input = CkBridgeFirstChunkInput::new(chunk.as_ptr(), chunk.len() as u64);
        let mut output = CkBridgeFirstChunkOutput::empty();
        let status = unsafe { ck_bridge_read_first_chunk_flags(&input, &mut output) };

        assert_eq!(status, CK_BRIDGE_STATUS_OK);
        assert_eq!(output.raw_flags, flags);
        assert_eq!(
            output.raw_flags,
            c_style_reference_get_type_file_flags(&chunk)
        );
        assert_eq!(output.tag, tag);
        assert_eq!(output.is_tes4_tag, 0);
        assert_eq!(output.has_esm_flag, 1);
        assert_eq!(output.has_esl_flag, 1);
        assert_eq!(output.bytes_consumed, 24);
    }
}

#[test]
fn extra_trailing_garbage_is_not_parsed() {
    let mut buf = [0xCCu8; 64];
    let chunk = make_chunk(*b"TES4", 999_999, CK_BRIDGE_FLAG_ESL | 0x0010_0000, 0);
    buf[..24].copy_from_slice(&chunk);

    let input = CkBridgeFirstChunkInput::new(buf.as_ptr(), buf.len() as u64);
    let mut output = CkBridgeFirstChunkOutput::empty();
    let status = unsafe { ck_bridge_read_first_chunk_flags(&input, &mut output) };

    assert_eq!(status, CK_BRIDGE_STATUS_OK);
    assert_eq!(output.raw_flags, CK_BRIDGE_FLAG_ESL | 0x0010_0000);
    assert_eq!(output.bytes_consumed, 24);
    assert_eq!(output.is_tes4_tag, 1);
}

#[test]
fn abi_validation_checks_null_size_version_reserved_flags_overflow_alignment_and_overlap() {
    let chunk = make_chunk(*b"TES4", 0, CK_BRIDGE_FLAG_ESM, 0);
    let valid_input = CkBridgeFirstChunkInput::new(chunk.as_ptr(), 24);

    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&valid_input, ptr::null_mut()) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );

    let mut wrong_out_size = CkBridgeFirstChunkOutput::empty();
    wrong_out_size.struct_size = 36;
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&valid_input, &mut wrong_out_size) },
        CK_BRIDGE_STATUS_ABI_MISMATCH
    );

    let mut out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(ptr::null(), &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_NULL_INPUT);

    let mut bad_ver = valid_input;
    bad_ver.abi_version = 0x0002_0000;
    out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_ver, &mut out) },
        CK_BRIDGE_STATUS_ABI_MISMATCH
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH);

    let mut bad_in_size = valid_input;
    bad_in_size.struct_size = 16;
    out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_in_size, &mut out) },
        CK_BRIDGE_STATUS_ABI_MISMATCH
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH);

    let mut bad_reserved = valid_input;
    bad_reserved.reserved = 1;
    out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_reserved, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_RESERVED_NONZERO);

    let mut bad_req_flags = valid_input;
    bad_req_flags.request_flags = 1;
    out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_req_flags, &mut out) },
        CK_BRIDGE_STATUS_UNSUPPORTED
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS);

    let null_bytes = CkBridgeFirstChunkInput::new(ptr::null(), 24);
    out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&null_bytes, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN);

    #[repr(C)]
    struct OrderedOutThenChunk {
        out: CkBridgeFirstChunkOutput,
        chunk: [u8; 24],
    }
    let mut ordered = OrderedOutThenChunk {
        out: CkBridgeFirstChunkOutput::empty(),
        chunk,
    };
    let huge_len = CkBridgeFirstChunkInput::new(ordered.chunk.as_ptr(), u64::MAX);
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&huge_len, &mut ordered.out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(ordered.out.detail, CK_BRIDGE_DETAIL_LENGTH_OVERFLOW);

    let mut overlap_out = sentinel_output();
    let expected_unchanged = overlap_out;
    let overlap_bytes = CkBridgeFirstChunkInput::new(
        (&overlap_out as *const CkBridgeFirstChunkOutput).cast::<u8>(),
        24,
    );
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&overlap_bytes, &mut overlap_out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(overlap_out, expected_unchanged);

    let raw_buf = [0u64; 8];
    let misaligned_ptr =
        unsafe { raw_buf.as_ptr().cast::<u8>().add(1) }.cast::<CkBridgeFirstChunkInput>();
    out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(misaligned_ptr, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_MISALIGNED_POINTER);

    let mut aligned_out = sentinel_output();
    let expected_aligned = aligned_out;
    let aliased_in =
        (&aligned_out as *const CkBridgeFirstChunkOutput).cast::<CkBridgeFirstChunkInput>();
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(aliased_in, &mut aligned_out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(aligned_out, expected_aligned);
}

#[test]
fn overlap_never_writes_output_even_with_invalid_config_version_reserved_flags_or_session() {
    let mut out = sentinel_output();
    let expected = out;
    let out_bytes_ptr = (&out as *const CkBridgeFirstChunkOutput).cast::<u8>();

    let mut bad_version_overlap = CkBridgeFirstChunkInput::new(out_bytes_ptr, 24);
    bad_version_overlap.abi_version = 0x0009_0000;
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_version_overlap, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    let mut bad_reserved_overlap = CkBridgeFirstChunkInput::new(out_bytes_ptr, 24);
    bad_reserved_overlap.reserved = 0xBEEF;
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_reserved_overlap, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    let mut bad_req_flags_overlap = CkBridgeFirstChunkInput::new(out_bytes_ptr, 24);
    bad_req_flags_overlap.request_flags = 0x0001;
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&bad_req_flags_overlap, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    let huge_overlap = CkBridgeFirstChunkInput::new(out_bytes_ptr, u64::MAX);
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&huge_overlap, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    let partial_tail_ptr = unsafe { out_bytes_ptr.add(39) };
    let partial_overlap = CkBridgeFirstChunkInput::new(partial_tail_ptr, 1);
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&partial_overlap, &mut out) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    #[repr(C)]
    struct AdjacentInOut {
        input: CkBridgeFirstChunkInput,
        output: CkBridgeFirstChunkOutput,
    }
    let mut adj = AdjacentInOut {
        input: CkBridgeFirstChunkInput::new(ptr::null(), 0),
        output: sentinel_output(),
    };
    adj.input.struct_size = (size_of::<CkBridgeFirstChunkInput>() + 8) as u32;
    let adj_expected = adj.output;
    assert_eq!(
        unsafe { ck_bridge_read_first_chunk_flags(&adj.input, &mut adj.output) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(adj.output, adj_expected);

    let invalid_handle = CkBridgeSessionHandle::invalid();
    assert_eq!(
        unsafe {
            ck_bridge_session_read_first_chunk_flags(invalid_handle, &bad_version_overlap, &mut out)
        },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    let disabled_cfg = CkBridgeSessionConfig::new(CK_BRIDGE_MODE_DISABLED);
    let mut disabled_handle = CkBridgeSessionHandle::invalid();
    assert_eq!(
        unsafe { ck_bridge_session_open(&disabled_cfg, &mut disabled_handle) },
        CK_BRIDGE_STATUS_OK
    );
    assert_eq!(
        unsafe {
            ck_bridge_session_read_first_chunk_flags(disabled_handle, &partial_overlap, &mut out)
        },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);
    assert_eq!(
        ck_bridge_session_close(disabled_handle),
        CK_BRIDGE_STATUS_OK
    );

    assert_eq!(
        unsafe {
            ck_bridge_session_read_first_chunk_flags(disabled_handle, &partial_overlap, &mut out)
        },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(out, expected);

    let consume_cfg = CkBridgeSessionConfig::new(CK_BRIDGE_MODE_CONSUME);
    let mut active_handle = CkBridgeSessionHandle::invalid();
    assert_eq!(
        unsafe { ck_bridge_session_open(&consume_cfg, &mut active_handle) },
        CK_BRIDGE_STATUS_OK
    );
    let worker_handle = active_handle;
    let foreign_ok = thread::spawn(move || {
        let mut foreign_out = sentinel_output();
        let foreign_expected = foreign_out;
        let foreign_overlap = CkBridgeFirstChunkInput::new(
            (&foreign_out as *const CkBridgeFirstChunkOutput).cast::<u8>(),
            24,
        );
        let status = unsafe {
            ck_bridge_session_read_first_chunk_flags(
                worker_handle,
                &foreign_overlap,
                &mut foreign_out,
            )
        };
        status == CK_BRIDGE_STATUS_INVALID_ARGUMENT && foreign_out == foreign_expected
    })
    .join()
    .unwrap();
    assert!(foreign_ok);

    {
        let _active_lease = ck_bridge::global_sessions()
            .enter_call(active_handle)
            .unwrap();
        assert_eq!(
            unsafe {
                ck_bridge_session_read_first_chunk_flags(
                    active_handle,
                    &bad_version_overlap,
                    &mut out,
                )
            },
            CK_BRIDGE_STATUS_INVALID_ARGUMENT
        );
        assert_eq!(out, expected);

        let ok_chunk = make_chunk(*b"TES4", 18, CK_BRIDGE_FLAG_ESM, 0);
        let ok_input = CkBridgeFirstChunkInput::new(ok_chunk.as_ptr(), 24);
        let mut reentrant_out = CkBridgeFirstChunkOutput::empty();
        assert_eq!(
            unsafe {
                ck_bridge_session_read_first_chunk_flags(
                    active_handle,
                    &ok_input,
                    &mut reentrant_out,
                )
            },
            CK_BRIDGE_STATUS_REENTRANT_CALL
        );
        assert_eq!(reentrant_out.detail, CK_BRIDGE_DETAIL_REENTRANT);
    }

    assert_eq!(ck_bridge_session_close(active_handle), CK_BRIDGE_STATUS_OK);
}

#[test]
fn session_open_overlap_never_writes_out_handle_even_with_invalid_config() {
    #[repr(C)]
    union ConfigOrHandle {
        cfg: CkBridgeSessionConfig,
        handle: CkBridgeSessionHandle,
    }

    let mut aliased = ConfigOrHandle {
        cfg: CkBridgeSessionConfig {
            abi_version: 0x9999_0000,
            struct_size: size_of::<CkBridgeSessionConfig>() as u32,
            mode: 77,
            reserved: 123,
        },
    };
    let before = unsafe { aliased.cfg };
    let status = unsafe { ck_bridge_session_open(&aliased.cfg, &mut aliased.handle) };
    assert_eq!(status, CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    assert_eq!(unsafe { aliased.cfg }, before);

    #[repr(C)]
    struct AdjacentCfgHandle {
        cfg: CkBridgeSessionConfig,
        handle: CkBridgeSessionHandle,
    }
    let mut adj = AdjacentCfgHandle {
        cfg: CkBridgeSessionConfig {
            abi_version: CK_BRIDGE_ABI_VERSION,
            struct_size: (size_of::<CkBridgeSessionConfig>() + 4) as u32,
            mode: CK_BRIDGE_MODE_CONSUME,
            reserved: 0,
        },
        handle: CkBridgeSessionHandle {
            slot: 0xAAAA_BBBB,
            generation: 0xCCCC_DDDD,
        },
    };
    let expected_handle = adj.handle;
    assert_eq!(
        unsafe { ck_bridge_session_open(&adj.cfg, &mut adj.handle) },
        CK_BRIDGE_STATUS_INVALID_ARGUMENT
    );
    assert_eq!(adj.handle, expected_handle);
}

#[test]
fn session_lifecycle_enforces_ownership_generations_modes_and_reentrancy() {
    let table = SessionTable::new();

    let bad_mode = CkBridgeSessionConfig::new(99);
    let err = table.open(bad_mode).unwrap_err();
    assert_eq!(err.status, CK_BRIDGE_STATUS_UNSUPPORTED);
    assert_eq!(err.detail, CK_BRIDGE_DETAIL_UNSUPPORTED_MODE);

    let disabled_handle = table
        .open(CkBridgeSessionConfig::new(CK_BRIDGE_MODE_DISABLED))
        .unwrap();
    let disabled_err = table.enter_call(disabled_handle).err().unwrap();
    assert_eq!(disabled_err.status, CK_BRIDGE_STATUS_UNSUPPORTED);
    assert_eq!(disabled_err.detail, CK_BRIDGE_DETAIL_SESSION_DISABLED);
    assert_eq!(table.close(disabled_handle), Ok(()));

    let h1 = table
        .open(CkBridgeSessionConfig::new(CK_BRIDGE_MODE_CONSUME))
        .unwrap();
    assert!(h1.generation > disabled_handle.generation);

    {
        let lease = table.enter_call(h1).unwrap();
        assert_eq!(lease.mode(), CK_BRIDGE_MODE_CONSUME);
        let reenter = table.enter_call(h1).err().unwrap();
        assert_eq!(reenter.status, CK_BRIDGE_STATUS_REENTRANT_CALL);
        assert_eq!(reenter.detail, CK_BRIDGE_DETAIL_REENTRANT);

        let close_during_call = table.close(h1).unwrap_err();
        assert_eq!(close_during_call.status, CK_BRIDGE_STATUS_REENTRANT_CALL);
        assert_eq!(close_during_call.detail, CK_BRIDGE_DETAIL_REENTRANT);
    }

    assert_eq!(table.close(h1), Ok(()));
    let double_close = table.close(h1).unwrap_err();
    assert_eq!(double_close.status, CK_BRIDGE_STATUS_INVALID_HANDLE);
    assert_eq!(double_close.detail, CK_BRIDGE_DETAIL_CLOSED_SESSION);

    let h2 = table
        .open(CkBridgeSessionConfig::new(CK_BRIDGE_MODE_VERIFY_SHADOW))
        .unwrap();
    assert_eq!(h2.slot, h1.slot);
    assert_eq!(h2.generation, h1.generation + 1);

    let stale_err = table.enter_call(h1).err().unwrap();
    assert_eq!(stale_err.status, CK_BRIDGE_STATUS_INVALID_HANDLE);
    assert_eq!(stale_err.detail, CK_BRIDGE_DETAIL_STALE_GENERATION);

    assert_eq!(table.close(h2), Ok(()));

    let mut opened = Vec::new();
    for _ in 0..MAX_SESSIONS {
        opened.push(
            table
                .open(CkBridgeSessionConfig::new(CK_BRIDGE_MODE_CONSUME))
                .unwrap(),
        );
    }
    let overflow = table
        .open(CkBridgeSessionConfig::new(CK_BRIDGE_MODE_CONSUME))
        .unwrap_err();
    assert_eq!(overflow.status, CK_BRIDGE_STATUS_BUDGET_EXCEEDED);
    for h in opened {
        assert_eq!(table.close(h), Ok(()));
    }
}

#[test]
fn ffi_session_rejects_foreign_thread_and_handles_sequential_sessions() {
    let cfg = CkBridgeSessionConfig::new(CK_BRIDGE_MODE_CONSUME);
    let mut h1 = CkBridgeSessionHandle::invalid();
    assert_eq!(
        unsafe { ck_bridge_session_open(&cfg, &mut h1) },
        CK_BRIDGE_STATUS_OK
    );

    let chunk = make_chunk(*b"TES4", 18, CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL, 0);
    let input = CkBridgeFirstChunkInput::new(chunk.as_ptr(), 24);
    let mut out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_session_read_first_chunk_flags(h1, &input, &mut out) },
        CK_BRIDGE_STATUS_OK
    );
    assert_eq!(out.raw_flags, CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL);

    let foreign_handle = h1;
    let join_res = thread::spawn(move || {
        let local_chunk = make_chunk(*b"TES4", 18, CK_BRIDGE_FLAG_ESM, 0);
        let local_input = CkBridgeFirstChunkInput::new(local_chunk.as_ptr(), 24);
        let mut local_out = CkBridgeFirstChunkOutput::empty();
        let read_status = unsafe {
            ck_bridge_session_read_first_chunk_flags(foreign_handle, &local_input, &mut local_out)
        };
        let close_status = ck_bridge_session_close(foreign_handle);
        (read_status, local_out.detail, close_status)
    })
    .join()
    .unwrap();

    assert_eq!(join_res.0, CK_BRIDGE_STATUS_INVALID_HANDLE);
    assert_eq!(join_res.1, CK_BRIDGE_DETAIL_FOREIGN_THREAD);
    assert_eq!(join_res.2, CK_BRIDGE_STATUS_INVALID_HANDLE);

    assert_eq!(ck_bridge_session_close(h1), CK_BRIDGE_STATUS_OK);
    assert_eq!(ck_bridge_session_close(h1), CK_BRIDGE_STATUS_INVALID_HANDLE);

    let mut h2 = CkBridgeSessionHandle::invalid();
    assert_eq!(
        unsafe { ck_bridge_session_open(&cfg, &mut h2) },
        CK_BRIDGE_STATUS_OK
    );
    assert!(h2.generation > h1.generation || h2.slot != h1.slot);

    let mut stale_out = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_session_read_first_chunk_flags(h1, &input, &mut stale_out) },
        CK_BRIDGE_STATUS_INVALID_HANDLE
    );

    let mut out2 = CkBridgeFirstChunkOutput::empty();
    assert_eq!(
        unsafe { ck_bridge_session_read_first_chunk_flags(h2, &input, &mut out2) },
        CK_BRIDGE_STATUS_OK
    );
    assert_eq!(out2.raw_flags, CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL);
    assert_eq!(ck_bridge_session_close(h2), CK_BRIDGE_STATUS_OK);
}

#[test]
fn panic_boundary_converts_unwind_into_fault_status() {
    let mut out = CkBridgeFirstChunkOutput::empty();
    out.raw_flags = 0xCAFE_BABE;
    let status = unsafe {
        run_catching_output(&mut out, || {
            panic!("simulated boundary fault");
        })
    };
    assert_eq!(status, CK_BRIDGE_STATUS_FAULT);
    assert_eq!(out.status, CK_BRIDGE_STATUS_FAULT);
    assert_eq!(out.detail, CK_BRIDGE_DETAIL_PANIC_CAUGHT);
    assert_eq!(out.raw_flags, 0);

    let null_status = unsafe {
        run_catching_output(ptr::null_mut(), || {
            panic!("simulated fault with null output");
        })
    };
    assert_eq!(null_status, CK_BRIDGE_STATUS_FAULT);
}

#[test]
fn safe_extract_first_chunk_flags_matches_ffi_for_short_and_valid() {
    let short = extract_first_chunk_flags(&[0u8; 23]);
    assert_eq!(short.status, CK_BRIDGE_STATUS_MALFORMED);
    assert_eq!(short.raw_flags, 0);

    let chunk = make_chunk(*b"TES4", 18, CK_BRIDGE_FLAG_LOCALIZED | 0x0040_0000, 0);
    let ok = extract_first_chunk_flags(&chunk);
    assert_eq!(ok.status, CK_BRIDGE_STATUS_OK);
    assert_eq!(ok.raw_flags, CK_BRIDGE_FLAG_LOCALIZED | 0x0040_0000);
    assert_eq!(ok.has_localized_flag, 1);
    assert_eq!(ok.unknown_flags, 0x0040_0000);
}
