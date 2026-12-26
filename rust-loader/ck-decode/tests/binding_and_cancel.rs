mod common;

use ck_decode::{
    walk_and_decode_source, walk_and_decode_source_for_publication, DecodeErrorCategory,
    DecodeErrorKind, DecodeLimits, RecordDecoder, VerifiedRecordEnvelope,
};
use ck_format::{
    ByteSpan, CompressedEnvelope, FourCc, Limits, RecordPayload, SubrecordPolicy,
    UncompressedLayout, FOURCC_TES4, RECORD_FLAG_COMPRESSED,
};
use ck_io::{
    ByteSource, CancelToken, MemorySource, ReadWindow, SourceError, SourceGeneration, WindowBudget,
};
use common::{
    extract_records, make_compressed_record, make_record, make_sample_subrecord_body,
    wrap_records_in_plugin, ControlledSource,
};
use flate2::Compression;

#[test]
fn enforces_full_24byte_header_verification_and_source_binding_invariants() {
    let body = make_sample_subrecord_body("BoundRec", 64);
    let r_comp = make_compressed_record(b"MISC", 0x8501, &body, Compression::default());
    let plugin = wrap_records_in_plugin(&[r_comp]);
    let parsed = extract_records(&plugin);
    let src_a = MemorySource::from_vec(plugin.clone(), SourceGeneration::new(500));
    let src_b_same_gen = MemorySource::from_vec(plugin.clone(), SourceGeneration::new(500));

    let env_a = VerifiedRecordEnvelope::from_memory_source(&src_a, &parsed[1]).unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();
    let mut window = ReadWindow::new(4096, &WindowBudget::default_autonomous()).unwrap();

    let err_mem_bind = decoder
        .decode_from_memory_source(&src_b_same_gen, &env_a, None)
        .unwrap_err();
    assert_eq!(err_mem_bind.category, DecodeErrorCategory::BindingMismatch);

    let err_bind = decoder
        .decode_from_source(&src_b_same_gen, &mut window, &env_a, None)
        .unwrap_err();
    assert_eq!(err_bind.category, DecodeErrorCategory::BindingMismatch);
    assert!(matches!(
        err_bind.kind,
        DecodeErrorKind::SourceBindingMismatch { .. }
    ));

    let view_a = decoder
        .decode_from_source(&src_a, &mut window, &env_a, None)
        .unwrap();
    let err_recon = view_a
        .reconstruct_original_from_source(&src_b_same_gen, None, 4096)
        .unwrap_err();
    assert_eq!(err_recon.category, DecodeErrorCategory::BindingMismatch);

    let mut bad_type = parsed[1].clone();
    bad_type.header.record_type = FourCc(*b"LCTN");
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_type)
            .unwrap_err()
            .kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));

    let mut bad_formid = parsed[1].clone();
    bad_formid.header.form_id ^= 1;
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_formid)
            .unwrap_err()
            .kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));

    let mut bad_flags = parsed[1].clone();
    bad_flags.header.flags |= 0x0000_0020;
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_flags)
            .unwrap_err()
            .kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));

    let mut bad_tail_ts = parsed[1].clone();
    bad_tail_ts.header.timestamp ^= 1;
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_tail_ts)
            .unwrap_err()
            .kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));

    let mut bad_tail_vc = parsed[1].clone();
    bad_tail_vc.header.version_control_info ^= 1;
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_tail_vc)
            .unwrap_err()
            .kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));

    let mut bad_tail_unk = parsed[1].clone();
    bad_tail_unk.header.unknown ^= 1;
    assert!(matches!(
        VerifiedRecordEnvelope::from_source(&src_a, &bad_tail_unk, None)
            .unwrap_err()
            .kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));

    let mut bad_variant = parsed[1].clone();
    bad_variant.payload = RecordPayload::Uncompressed {
        layout: UncompressedLayout::Unchecked,
    };
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_variant)
            .unwrap_err()
            .kind,
        DecodeErrorKind::EnvelopeMismatch { .. }
    ));

    let mut bad_tes4 = parsed[1].clone();
    bad_tes4.header.record_type = FOURCC_TES4;
    bad_tes4.header.flags |= RECORD_FLAG_COMPRESSED;
    assert_eq!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &bad_tes4)
            .unwrap_err()
            .kind,
        DecodeErrorKind::CompressedTes4NotAllowed
    );

    let mut empty_stream = parsed[1].clone();
    empty_stream.header.data_size = 4;
    empty_stream.payload_span.len = 4;
    empty_stream.payload = RecordPayload::Compressed(CompressedEnvelope {
        declared_uncompressed_size: 0,
        stream_span: ByteSpan::new(empty_stream.payload_span.offset + 4, 0),
    });
    assert_eq!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &empty_stream)
            .unwrap_err()
            .kind,
        DecodeErrorKind::EmptyCompressedStream
    );

    let mut oob = parsed[1].clone();
    oob.payload_span.offset = src_a.len();
    oob.header_span.offset = src_a.len() - 24;
    assert!(matches!(
        VerifiedRecordEnvelope::from_memory_source(&src_a, &oob)
            .unwrap_err()
            .kind,
        DecodeErrorKind::EnvelopeOutOfBounds { .. }
    ));

    let mut_src = ControlledSource::new_unproven(plugin, 510);
    let env_mut = VerifiedRecordEnvelope::from_source(&mut_src, &parsed[1], None).unwrap();
    mut_src.overwrite_byte_in_place(parsed[1].header_span.offset as usize + 12, 0xFF);
    let err_tampered_live = decoder
        .decode_from_source(&mut_src, &mut window, &env_mut, None)
        .unwrap_err();
    assert!(matches!(
        err_tampered_live.kind,
        DecodeErrorKind::HeaderMismatch { .. }
    ));
}

