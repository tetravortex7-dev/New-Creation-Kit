mod common;

use ck_decode::{
    DecodeErrorCategory, DecodeErrorKind, DecodeLimits, RecordDecoder, VerifiedRecordEnvelope,
    ZLIB_DECODER_WORKING_BYTES,
};
use ck_format::{Limits, RecordPayload, SubrecordPolicy};
use ck_io::{MemorySource, ReadWindow, SourceGeneration, WindowBudget, WindowBudgetTracker};
use common::{
    extract_records, make_compressed_record, make_compressed_record_with_stream, make_record,
    make_sample_subrecord_body, wrap_records_in_plugin, zlib_compress_level, ControlledSource,
};
use flate2::Compression;

#[test]
fn rejects_oversized_records_before_allocation_and_budget_lease_refusal() {
    let body = make_sample_subrecord_body("Boundary", 128);
    let r_comp = make_compressed_record(b"MISC", 0x8001, &body, Compression::default());
    let plugin = wrap_records_in_plugin(&[r_comp]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(100));
    let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();

    let exact_limits = DecodeLimits {
        max_single_record_bytes: body.len() as u64,
        max_decoder_buffer_bytes: body.len() as u64,
        ..DecodeLimits::load_lab_default()
    };
    let mut dec_exact = RecordDecoder::new(exact_limits).unwrap();
    let ok = dec_exact
        .decode_from_memory_source(&mem, &env, None)
        .unwrap();
    assert_eq!(ok.body(), body.as_slice());

    let tight_single = DecodeLimits {
        max_single_record_bytes: (body.len() - 1) as u64,
        ..DecodeLimits::load_lab_default()
    };
    let mut dec_single = RecordDecoder::new(tight_single).unwrap();
    let err = dec_single
        .decode_from_memory_source(&mem, &env, None)
        .unwrap_err();
    assert_eq!(err.category, DecodeErrorCategory::LimitExceeded);
    assert_eq!(
        err.kind,
        DecodeErrorKind::OutputBudgetExceeded {
            requested: body.len() as u64,
            limit: (body.len() - 1) as u64,
        }
    );
    assert_eq!(dec_single.output_capacity(), 0);

    let tight_buf = DecodeLimits {
        max_decoder_buffer_bytes: (body.len() - 1) as u64,
        ..DecodeLimits::load_lab_default()
    };
    let mut dec_buf = RecordDecoder::new(tight_buf).unwrap();
    let err_buf = dec_buf
        .decode_from_memory_source(&mem, &env, None)
        .unwrap_err();
    assert_eq!(err_buf.category, DecodeErrorCategory::LimitExceeded);
    assert_eq!(dec_buf.output_capacity(), 0);

    let tight_tracker =
        WindowBudgetTracker::new(ZLIB_DECODER_WORKING_BYTES + (body.len() - 1) as u64);
    let mut dec_tracked =
        RecordDecoder::with_budget_tracker(DecodeLimits::load_lab_default(), tight_tracker.clone())
            .unwrap();
    let err_track = dec_tracked
        .decode_from_memory_source(&mem, &env, None)
        .unwrap_err();
    assert_eq!(err_track.category, DecodeErrorCategory::LimitExceeded);
    assert_eq!(dec_tracked.output_capacity(), 0);
    assert_eq!(tight_tracker.in_use_bytes(), ZLIB_DECODER_WORKING_BYTES);

    let tight_stream = DecodeLimits {
        max_compressed_stream_bytes: 4,
        ..DecodeLimits::load_lab_default()
    };
    let mut dec_stream = RecordDecoder::new(tight_stream).unwrap();
    let err_stream = dec_stream
        .decode_from_memory_source(&mem, &env, None)
        .unwrap_err();
    assert_eq!(err_stream.category, DecodeErrorCategory::LimitExceeded);
    assert!(matches!(
        err_stream.kind,
        DecodeErrorKind::CompressedStreamBudgetExceeded { .. }
    ));
    assert_eq!(dec_stream.output_capacity(), 0);

    let r_uncomp = make_record(b"MISC", 0, 0x8009, 0, 0, 131, 0, &body);
    let plugin_u = wrap_records_in_plugin(&[r_uncomp]);
    let parsed_u = extract_records(&plugin_u);
    let mem_u = MemorySource::from_vec(plugin_u, SourceGeneration::new(109));
    let env_u = VerifiedRecordEnvelope::from_memory_source(&mem_u, &parsed_u[1]).unwrap();
    let mut dec_u = RecordDecoder::new(tight_single).unwrap();
    let err_u = dec_u
        .decode_from_memory_source(&mem_u, &env_u, None)
        .unwrap_err();
    assert_eq!(err_u.category, DecodeErrorCategory::LimitExceeded);
    assert_eq!(dec_u.output_capacity(), 0);

    let mut direct_lease = tight_tracker.try_reserve(10).unwrap();
    assert_eq!(direct_lease.bytes(), 10);
    assert!(direct_lease.try_grow(10_000).is_err());
    assert_eq!(direct_lease.bytes(), 10);
    direct_lease.shrink_to(4);
    assert_eq!(direct_lease.bytes(), 4);
    direct_lease.release();
    assert_eq!(direct_lease.bytes(), 0);
}

