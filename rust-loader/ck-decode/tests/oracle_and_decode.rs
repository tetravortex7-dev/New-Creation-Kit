mod common;

use ck_decode::{
    walk_and_decode_source, walk_and_decode_source_for_publication, DecodeErrorCategory,
    DecodeErrorKind, DecodeLimits, DecodedPayloadKind, DecodedSubrecordLayout, OriginalPayload,
    RecordDecoder, VerifiedRecordEnvelope, STREAM_CHUNK_STACK_BYTES, ZLIB_DECODER_WORKING_BYTES,
};
use ck_format::{Limits, SubrecordPolicy};
use ck_io::{
    FileSource, MemorySource, ReadWindow, SourceError, SourceGeneration, StaleReason, WindowBudget,
    WindowBudgetTracker,
};
use common::{
    extract_records, make_compressed_record, make_compressed_record_with_stream, make_record,
    make_sample_subrecord_body, make_subrecord, wrap_records_in_plugin, ControlledSource,
    TempFileGuard,
};
use flate2::Compression;

fn oracle_inflate(stream: &[u8]) -> Vec<u8> {
    miniz_oxide::inflate::decompress_to_vec_zlib(stream).unwrap()
}

#[test]
fn raw_rfc1950_byte_oracle_empty_stored_and_fixed_huffman() {
    let empty_zlib: [u8; 8] = [0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    let hello_stored: [u8; 16] = [
        0x78, 0x01, 0x01, 0x05, 0x00, 0xFA, 0xFF, b'h', b'e', b'l', b'l', b'o', 0x06, 0x2C, 0x02,
        0x15,
    ];
    let hello_fixed: [u8; 13] = [
        0x78, 0x9C, 0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x07, 0x00, 0x06, 0x2C, 0x02, 0x15,
    ];

    assert_eq!(oracle_inflate(&empty_zlib), b"");
    assert_eq!(oracle_inflate(&hello_stored), b"hello");
    assert_eq!(oracle_inflate(&hello_fixed), b"hello");

    let r0 = make_compressed_record_with_stream(b"MISC", 0x1001, 0, &empty_zlib);
    let r1 = make_compressed_record_with_stream(b"MISC", 0x1002, 5, &hello_stored);
    let r2 = make_compressed_record_with_stream(b"MISC", 0x1003, 5, &hello_fixed);
    let plugin = wrap_records_in_plugin(&[r0.clone(), r1.clone(), r2.clone()]);
    let records = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(1));

    let e0 = VerifiedRecordEnvelope::from_memory_source(&mem, &records[1]).unwrap();
    let e1 = VerifiedRecordEnvelope::from_memory_source(&mem, &records[2]).unwrap();
    let e2 = VerifiedRecordEnvelope::from_memory_source(&mem, &records[3]).unwrap();

    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();

    let v0 = decoder.decode_from_memory_source(&mem, &e0, None).unwrap();
    assert_eq!(v0.body(), b"");
    assert_eq!(v0.kind(), DecodedPayloadKind::Decompressed);
    assert_eq!(v0.stats().consumed_stream_bytes, empty_zlib.len() as u64);
    assert_eq!(v0.stats().produced_body_bytes, 0);
    assert_eq!(v0.stats().decoder_output_capacity, 0);
    assert_eq!(v0.reconstruct_held_original(1024).unwrap(), r0);
    assert_eq!(
        v0.reconstruct_original_from_memory_source(&mem, 1024)
            .unwrap(),
        r0
    );
    assert_eq!(decoder.output_capacity(), 0);

    let v1 = decoder.decode_from_memory_source(&mem, &e1, None).unwrap();
    assert_eq!(v1.body(), b"hello");
    assert_eq!(v1.stats().consumed_stream_bytes, hello_stored.len() as u64);
    assert_eq!(
        v1.original().borrowed_compressed_stream(),
        Some(&hello_stored[..])
    );
    assert_eq!(v1.reconstruct_held_original(1024).unwrap(), r1);
    assert_eq!(
        v1.reconstruct_original_from_memory_source(&mem, 1024)
            .unwrap(),
        r1
    );

    let v2 = decoder.decode_from_memory_source(&mem, &e2, None).unwrap();
    assert_eq!(v2.body(), b"hello");
    assert_eq!(v2.stats().consumed_stream_bytes, hello_fixed.len() as u64);
    assert_eq!(
        v2.original().borrowed_compressed_stream(),
        Some(&hello_fixed[..])
    );
    assert_eq!(v2.reconstruct_held_original(1024).unwrap(), r2);
    assert_eq!(
        v2.reconstruct_original_from_memory_source(&mem, 1024)
            .unwrap(),
        r2
    );
}