#[test]
fn cancellation_including_final_read_and_pre_callback_and_stale_source_fail_closed() {
    let body = make_sample_subrecord_body("CancelAndStale", 2048);
    let r_uncomp = make_record(b"MISC", 0, 0x8600, 0, 0, 131, 0, &body);
    let r_comp = make_compressed_record(b"MISC", 0x8601, &body, Compression::none());
    let plugin_u = wrap_records_in_plugin(&[r_uncomp]);
    let plugin_c = wrap_records_in_plugin(&[r_comp]);
    let parsed_u = extract_records(&plugin_u);
    let parsed_c = extract_records(&plugin_c);

    let pre_cancel = CancelToken::new();
    pre_cancel.cancel();
    let mem = MemorySource::from_vec(plugin_c.clone(), SourceGeneration::new(600));
    let env_mem = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed_c[1]).unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();
    let err_pre = decoder
        .decode_from_memory_source(&mem, &env_mem, Some(&pre_cancel))
        .unwrap_err();
    assert_eq!(err_pre.category, DecodeErrorCategory::Cancelled);

    let final_read_cancel_u = CancelToken::new();
    let src_final_u = ControlledSource::new_strong(plugin_u.clone(), 605, 65536)
        .with_cancel_after_reads(2, final_read_cancel_u.clone());
    let env_final_u =
        VerifiedRecordEnvelope::from_source(&src_final_u, &parsed_u[1], None).unwrap();
    let mut win_big = ReadWindow::new(65536, &WindowBudget::default_autonomous()).unwrap();
    let err_final_u = decoder
        .decode_from_source(
            &src_final_u,
            &mut win_big,
            &env_final_u,
            Some(&final_read_cancel_u),
        )
        .unwrap_err();
    assert_eq!(err_final_u.category, DecodeErrorCategory::Cancelled);

    let final_walk_cancel = CancelToken::new();
    let src_walk_u = ControlledSource::new_strong(plugin_u, 606, 65536)
        .with_cancel_after_reads(1, final_walk_cancel.clone());
    let mut win_walk = ReadWindow::new(65536, &WindowBudget::default_autonomous()).unwrap();
    let mut cb_calls = 0usize;
    let err_walk = walk_and_decode_source(
        &src_walk_u,
        &mut win_walk,
        &mut decoder,
        Limits::load_lab_default(),
        SubrecordPolicy::AllowOpaque,
        Some(&final_walk_cancel),
        |_| {
            cb_calls += 1;
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(err_walk.category, DecodeErrorCategory::Cancelled);
    assert_eq!(cb_calls, 0);

    let mid_cancel = CancelToken::new();
    let cancel_src = ControlledSource::new_strong(plugin_c.clone(), 601, 16)
        .with_cancel_after_reads(6, mid_cancel.clone());
    let env_cancel = VerifiedRecordEnvelope::from_source(&cancel_src, &parsed_c[1], None).unwrap();
    let mut dec_mid = RecordDecoder::new(DecodeLimits {
        stream_chunk_bytes: 16,
        ..DecodeLimits::load_lab_default()
    })
    .unwrap();
    let mut win = ReadWindow::new(16, &WindowBudget::default_autonomous()).unwrap();
    let err_mid = dec_mid
        .decode_from_source(&cancel_src, &mut win, &env_cancel, Some(&mid_cancel))
        .unwrap_err();
    assert_eq!(err_mid.category, DecodeErrorCategory::Cancelled);
    assert!(matches!(err_mid.kind, DecodeErrorKind::Cancelled { consumed } if consumed > 0));

    let ok_after = dec_mid
        .decode_from_memory_source(&mem, &env_mem, None)
        .unwrap();
    assert_eq!(ok_after.body(), body.as_slice());

    let unproven = ControlledSource::new_unproven(plugin_c.clone(), 602);
    let mut win_pub = ReadWindow::new(4096, &WindowBudget::default_autonomous()).unwrap();
    let err_pub = walk_and_decode_source_for_publication(
        &unproven,
        &mut win_pub,
        &mut decoder,
        Limits::load_lab_default(),
        SubrecordPolicy::AllowOpaque,
        None,
        |_| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(
        err_pub.kind,
        DecodeErrorKind::Source(SourceError::ImmutabilityUnproven { .. })
    ));

    let stale_src = ControlledSource::new_unproven(plugin_c, 603).with_stale_after_reads(3);
    let env_stale = VerifiedRecordEnvelope::from_source(&stale_src, &parsed_c[1], None).unwrap();
    let mut win_stale = ReadWindow::new(4096, &WindowBudget::default_autonomous()).unwrap();
    let err_stale = decoder
        .decode_from_source(&stale_src, &mut win_stale, &env_stale, None)
        .unwrap_err();
    assert!(matches!(
        err_stale.kind,
        DecodeErrorKind::Source(SourceError::StaleSource { .. })
    ));

    let r_empty_u = make_record(b"MISC", 0, 0x8602, 0, 0, 131, 0, &[]);
    let p_empty_u = wrap_records_in_plugin(&[r_empty_u]);
    let parsed_eu = extract_records(&p_empty_u);
    let stale_zero = ControlledSource::new_unproven(p_empty_u, 604);
    let env_zero = VerifiedRecordEnvelope::from_source(&stale_zero, &parsed_eu[1], None).unwrap();
    stale_zero.trigger_stale();
    let err_zero_stale = decoder
        .decode_from_source(&stale_zero, &mut win_stale, &env_zero, None)
        .unwrap_err();
    assert!(matches!(
        err_zero_stale.kind,
        DecodeErrorKind::Source(SourceError::StaleSource { .. })
    ));
}