#[test]
fn rejects_huge_declared_zip_bomb_prefix_without_allocating() {
    let stream = zlib_compress_level(b"tiny", Compression::default());
    let r_bomb = make_compressed_record_with_stream(b"MISC", 0x8002, u32::MAX, &stream);
    let plugin = wrap_records_in_plugin(&[r_bomb]);
    let mut big_limits = Limits::load_lab_default();
    big_limits.max_single_record_bytes = u64::MAX;
    big_limits.max_total_decoded_bytes = u64::MAX;

    let mut parsed = Vec::new();
    ck_format::walk_plugin(&plugin, big_limits, SubrecordPolicy::AllowOpaque, |ev| {
        if let ck_format::WalkEvent::Record(r) = ev {
            parsed.push(r.clone());
        }
        Ok(())
    })
    .unwrap();

    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(101));
    let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();
    let err = decoder
        .decode_from_memory_source(&mem, &env, None)
        .unwrap_err();
    assert_eq!(err.category, DecodeErrorCategory::LimitExceeded);
    assert_eq!(
        err.kind,
        DecodeErrorKind::OutputBudgetExceeded {
            requested: u32::MAX as u64,
            limit: DecodeLimits::load_lab_default().max_single_record_bytes,
        }
    );
    assert_eq!(decoder.output_capacity(), 0);
}

#[test]
fn detects_prefix_mismatch_short_output_and_output_overflow() {
    let real_body = b"0123456789ABCDEF0123456789ABCDEF";
    let stream = zlib_compress_level(real_body, Compression::default());

    let r_short =
        make_compressed_record_with_stream(b"MISC", 0x8101, (real_body.len() + 1) as u32, &stream);
    let r_overflow =
        make_compressed_record_with_stream(b"MISC", 0x8102, (real_body.len() - 1) as u32, &stream);
    let r_zero_overflow = make_compressed_record_with_stream(b"MISC", 0x8103, 0, &stream);
    let r_valid =
        make_compressed_record_with_stream(b"MISC", 0x8104, real_body.len() as u32, &stream);

    let plugin = wrap_records_in_plugin(&[r_short, r_overflow, r_zero_overflow, r_valid]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(102));

    let e_short = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
    let e_over = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[2]).unwrap();
    let e_zero = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[3]).unwrap();
    let e_valid = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[4]).unwrap();

    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();

    let err_short = decoder
        .decode_from_memory_source(&mem, &e_short, None)
        .unwrap_err();
    assert_eq!(
        err_short.kind,
        DecodeErrorKind::OutputSizeMismatch {
            expected: (real_body.len() + 1) as u64,
            produced: real_body.len() as u64,
        }
    );

    let err_over = decoder
        .decode_from_memory_source(&mem, &e_over, None)
        .unwrap_err();
    assert!(matches!(
        err_over.kind,
        DecodeErrorKind::OutputSizeExceeded { expected, .. } if expected == (real_body.len() - 1) as u64
    ));

    let mut fresh_dec = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();
    let err_zero = fresh_dec
        .decode_from_memory_source(&mem, &e_zero, None)
        .unwrap_err();
    assert!(matches!(
        err_zero.kind,
        DecodeErrorKind::OutputSizeExceeded { expected: 0, .. }
    ));
    assert_eq!(fresh_dec.output_capacity(), 0);

    let mut tampered = parsed[4].clone();
    if let RecordPayload::Compressed(ref mut env) = tampered.payload {
        env.declared_uncompressed_size = 999;
    }
    let err_prefix = VerifiedRecordEnvelope::from_memory_source(&mem, &tampered).unwrap_err();
    assert_eq!(
        err_prefix.kind,
        DecodeErrorKind::PrefixLengthMismatch {
            envelope_declared: 999,
            raw_prefix: real_body.len() as u32,
        }
    );

    let ok = decoder
        .decode_from_memory_source(&mem, &e_valid, None)
        .unwrap();
    assert_eq!(ok.body(), real_body);
}