#[test]
fn uncompressed_zero_copy_borrow_slice_and_window_proof() {
    let body_nonempty = make_sample_subrecord_body("ZeroCopyRec", 128);
    let r_empty = make_record(b"MISC", 0, 0x2001, 1, 2, 131, 0, &[]);
    let r_full = make_record(b"MISC", 0, 0x2002, 3, 4, 131, 9, &body_nonempty);
    let plugin = wrap_records_in_plugin(&[r_empty.clone(), r_full.clone()]);
    let records = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(2));

    let env_empty = VerifiedRecordEnvelope::from_memory_source(&mem, &records[1]).unwrap();
    let env_full = VerifiedRecordEnvelope::from_memory_source(&mem, &records[2]).unwrap();

    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();

    let v_empty = decoder
        .decode_from_memory_source(&mem, &env_empty, None)
        .unwrap();
    assert_eq!(v_empty.body(), b"");
    assert!(v_empty.is_zero_copy());
    assert_eq!(
        v_empty.subrecord_layout(),
        DecodedSubrecordLayout::Subrecords { count: 0 }
    );
    assert_eq!(v_empty.stats().decoder_output_capacity, 0);
    assert_eq!(v_empty.reconstruct_held_original(1024).unwrap(), r_empty);
    assert_eq!(
        v_empty
            .reconstruct_original_from_memory_source(&mem, 1024)
            .unwrap(),
        r_empty
    );
    assert_eq!(decoder.output_capacity(), 0);

    let expected_slice_ptr = mem.as_slice()[records[2].payload_span.offset as usize..].as_ptr();
    let v_slice = decoder
        .decode_from_memory_source(&mem, &env_full, None)
        .unwrap();
    assert!(v_slice.is_zero_copy());
    assert_eq!(v_slice.body(), body_nonempty.as_slice());
    assert_eq!(v_slice.body().as_ptr(), expected_slice_ptr);
    assert_eq!(
        v_slice.subrecord_base_offset(),
        records[2].payload_span.offset
    );
    assert_eq!(
        v_slice.subrecord_layout(),
        DecodedSubrecordLayout::Subrecords { count: 2 }
    );
    assert_eq!(v_slice.stats().decoder_output_capacity, 0);
    assert_eq!(v_slice.reconstruct_held_original(4096).unwrap(), r_full);
    assert_eq!(
        v_slice
            .reconstruct_original_from_memory_source(&mem, 4096)
            .unwrap(),
        r_full
    );
    assert_eq!(decoder.output_capacity(), 0);

    let mut window = ReadWindow::new(4096, &WindowBudget::default_autonomous()).unwrap();
    let v_win = decoder
        .decode_from_source(&mem, &mut window, &env_full, None)
        .unwrap();
    assert!(v_win.is_zero_copy());
    assert_eq!(v_win.body(), body_nonempty.as_slice());
    assert_eq!(v_win.stats().decoder_output_capacity, 0);
    assert_eq!(v_win.reconstruct_held_original(4096).unwrap(), r_full);
    let win_body_ptr = v_win.body().as_ptr();
    assert_eq!(
        v_win
            .reconstruct_original_from_source(&mem, None, 4096)
            .unwrap(),
        r_full
    );
    let win_start_ptr = window.as_slice().as_ptr();
    assert_eq!(win_body_ptr, win_start_ptr);
    assert_eq!(decoder.output_capacity(), 0);
}