#[test]
fn rejects_trailing_bytes_and_concatenated_zlib_streams_slice_and_chunked() {
    let body = make_sample_subrecord_body("StrictSingleStream", 256);
    let valid_stream = zlib_compress_level(&body, Compression::default());

    let mut with_one_trailing = valid_stream.clone();
    with_one_trailing.push(0x00);

    let mut concatenated = valid_stream.clone();
    concatenated.extend_from_slice(&valid_stream);

    let empty_with_trailing: [u8; 9] = [0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01, 0xFF];

    let r1 =
        make_compressed_record_with_stream(b"MISC", 0x8201, body.len() as u32, &with_one_trailing);
    let r2 = make_compressed_record_with_stream(b"MISC", 0x8202, body.len() as u32, &concatenated);
    let r3 = make_compressed_record_with_stream(b"MISC", 0x8203, 0, &empty_with_trailing);

    let plugin = wrap_records_in_plugin(&[r1, r2, r3]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin.clone(), SourceGeneration::new(103));

    let e1_env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
    let e2_env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[2]).unwrap();
    let e3_env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[3]).unwrap();

    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();

    let e1 = decoder
        .decode_from_memory_source(&mem, &e1_env, None)
        .unwrap_err();
    assert_eq!(
        e1.kind,
        DecodeErrorKind::TrailingCompressedBytes {
            consumed: valid_stream.len() as u64,
            total_stream_bytes: with_one_trailing.len() as u64,
            trailing_bytes: 1,
        }
    );

    let e2 = decoder
        .decode_from_memory_source(&mem, &e2_env, None)
        .unwrap_err();
    assert_eq!(
        e2.kind,
        DecodeErrorKind::TrailingCompressedBytes {
            consumed: valid_stream.len() as u64,
            total_stream_bytes: concatenated.len() as u64,
            trailing_bytes: valid_stream.len() as u64,
        }
    );

    let e3 = decoder
        .decode_from_memory_source(&mem, &e3_env, None)
        .unwrap_err();
    assert_eq!(
        e3.kind,
        DecodeErrorKind::TrailingCompressedBytes {
            consumed: 8,
            total_stream_bytes: 9,
            trailing_bytes: 1,
        }
    );

    let chunked_src = ControlledSource::new_strong(plugin, 104, 3);
    let env_concat = VerifiedRecordEnvelope::from_source(&chunked_src, &parsed[2], None).unwrap();
    let mut dec_chunk = RecordDecoder::new(DecodeLimits {
        stream_chunk_bytes: 5,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let mut win = ReadWindow::new(8, &WindowBudget::default_autonomous()).unwrap();
    let e2_chunk = dec_chunk
        .decode_from_source(&chunked_src, &mut win, &env_concat, None)
        .unwrap_err();
    assert_eq!(
        e2_chunk.kind,
        DecodeErrorKind::TrailingCompressedBytes {
            consumed: valid_stream.len() as u64,
            total_stream_bytes: concatenated.len() as u64,
            trailing_bytes: valid_stream.len() as u64,
        }
    );
}

#[test]
fn rejects_invalid_lz77_history_before_produced_bytes_even_with_valid_adler32() {
    let invalid_history_stream: [u8; 10] =
        [0x78, 0x9C, 0x73, 0x04, 0x62, 0x00, 0x01, 0x08, 0x00, 0x42];

    let mut miniz_state =
        miniz_oxide::inflate::stream::InflateState::new_boxed(miniz_oxide::DataFormat::Zlib);
    let mut miniz_out = [0u8; 4];
    let miniz_res = miniz_oxide::inflate::stream::inflate(
        &mut miniz_state,
        &invalid_history_stream,
        &mut miniz_out,
        miniz_oxide::MZFlush::Sync,
    );
    assert_eq!(miniz_res.status, Ok(miniz_oxide::MZStatus::StreamEnd));
    assert_eq!(miniz_out, [b'A', 0, 0, 0]);

    let rec = make_compressed_record_with_stream(b"MISC", 0x8299, 4, &invalid_history_stream);
    let plugin = wrap_records_in_plugin(&[rec]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin.clone(), SourceGeneration::new(150));
    let env_mem = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();

    let mut dec_slice = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();
    let err_slice = dec_slice
        .decode_from_memory_source(&mem, &env_mem, None)
        .unwrap_err();
    assert_eq!(err_slice.category, DecodeErrorCategory::Malformed);
    assert!(matches!(
        err_slice.kind,
        DecodeErrorKind::CorruptZlibStream { .. }
    ));

    let src_1b = ControlledSource::new_strong(plugin, 151, 1);
    let env_1b = VerifiedRecordEnvelope::from_source(&src_1b, &parsed[1], None).unwrap();
    let mut dec_chunk = RecordDecoder::new(DecodeLimits {
        stream_chunk_bytes: 1,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let mut win_1b = ReadWindow::new(1, &WindowBudget::default_autonomous()).unwrap();
    let err_chunk = dec_chunk
        .decode_from_source(&src_1b, &mut win_1b, &env_1b, None)
        .unwrap_err();
    assert_eq!(err_chunk.category, DecodeErrorCategory::Malformed);
    assert!(matches!(
        err_chunk.kind,
        DecodeErrorKind::CorruptZlibStream { .. }
    ));
}

#[test]
fn rejects_truncated_stream_at_every_cut_point_and_bad_checksum_header_fdict_corrupt() {
    let body = make_sample_subrecord_body("ErrorMatrix", 96);
    let valid_stream = zlib_compress_level(&body, Compression::default());

    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();

    for cut in 1..valid_stream.len() {
        let trunc = &valid_stream[..cut];
        let rec = make_compressed_record_with_stream(
            b"MISC",
            0x8300 + cut as u32,
            body.len() as u32,
            trunc,
        );
        let plugin = wrap_records_in_plugin(&[rec]);
        let parsed = extract_records(&plugin);
        let mem = MemorySource::from_vec(plugin, SourceGeneration::new(200 + cut as u64));
        let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
        let err = decoder
            .decode_from_memory_source(&mem, &env, None)
            .unwrap_err();
        assert_eq!(err.category, DecodeErrorCategory::Malformed);
        assert!(
            matches!(err.kind, DecodeErrorKind::TruncatedZlibStream { .. }),
            "cut={} produced {:?}",
            cut,
            err.kind
        );
    }

    for trailer_byte in 0..4usize {
        let mut bad_adler = valid_stream.clone();
        let idx = bad_adler.len() - 4 + trailer_byte;
        bad_adler[idx] ^= 0x01;
        let rec =
            make_compressed_record_with_stream(b"MISC", 0x8400, body.len() as u32, &bad_adler);
        let plugin = wrap_records_in_plugin(&[rec]);
        let parsed = extract_records(&plugin);
        let mem = MemorySource::from_vec(plugin, SourceGeneration::new(300 + trailer_byte as u64));
        let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
        let err = decoder
            .decode_from_memory_source(&mem, &env, None)
            .unwrap_err();
        assert!(
            matches!(err.kind, DecodeErrorKind::ChecksumMismatch { .. }),
            "trailer_byte={} produced {:?}",
            trailer_byte,
            err.kind
        );
    }

    let empty_bad_adler: [u8; 8] = [0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x02];
    let r_empty_adler = make_compressed_record_with_stream(b"MISC", 0x8409, 0, &empty_bad_adler);
    let p_ea = wrap_records_in_plugin(&[r_empty_adler]);
    let parsed_ea = extract_records(&p_ea);
    let mem_ea = MemorySource::from_vec(p_ea, SourceGeneration::new(309));
    let env_ea = VerifiedRecordEnvelope::from_memory_source(&mem_ea, &parsed_ea[1]).unwrap();
    let err_ea = decoder
        .decode_from_memory_source(&mem_ea, &env_ea, None)
        .unwrap_err();
    assert!(matches!(
        err_ea.kind,
        DecodeErrorKind::ChecksumMismatch { .. }
    ));

    let bad_hdr_cm = [0x79, 0x9B, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    let bad_hdr_cinfo = [0x88, 0x0E, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    let bad_hdr_fcheck = [0x78, 0x9D, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    for (i, hdr) in [&bad_hdr_cm, &bad_hdr_cinfo, &bad_hdr_fcheck]
        .iter()
        .enumerate()
    {
        let rec = make_compressed_record_with_stream(b"MISC", 0x8410 + i as u32, 0, *hdr);
        let plugin = wrap_records_in_plugin(&[rec]);
        let parsed = extract_records(&plugin);
        let mem = MemorySource::from_vec(plugin, SourceGeneration::new(310 + i as u64));
        let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
        let err = decoder
            .decode_from_memory_source(&mem, &env, None)
            .unwrap_err();
        assert!(matches!(
            err.kind,
            DecodeErrorKind::InvalidZlibHeader { .. }
        ));
    }

    let fdict_stream = [
        0x78, 0xBB, 0x00, 0x00, 0x00, 0x01, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01,
    ];
    let r_fdict = make_compressed_record_with_stream(b"MISC", 0x8420, 0, &fdict_stream);
    let p_fdict = wrap_records_in_plugin(&[r_fdict]);
    let parsed_fdict = extract_records(&p_fdict);
    let mem_fdict = MemorySource::from_vec(p_fdict, SourceGeneration::new(320));
    let env_fdict =
        VerifiedRecordEnvelope::from_memory_source(&mem_fdict, &parsed_fdict[1]).unwrap();
    let err_fdict = decoder
        .decode_from_memory_source(&mem_fdict, &env_fdict, None)
        .unwrap_err();
    assert_eq!(
        err_fdict.kind,
        DecodeErrorKind::PresetDictionaryNotSupported
    );

    let corrupt_btype11 = [0x78, 0x9C, 0x07, 0x00, 0x00, 0x00, 0x00, 0x01];
    let r_corrupt = make_compressed_record_with_stream(b"MISC", 0x8430, 5, &corrupt_btype11);
    let p_corrupt = wrap_records_in_plugin(&[r_corrupt]);
    let parsed_corrupt = extract_records(&p_corrupt);
    let mem_corrupt = MemorySource::from_vec(p_corrupt, SourceGeneration::new(330));
    let env_corrupt =
        VerifiedRecordEnvelope::from_memory_source(&mem_corrupt, &parsed_corrupt[1]).unwrap();
    let err_corrupt = decoder
        .decode_from_memory_source(&mem_corrupt, &env_corrupt, None)
        .unwrap_err();
    assert!(matches!(
        err_corrupt.kind,
        DecodeErrorKind::CorruptZlibStream { .. }
    ));

    let r_ok = make_compressed_record(b"MISC", 0x8440, &body, Compression::default());
    let p_ok = wrap_records_in_plugin(&[r_ok]);
    let parsed_ok = extract_records(&p_ok);
    let mem_ok = MemorySource::from_vec(p_ok, SourceGeneration::new(340));
    let env_ok = VerifiedRecordEnvelope::from_memory_source(&mem_ok, &parsed_ok[1]).unwrap();
    let recovered = decoder
        .decode_from_memory_source(&mem_ok, &env_ok, None)
        .unwrap();
    assert_eq!(recovered.body(), body.as_slice());
}

#[test]
fn detects_small_declared_zip_bomb_and_chunked_truncation_checksum_prefix_errors() {
    let bomb_body = vec![0u8; 128 * 1024];
    let bomb_stream = zlib_compress_level(&bomb_body, Compression::best());
    let r_bomb = make_compressed_record_with_stream(b"MISC", 0x8701, 16, &bomb_stream);
    let p_bomb = wrap_records_in_plugin(&[r_bomb]);
    let parsed_bomb = extract_records(&p_bomb);
    let mem_bomb = MemorySource::from_vec(p_bomb, SourceGeneration::new(700));
    let env_bomb = VerifiedRecordEnvelope::from_memory_source(&mem_bomb, &parsed_bomb[1]).unwrap();

    let mut dec_bomb = RecordDecoder::new(DecodeLimits {
        max_decoder_buffer_bytes: 64,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let err_bomb = dec_bomb
        .decode_from_memory_source(&mem_bomb, &env_bomb, None)
        .unwrap_err();
    assert_eq!(
        err_bomb.kind,
        DecodeErrorKind::OutputSizeExceeded {
            expected: 16,
            produced_at_least: 17,
        }
    );
    assert!(dec_bomb.output_capacity() <= 64);

    let body = make_sample_subrecord_body("ChunkedErrors", 128);
    let valid_stream = zlib_compress_level(&body, Compression::default());

    let trunc_adler = &valid_stream[..valid_stream.len() - 1];
    let r_trunc =
        make_compressed_record_with_stream(b"MISC", 0x8702, body.len() as u32, trunc_adler);
    let p_trunc = wrap_records_in_plugin(&[r_trunc]);
    let parsed_trunc = extract_records(&p_trunc);
    let src_trunc = ControlledSource::new_strong(p_trunc, 701, 1);
    let env_trunc =
        VerifiedRecordEnvelope::from_source(&src_trunc, &parsed_trunc[1], None).unwrap();
    let mut dec_1b = RecordDecoder::new(DecodeLimits {
        stream_chunk_bytes: 1,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let mut win_1b = ReadWindow::new(1, &WindowBudget::default_autonomous()).unwrap();
    let err_trunc = dec_1b
        .decode_from_source(&src_trunc, &mut win_1b, &env_trunc, None)
        .unwrap_err();
    assert!(matches!(
        err_trunc.kind,
        DecodeErrorKind::TruncatedZlibStream { .. }
    ));

    let mut bad_adler = valid_stream.clone();
    let last = bad_adler.len() - 1;
    bad_adler[last] ^= 0x80;
    let r_bad_adler =
        make_compressed_record_with_stream(b"MISC", 0x8703, body.len() as u32, &bad_adler);
    let p_bad_adler = wrap_records_in_plugin(&[r_bad_adler]);
    let parsed_ba = extract_records(&p_bad_adler);
    let src_ba = ControlledSource::new_strong(p_bad_adler, 702, 1);
    let env_ba = VerifiedRecordEnvelope::from_source(&src_ba, &parsed_ba[1], None).unwrap();
    let err_ba = dec_1b
        .decode_from_source(&src_ba, &mut win_1b, &env_ba, None)
        .unwrap_err();
    assert!(matches!(
        err_ba.kind,
        DecodeErrorKind::ChecksumMismatch { .. }
    ));

    let r_valid =
        make_compressed_record_with_stream(b"MISC", 0x8704, body.len() as u32, &valid_stream);
    let p_valid = wrap_records_in_plugin(&[r_valid]);
    let mut parsed_pv = extract_records(&p_valid);
    if let RecordPayload::Compressed(ref mut env) = parsed_pv[1].payload {
        env.declared_uncompressed_size = (body.len() as u32) + 7;
    }
    let src_pv = ControlledSource::new_strong(p_valid, 703, 1);
    let err_pv = VerifiedRecordEnvelope::from_source(&src_pv, &parsed_pv[1], None).unwrap_err();
    assert_eq!(
        err_pv.kind,
        DecodeErrorKind::PrefixLengthMismatch {
            envelope_declared: (body.len() as u32) + 7,
            raw_prefix: body.len() as u32,
        }
    );
}