#[test]
fn compressed_levels_cross_oracle_and_exact_original_reconstruction() {
    let mut big_body = make_sample_subrecord_body("MultiLevelRec", 4096);
    let extended_payload = vec![0x5Au8; 70_000];
    big_body.extend_from_slice(&make_subrecord(b"BIGN", &extended_payload));

    let r_none = make_compressed_record(b"LCTN", 0x3001, &big_body, Compression::none());
    let r_fast = make_compressed_record(b"LCTN", 0x3002, &big_body, Compression::fast());
    let r_default = make_compressed_record(b"LCTN", 0x3003, &big_body, Compression::default());
    let r_best = make_compressed_record(b"LCTN", 0x3004, &big_body, Compression::best());

    assert_ne!(r_none, r_best);

    let original_records = [r_none, r_fast, r_default, r_best];
    let plugin = wrap_records_in_plugin(&original_records);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(3));

    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    for (idx, expected_raw_rec) in original_records.iter().enumerate() {
        let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[idx + 1]).unwrap();
        let view = decoder.decode_from_memory_source(&mem, &env, None).unwrap();
        assert_eq!(view.kind(), DecodedPayloadKind::Decompressed);
        assert_eq!(view.body(), big_body.as_slice());
        assert_eq!(view.subrecord_base_offset(), 0);
        assert_eq!(
            view.subrecord_layout(),
            DecodedSubrecordLayout::Subrecords { count: 3 }
        );

        let subs: Vec<_> = view.subrecords().map(|r| r.unwrap()).collect();
        assert_eq!(subs.len(), 3);
        assert_eq!(subs[0].tag.0, *b"EDID");
        assert_eq!(subs[1].tag.0, *b"DATA");
        assert_eq!(subs[2].tag.0, *b"BIGN");
        assert_eq!(subs[2].data_span.len, 70_000);

        assert_eq!(
            &view
                .reconstruct_original_from_memory_source(&mem, 256 * 1024)
                .unwrap(),
            expected_raw_rec
        );
        let stream_bytes = view.original().borrowed_compressed_stream().unwrap();
        assert_eq!(oracle_inflate(stream_bytes), big_body);

        assert_eq!(
            &view.reconstruct_held_original(256 * 1024).unwrap(),
            expected_raw_rec
        );
    }
}

#[test]
fn chunked_tiny_windows_and_buffered_uncompressed_no_reread_plus_retained_stream() {
    let mut body = Vec::new();
    for i in 0..48_000usize {
        let pattern = if i % 256 < 128 {
            (i % 19) as u8
        } else {
            ((i * 131 + 7) & 0xFF) as u8
        };
        body.push(pattern);
    }
    let sub_body = make_subrecord(b"DATA", &body);
    let r_uncomp = make_record(b"STAT", 0, 0x4001, 10, 20, 131, 0, &sub_body);
    let r_comp = make_compressed_record(b"STAT", 0x4002, &sub_body, Compression::default());
    let plugin = wrap_records_in_plugin(&[r_uncomp.clone(), r_comp.clone()]);
    let parsed = extract_records(&plugin);

    for &(win_cap, chunk_bytes, short_read) in &[
        (1u64, 1usize, 1usize),
        (2, 2, 1),
        (7, 3, 2),
        (23, 17, 5),
        (24, 24, 7),
        (25, 64, 13),
        (512, 256, 37),
    ] {
        let source = ControlledSource::new_strong(plugin.clone(), 10 + win_cap, short_read);
        let env_uncomp = VerifiedRecordEnvelope::from_source(&source, &parsed[1], None).unwrap();
        let env_comp = VerifiedRecordEnvelope::from_source(&source, &parsed[2], None).unwrap();

        let limits = DecodeLimits {
            stream_chunk_bytes: chunk_bytes,
            subrecord_policy: SubrecordPolicy::Strict,
            retain_streamed_compressed_original: false,
            ..DecodeLimits::load_lab_default()
        };
        let mut decoder = RecordDecoder::new(limits).unwrap();
        let mut window = ReadWindow::new(win_cap, &WindowBudget::default_autonomous()).unwrap();

        let v_u = decoder
            .decode_from_source(&source, &mut window, &env_uncomp, None)
            .unwrap();
        assert_eq!(v_u.body(), sub_body.as_slice());
        assert_eq!(v_u.kind(), DecodedPayloadKind::UncompressedBuffered);
        let reads_before_recon = source.read_calls();
        assert_eq!(v_u.reconstruct_held_original(256 * 1024).unwrap(), r_uncomp);
        assert_eq!(
            v_u.reconstruct_original_from_source(&source, None, 256 * 1024)
                .unwrap(),
            r_uncomp
        );
        assert_eq!(source.read_calls(), reads_before_recon);

        let v_c = decoder
            .decode_from_source(&source, &mut window, &env_comp, None)
            .unwrap();
        assert_eq!(v_c.body(), sub_body.as_slice());
        assert_eq!(v_c.kind(), DecodedPayloadKind::Decompressed);
        assert!(matches!(
            v_c.original(),
            OriginalPayload::Compressed {
                raw_payload: None,
                ..
            }
        ));
        assert_eq!(
            v_c.reconstruct_held_original(256 * 1024).unwrap_err().kind,
            DecodeErrorKind::OriginalBytesNotHeld
        );
        assert_eq!(
            v_c.reconstruct_original_from_source(&source, None, 256 * 1024)
                .unwrap(),
            r_comp
        );
    }

    let source_ret = ControlledSource::new_unproven(plugin.clone(), 99);
    let env_comp_u = VerifiedRecordEnvelope::from_source(&source_ret, &parsed[2], None).unwrap();
    let mut dec_no_ret = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut win_small = ReadWindow::new(64, &WindowBudget::default_autonomous()).unwrap();
    let v_unproven_stream = dec_no_ret
        .decode_from_source(&source_ret, &mut win_small, &env_comp_u, None)
        .unwrap();
    let err_fail_closed = v_unproven_stream
        .reconstruct_original_from_source(&source_ret, None, 256 * 1024)
        .unwrap_err();
    assert!(matches!(
        err_fail_closed.kind,
        DecodeErrorKind::Source(SourceError::ImmutabilityUnproven { .. })
    ));

    let mut dec_ret = RecordDecoder::new(DecodeLimits {
        retain_streamed_compressed_original: true,
        subrecord_policy: SubrecordPolicy::Strict,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let v_ret = dec_ret
        .decode_from_source(&source_ret, &mut win_small, &env_comp_u, None)
        .unwrap();
    let reads_after_decode = source_ret.read_calls();
    assert_eq!(v_ret.reconstruct_held_original(256 * 1024).unwrap(), r_comp);
    assert_eq!(source_ret.read_calls(), reads_after_decode);
}

#[test]
fn walk_and_decode_matches_across_memory_and_autonomous_file_source_and_replaced_file_fails() {
    let b1 = make_sample_subrecord_body("Alpha", 64);
    let b2 = make_sample_subrecord_body("BetaCompressed", 2048);
    let b3 = make_sample_subrecord_body("GammaOpaque", 33);
    let r1 = make_record(b"MISC", 0, 0x5001, 1, 1, 131, 0, &b1);
    let r2 = make_compressed_record(b"LCTN", 0x5002, &b2, Compression::best());
    let r3 = make_record(b"MISC", 0, 0x5003, 2, 2, 131, 0, &b3);
    let plugin = wrap_records_in_plugin(&[r1.clone(), r2.clone(), r3.clone()]);

    let mem = MemorySource::from_vec(plugin.clone(), SourceGeneration::new(20));
    let guard = TempFileGuard::write("walk_decode", &plugin);
    let mut file_src = FileSource::open_autonomous(&guard.path, SourceGeneration::new(21)).unwrap();

    let mut mem_bodies = Vec::new();
    let mut mem_reconstructed = Vec::new();
    let mut dec_mem = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut win_mem = ReadWindow::new(4096, &WindowBudget::default_autonomous()).unwrap();
    let sum_mem = walk_and_decode_source_for_publication(
        &mem,
        &mut win_mem,
        &mut dec_mem,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        None,
        |view| {
            mem_bodies.push((
                view.record_seq(),
                view.is_compressed(),
                view.body().to_vec(),
            ));
            mem_reconstructed.push(view.reconstruct_original_from_source(&mem, None, 65536)?);
            Ok(())
        },
    )
    .unwrap();

    let mut file_bodies = Vec::new();
    let mut file_reconstructed = Vec::new();
    let mut dec_file = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut win_file = ReadWindow::new(512, &WindowBudget::default_autonomous()).unwrap();
    let sum_file = walk_and_decode_source(
        &file_src,
        &mut win_file,
        &mut dec_file,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        None,
        |view| {
            file_bodies.push((
                view.record_seq(),
                view.is_compressed(),
                view.body().to_vec(),
            ));
            file_reconstructed.push(view.reconstruct_original_from_source(&file_src, None, 65536)?);
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(sum_mem.record_count, 4);
    assert_eq!(sum_file.record_count, 4);
    assert_eq!(mem_bodies, file_bodies);
    assert_eq!(mem_reconstructed, file_reconstructed);
    assert_eq!(mem_bodies[1].2, b1);
    assert_eq!(mem_bodies[2].2, b2);
    assert_eq!(mem_bodies[3].2, b3);
    assert_eq!(mem_reconstructed[1], r1);
    assert_eq!(mem_reconstructed[2], r2);
    assert_eq!(mem_reconstructed[3], r3);

    let parsed = extract_records(&plugin);
    let env_r2 = VerifiedRecordEnvelope::from_source(&file_src, &parsed[2], None).unwrap();
    let mut dec_ret = RecordDecoder::new(DecodeLimits {
        retain_streamed_compressed_original: true,
        ..DecodeLimits::strict_subrecords()
    })
    .unwrap();
    let mut win_tiny = ReadWindow::new(32, &WindowBudget::default_autonomous()).unwrap();
    let view_r2 = dec_ret
        .decode_from_source(&file_src, &mut win_tiny, &env_r2, None)
        .unwrap();
    let held_r2 = view_r2.reconstruct_held_original(65536).unwrap();
    assert_eq!(held_r2, r2);

    file_src.close();
    let err_closed = view_r2
        .reconstruct_original_from_source(&file_src, None, 65536)
        .unwrap_err();
    assert!(matches!(
        err_closed.kind,
        DecodeErrorKind::Source(SourceError::HandleClosed { .. })
    ));
    assert_eq!(view_r2.reconstruct_held_original(65536).unwrap(), r2);

    let guard_replace = TempFileGuard::write("replace_same_len", &plugin);
    let guard_alt = TempFileGuard::write("replace_alt_src", &vec![0xAAu8; plugin.len()]);
    let file_rep = FileSource::open_with_share_mode(
        &guard_replace.path,
        ck_io::ShareMode::SharedAll,
        SourceGeneration::new(22),
    )
    .unwrap();
    let env_rep = VerifiedRecordEnvelope::from_source(&file_rep, &parsed[2], None).unwrap();
    let view_rep = dec_ret
        .decode_from_source(&file_rep, &mut win_tiny, &env_rep, None)
        .unwrap();

    let backup_path = guard_replace.path.with_extension("old_tmp");
    std::fs::rename(&guard_replace.path, &backup_path).unwrap();
    std::fs::copy(&guard_alt.path, &guard_replace.path).unwrap();

    let err_replaced = view_rep
        .reconstruct_original_from_source(&file_rep, None, 65536)
        .unwrap_err();
    drop(file_rep);
    let _ = std::fs::remove_file(&backup_path);
    assert!(matches!(
        err_replaced.kind,
        DecodeErrorKind::Source(SourceError::StaleSource {
            reason: StaleReason::PathTargetReplaced,
            ..
        })
    ));
}

#[test]
fn decoder_reuses_buffer_and_tracks_single_dynamic_lease_and_working_memory() {
    let small_body = make_sample_subrecord_body("SmallLease", 64);
    let med_body = make_sample_subrecord_body("MedLease", 4096);
    let large_body = make_sample_subrecord_body("LargeLease", 16_384);
    let r_small = make_compressed_record(b"MISC", 0x6001, &small_body, Compression::fast());
    let r_med = make_compressed_record(b"MISC", 0x6002, &med_body, Compression::fast());
    let r_large = make_compressed_record(b"MISC", 0x6003, &large_body, Compression::fast());
    let plugin = wrap_records_in_plugin(&[r_small, r_med, r_large]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(30));

    let e_small = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
    let e_med = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[2]).unwrap();
    let e_large = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[3]).unwrap();

    let too_small_tracker = WindowBudgetTracker::new(ZLIB_DECODER_WORKING_BYTES - 1);
    let err_init = RecordDecoder::with_budget_tracker(
        DecodeLimits::strict_subrecords(),
        too_small_tracker.clone(),
    )
    .unwrap_err();
    assert_eq!(err_init.category, DecodeErrorCategory::LimitExceeded);
    assert_eq!(too_small_tracker.in_use_bytes(), 0);

    let tracker = WindowBudgetTracker::new(ZLIB_DECODER_WORKING_BYTES + 24 * 1024);
    {
        let mut decoder =
            RecordDecoder::with_budget_tracker(DecodeLimits::strict_subrecords(), tracker.clone())
                .unwrap();
        let acc0 = decoder.memory_accounting();
        assert_eq!(acc0.working_decoder_bytes, ZLIB_DECODER_WORKING_BYTES);
        assert_eq!(acc0.stack_chunk_buffer_bytes, STREAM_CHUNK_STACK_BYTES);
        assert_eq!(acc0.output_buffer_capacity, 0);
        assert_eq!(acc0.total_tracked_bytes, ZLIB_DECODER_WORKING_BYTES);
        assert_eq!(tracker.in_use_bytes(), ZLIB_DECODER_WORKING_BYTES);

        let v1 = decoder
            .decode_from_memory_source(&mem, &e_small, None)
            .unwrap();
        assert_eq!(v1.body(), small_body.as_slice());
        let cap1 = decoder.output_capacity();
        assert_eq!(
            tracker.in_use_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap1 as u64
        );
        assert_eq!(
            decoder.leased_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap1 as u64
        );

        let v2 = decoder
            .decode_from_memory_source(&mem, &e_med, None)
            .unwrap();
        assert_eq!(v2.body(), med_body.as_slice());
        let cap2 = decoder.output_capacity();
        assert!(cap2 >= med_body.len());
        assert_eq!(
            tracker.in_use_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap2 as u64
        );
        assert_eq!(
            decoder.leased_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap2 as u64
        );

        let v3 = decoder
            .decode_from_memory_source(&mem, &e_large, None)
            .unwrap();
        assert_eq!(v3.body(), large_body.as_slice());
        let cap3 = decoder.output_capacity();
        assert!(cap3 >= large_body.len());
        assert_eq!(
            tracker.in_use_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap3 as u64
        );
        assert_eq!(
            decoder.leased_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap3 as u64
        );

        let v4 = decoder
            .decode_from_memory_source(&mem, &e_small, None)
            .unwrap();
        assert_eq!(v4.body(), small_body.as_slice());
        assert_eq!(decoder.output_capacity(), cap3);
        assert_eq!(
            tracker.in_use_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap3 as u64
        );
        assert_eq!(
            decoder.leased_bytes(),
            ZLIB_DECODER_WORKING_BYTES + cap3 as u64
        );

        decoder.release_output_buffer();
        assert_eq!(decoder.output_capacity(), 0);
        assert_eq!(decoder.leased_bytes(), ZLIB_DECODER_WORKING_BYTES);
        assert_eq!(tracker.in_use_bytes(), ZLIB_DECODER_WORKING_BYTES);
    }
    assert_eq!(tracker.in_use_bytes(), 0);
}

#[test]
fn subrecord_policy_distinguishes_opaque_from_zlib_error() {
    let opaque_body = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01];
    let r_opaque = make_compressed_record(b"MISC", 0x7001, &opaque_body, Compression::default());
    let plugin = wrap_records_in_plugin(&[r_opaque]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(40));
    let env = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();

    let mut dec_allow = RecordDecoder::new(DecodeLimits {
        subrecord_policy: SubrecordPolicy::AllowOpaque,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let v_allow = dec_allow
        .decode_from_memory_source(&mem, &env, None)
        .unwrap();
    assert_eq!(v_allow.body(), opaque_body.as_slice());
    assert_eq!(v_allow.subrecord_layout(), DecodedSubrecordLayout::Opaque);

    let mut dec_deferred = RecordDecoder::new(DecodeLimits {
        subrecord_policy: SubrecordPolicy::Deferred,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let v_def = dec_deferred
        .decode_from_memory_source(&mem, &env, None)
        .unwrap();
    assert_eq!(v_def.subrecord_layout(), DecodedSubrecordLayout::Unchecked);

    let mut dec_strict = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let err = dec_strict
        .decode_from_memory_source(&mem, &env, None)
        .unwrap_err();
    assert_eq!(err.category, DecodeErrorCategory::Malformed);
    assert!(matches!(
        err.kind,
        DecodeErrorKind::SubrecordValidationFailed(_)
    ));
}

#[test]
fn budget_reuses_only_capacity_that_fits_next_record() {
    let large_body = vec![b'A'; 60 * 1024];
    let medium_body = vec![b'B'; 30 * 1024];
    let excessive = vec![b'C'; 35 * 1024];
    let recs = [
        make_compressed_record(b"MISC", 1, &large_body, Compression::best()),
        make_compressed_record(b"MISC", 2, &medium_body, Compression::none()),
        make_compressed_record(b"MISC", 3, &excessive, Compression::none()),
    ];
    let plugin = wrap_records_in_plugin(&recs);
    let parsed = extract_records(&plugin);
    let source = ControlledSource::new_strong(plugin, 6700, 4096);
    let envs: Vec<_> = parsed[1..]
        .iter()
        .map(|e| VerifiedRecordEnvelope::from_source(&source, e, None).unwrap())
        .collect();
    let tracker = WindowBudgetTracker::new(ZLIB_DECODER_WORKING_BYTES + 64 * 1024 + 13);
    let other = tracker.try_reserve(13).unwrap();
    let limits = DecodeLimits {
        retain_streamed_compressed_original: true,
        ..DecodeLimits::load_lab_default()
    };
    for order in [[0, 1], [1, 0]] {
        let mut decoder = RecordDecoder::with_budget_tracker(limits, tracker.clone()).unwrap();
        let mut window = ReadWindow::new(1, &WindowBudget::default_autonomous()).unwrap();
        for i in order {
            let v = decoder
                .decode_from_source(&source, &mut window, &envs[i], None)
                .unwrap();
            assert_eq!(v.body(), [&large_body, &medium_body][i]);
            assert_eq!(v.reconstruct_held_original(65536).unwrap(), recs[i]);
            assert_eq!(tracker.in_use_bytes(), decoder.leased_bytes() + 13);
            assert!(tracker.in_use_bytes() <= tracker.limit_bytes());
        }
        let err = decoder
            .decode_from_source(&source, &mut window, &envs[2], None)
            .unwrap_err();
        assert!(matches!(
            err.kind,
            DecodeErrorKind::Source(SourceError::BudgetExceeded { .. })
        ));
        let i = order[0];
        assert_eq!(
            decoder
                .decode_from_source(&source, &mut window, &envs[i], None)
                .unwrap()
                .body(),
            [&large_body, &medium_body][i]
        );
        if i == 0 {
            decoder.release_output_buffer();
            assert_eq!(decoder.leased_bytes(), ZLIB_DECODER_WORKING_BYTES);
            assert_eq!(tracker.in_use_bytes(), ZLIB_DECODER_WORKING_BYTES + 13);
        }
        drop(decoder);
        assert_eq!(tracker.in_use_bytes(), 13);
    }
    drop(other);
    assert_eq!(tracker.in_use_bytes(), 0);
}
