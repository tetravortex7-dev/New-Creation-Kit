mod common;

use ck_format::{
    parse_group_header, parse_raw_header, parse_subrecords, walk_plugin, ByteSpan, ErrorCategory,
    ErrorKind, FourCc, HedrFields, Limits, PluginParser, RecordHeader, SubrecordIter,
    SubrecordPolicy, FOURCC_DATA, FOURCC_GRUP, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4, FOURCC_XXXX,
    RECORD_FLAG_COMPRESSED,
};
use common::{
    append_subrecord, make_compressed_record, make_group, make_minimal_tes4, make_record,
    make_tes4_with_extras,
};

fn walk_err(bytes: &[u8], limits: Limits, policy: SubrecordPolicy) -> ck_format::FormatError {
    walk_plugin(bytes, limits, policy, |_| Ok(())).unwrap_err()
}

#[test]
fn empty_and_every_header_truncation_length() {
    let err0 = walk_err(&[], Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err0.category, ErrorCategory::Malformed);
    assert_eq!(err0.kind, ErrorKind::TruncatedHeader);
    assert_eq!(err0.offset, 0);
    assert_eq!(err0.expected, Some(24));
    assert_eq!(err0.available, Some(0));

    let valid = make_minimal_tes4();
    for len in 1..24 {
        let err = walk_err(&valid[..len], Limits::default(), SubrecordPolicy::Strict);
        assert_eq!(err.category, ErrorCategory::Malformed);
        assert_eq!(err.kind, ErrorKind::TruncatedHeader);
        assert_eq!(err.offset, 0);
        assert_eq!(err.expected, Some(24));
        assert_eq!(err.available, Some(len as u64));

        assert_eq!(
            parse_raw_header(&valid[..len], 0).unwrap_err().kind,
            ErrorKind::TruncatedHeader
        );
    }

    for extra in 1..24 {
        let mut with_tail = valid.clone();
        with_tail.resize(valid.len() + extra, 0xCC);
        let err = walk_err(&with_tail, Limits::default(), SubrecordPolicy::Strict);
        assert_eq!(err.category, ErrorCategory::Malformed);
        assert_eq!(err.kind, ErrorKind::TruncatedHeader);
        assert_eq!(err.offset, valid.len() as u64);
        assert_eq!(err.expected, Some(24));
        assert_eq!(err.available, Some(extra as u64));
        assert!(err.group.is_none());
    }

    for inner_tail in 1..24 {
        let mut file = valid.clone();
        let bad_grp = make_group(*b"KYWD", 0, [0; 8], &vec![0xAA; inner_tail]);
        file.extend_from_slice(&bad_grp);
        let err = walk_err(&file, Limits::default(), SubrecordPolicy::Strict);
        assert_eq!(err.category, ErrorCategory::Malformed);
        assert_eq!(err.kind, ErrorKind::TruncatedHeader);
        assert_eq!(err.offset, valid.len() as u64 + 24);
        assert_eq!(err.available, Some(inner_tail as u64));
        assert!(err.group.is_some());
    }
}

#[test]
fn tes4_hedr_duplicate_and_master_data_errors() {
    let mut non_tes4 = vec![0u8; 24];
    non_tes4[0..4].copy_from_slice(b"NOPE");
    let err = walk_err(&non_tes4, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::InvalidTes4Header);

    let grup_first = make_group(*b"KYWD", 0, [0; 8], &[]);
    let err = walk_err(&grup_first, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::InvalidTes4Header);

    let mut comp_tes4 = make_minimal_tes4();
    comp_tes4[8..12].copy_from_slice(&RECORD_FLAG_COMPRESSED.to_le_bytes());
    let err = walk_err(&comp_tes4, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::CompressedTes4Header);
    assert_eq!(err.record_seq, Some(0));

    let short_tes4 = make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: 0,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &[0u8; 10],
    );
    let err = walk_err(&short_tes4, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::InvalidHedrSubrecord);

    let mut bad_hedr_tag = make_minimal_tes4();
    bad_hedr_tag[24] = b'X';
    let err = walk_err(&bad_hedr_tag, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::InvalidHedrSubrecord);

    let mut bad_hedr_len = Vec::new();
    append_subrecord(&mut bad_hedr_len, FOURCC_HEDR.0, &[0u8; 13]);
    let bad_hedr_rec = make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: 0,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &bad_hedr_len,
    );
    assert_eq!(
        walk_err(&bad_hedr_rec, Limits::default(), SubrecordPolicy::Strict).kind,
        ErrorKind::InvalidHedrSubrecord
    );

    let mut xxxx_hedr = Vec::new();
    xxxx_hedr.extend_from_slice(&FOURCC_XXXX.0);
    xxxx_hedr.extend_from_slice(&4u16.to_le_bytes());
    xxxx_hedr.extend_from_slice(&12u32.to_le_bytes());
    xxxx_hedr.extend_from_slice(&FOURCC_HEDR.0);
    xxxx_hedr.extend_from_slice(&0u16.to_le_bytes());
    xxxx_hedr.extend_from_slice(&[0u8; 12]);
    let xxxx_hedr_rec = make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: 0,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &xxxx_hedr,
    );
    assert_eq!(
        walk_err(&xxxx_hedr_rec, Limits::default(), SubrecordPolicy::Strict).kind,
        ErrorKind::InvalidHedrSubrecord
    );

    let mut dup_top = make_minimal_tes4();
    dup_top.extend_from_slice(&make_minimal_tes4());
    let err = walk_err(&dup_top, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::DuplicateTes4Header);
    assert_eq!(err.offset, 42);

    let mut dup_in_grp = make_minimal_tes4();
    dup_in_grp.extend_from_slice(&make_group(*b"TES4", 0, [0; 8], &make_minimal_tes4()));
    let err = walk_err(&dup_in_grp, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::DuplicateTes4Header);
    assert_eq!(err.offset, 66);
    assert!(err.group.is_some());

    let orphan_data = make_tes4_with_extras(
        0,
        HedrFields {
            version_bits: 1.0f32.to_bits(),
            num_records: 0,
            next_form_id: 0x800,
        },
        &[],
        &[(FOURCC_DATA.0, &0u64.to_le_bytes())],
    );
    assert_eq!(
        walk_err(&orphan_data, Limits::default(), SubrecordPolicy::Strict).kind,
        ErrorKind::UnpairedMasterData
    );

    let double_data = make_tes4_with_extras(
        0,
        HedrFields {
            version_bits: 1.0f32.to_bits(),
            num_records: 0,
            next_form_id: 0x800,
        },
        &[(b"Fallout4.esm\0", Some(0))],
        &[(FOURCC_DATA.0, &0u64.to_le_bytes())],
    );
    assert_eq!(
        walk_err(&double_data, Limits::default(), SubrecordPolicy::Strict).kind,
        ErrorKind::UnpairedMasterData
    );

    let mut bad_mdata_payload = Vec::new();
    let mut h = Vec::new();
    HedrFields {
        version_bits: 1.0f32.to_bits(),
        num_records: 0,
        next_form_id: 0x800,
    }
    .write_to(&mut h);
    append_subrecord(&mut bad_mdata_payload, FOURCC_HEDR.0, &h);
    append_subrecord(&mut bad_mdata_payload, FOURCC_MAST.0, b"A.esm\0");
    append_subrecord(&mut bad_mdata_payload, FOURCC_DATA.0, &[0u8; 4]);
    let bad_mdata = make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: 0,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &bad_mdata_payload,
    );
    assert_eq!(
        walk_err(&bad_mdata, Limits::default(), SubrecordPolicy::Strict).kind,
        ErrorKind::InvalidMasterData
    );
}

#[test]
fn group_and_record_bounds_including_exceeding_parent_with_sufficient_file_length() {
    let valid = make_minimal_tes4();

    for bad_sz in [0u32, 12, 23] {
        let mut f = valid.clone();
        f.extend_from_slice(&FOURCC_GRUP.0);
        f.extend_from_slice(&bad_sz.to_le_bytes());
        f.extend_from_slice(&[0u8; 16]);
        let err = walk_err(&f, Limits::default(), SubrecordPolicy::Strict);
        assert_eq!(err.kind, ErrorKind::MalformedGroupSize);
        assert_eq!(err.offset, 42);
        assert_eq!(
            parse_group_header(&f[42..66], 42).unwrap_err().kind,
            ErrorKind::MalformedGroupSize
        );
    }

    let mut trunc_grp = valid.clone();
    trunc_grp.extend_from_slice(&FOURCC_GRUP.0);
    trunc_grp.extend_from_slice(&100u32.to_le_bytes());
    trunc_grp.extend_from_slice(&[0u8; 16]);
    let err = walk_err(&trunc_grp, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::TruncatedGroup);

    let mut inner_bad = Vec::new();
    inner_bad.extend_from_slice(&FOURCC_GRUP.0);
    inner_bad.extend_from_slice(&48u32.to_le_bytes());
    inner_bad.extend_from_slice(&[0u8; 16]);
    let outer = make_group(*b"WRLD", 0, [0; 8], &inner_bad);
    let mut file = valid.clone();
    file.extend_from_slice(&outer);
    file.extend_from_slice(&make_group(*b"KYWD", 0, [0; 8], &[]));
    file.extend_from_slice(&make_group(*b"KYWD", 0, [0; 8], &[]));
    let err = walk_err(&file, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.category, ErrorCategory::Malformed);
    assert_eq!(err.kind, ErrorKind::GroupExceedsParent);
    assert_eq!(err.offset, 42 + 24);
    assert_eq!(err.group.unwrap().group_id, 0);

    let mut bad_rec_hdr = Vec::new();
    RecordHeader {
        record_type: FourCc(*b"WEAP"),
        data_size: 40,
        flags: 0,
        form_id: 0x800,
        timestamp: 0,
        version_control_info: 0,
        internal_version: 131,
        unknown: 0,
    }
    .write_to(&mut bad_rec_hdr);
    let parent_grp = make_group(*b"WEAP", 0, [0; 8], &bad_rec_hdr);
    let mut rec_exceeds_parent = valid.clone();
    rec_exceeds_parent.extend_from_slice(&parent_grp);
    rec_exceeds_parent.extend_from_slice(&[0u8; 200]);
    let err = walk_err(
        &rec_exceeds_parent,
        Limits::default(),
        SubrecordPolicy::Strict,
    );
    assert_eq!(err.category, ErrorCategory::Malformed);
    assert_eq!(err.kind, ErrorKind::RecordExceedsParent);
    assert_eq!(err.offset, 42 + 24);
    assert_eq!(err.record_seq, Some(1));
    assert_eq!(err.group.unwrap().group_id, 0);

    let mut rec_eof = valid.clone();
    rec_eof.extend_from_slice(&bad_rec_hdr);
    let err = walk_err(&rec_eof, Limits::default(), SubrecordPolicy::Strict);
    assert_eq!(err.kind, ErrorKind::TruncatedPayload);
    assert_eq!(err.record_seq, Some(1));
}

#[test]
fn compressed_header_too_small_and_overflow_checks() {
    let valid = make_minimal_tes4();
    for sz in 0usize..=4 {
        let mut f = valid.clone();
        let rec = make_record(
            RecordHeader {
                record_type: FourCc(*b"LAND"),
                data_size: 0,
                flags: RECORD_FLAG_COMPRESSED,
                form_id: 0x800,
                timestamp: 0,
                version_control_info: 0,
                internal_version: 131,
                unknown: 0,
            },
            &vec![0u8; sz],
        );
        f.extend_from_slice(&rec);
        let err = walk_err(&f, Limits::default(), SubrecordPolicy::Strict);
        assert_eq!(err.category, ErrorCategory::Malformed);
        assert_eq!(err.kind, ErrorKind::CompressedHeaderTooSmall);
        assert_eq!(err.record_seq, Some(1));
    }

    let overflow_span = ByteSpan::new(u64::MAX - 2, 10);
    assert!(overflow_span.checked_end().is_none());
    let mut sub_bytes = Vec::new();
    append_subrecord(&mut sub_bytes, *b"EDID", b"abc\0");
    let mut iter = SubrecordIter::new(&sub_bytes, u64::MAX - 2);
    let err = iter.next().unwrap().unwrap_err();
    assert_eq!(err.kind, ErrorKind::OffsetOverflow);

    let mut parser = PluginParser::new(u64::MAX, Limits::default(), SubrecordPolicy::Strict);
    let err = parser.next_step(u64::MAX - 10, &[0u8; 32]).unwrap_err();
    assert_eq!(err.kind, ErrorKind::OffsetOverflow);
}

#[test]
fn malformed_subrecords_and_invalid_xxxx_variants() {
    let mut bad_size = Vec::new();
    bad_size.extend_from_slice(&FOURCC_XXXX.0);
    bad_size.extend_from_slice(&2u16.to_le_bytes());
    bad_size.extend_from_slice(&[0u8; 2]);
    assert_eq!(
        parse_subrecords(&bad_size, 100).unwrap_err().kind,
        ErrorKind::InvalidXxxxSize
    );

    let mut trunc_xxxx_data = Vec::new();
    trunc_xxxx_data.extend_from_slice(&FOURCC_XXXX.0);
    trunc_xxxx_data.extend_from_slice(&4u16.to_le_bytes());
    trunc_xxxx_data.extend_from_slice(&[1, 2, 3]);
    assert_eq!(
        parse_subrecords(&trunc_xxxx_data, 100).unwrap_err().kind,
        ErrorKind::TruncatedSubrecordData
    );

    let mut dangling = Vec::new();
    dangling.extend_from_slice(&FOURCC_XXXX.0);
    dangling.extend_from_slice(&4u16.to_le_bytes());
    dangling.extend_from_slice(&16u32.to_le_bytes());
    assert_eq!(
        parse_subrecords(&dangling, 100).unwrap_err().kind,
        ErrorKind::DanglingXxxx
    );

    let mut nested = Vec::new();
    nested.extend_from_slice(&FOURCC_XXXX.0);
    nested.extend_from_slice(&4u16.to_le_bytes());
    nested.extend_from_slice(&4u32.to_le_bytes());
    nested.extend_from_slice(&FOURCC_XXXX.0);
    nested.extend_from_slice(&4u16.to_le_bytes());
    nested.extend_from_slice(&4u32.to_le_bytes());
    nested.extend_from_slice(b"DATA");
    nested.extend_from_slice(&0u16.to_le_bytes());
    nested.extend_from_slice(&[0u8; 4]);
    assert_eq!(
        parse_subrecords(&nested, 100).unwrap_err().kind,
        ErrorKind::NestedXxxx
    );

    let mut trunc_next_hdr = Vec::new();
    trunc_next_hdr.extend_from_slice(&FOURCC_XXXX.0);
    trunc_next_hdr.extend_from_slice(&4u16.to_le_bytes());
    trunc_next_hdr.extend_from_slice(&4u32.to_le_bytes());
    trunc_next_hdr.extend_from_slice(b"DAT");
    assert_eq!(
        parse_subrecords(&trunc_next_hdr, 100).unwrap_err().kind,
        ErrorKind::TruncatedSubrecordHeader
    );

    let mut ext_oob = Vec::new();
    ext_oob.extend_from_slice(&FOURCC_XXXX.0);
    ext_oob.extend_from_slice(&4u16.to_le_bytes());
    ext_oob.extend_from_slice(&u32::MAX.to_le_bytes());
    ext_oob.extend_from_slice(b"DATA");
    ext_oob.extend_from_slice(&0u16.to_le_bytes());
    ext_oob.extend_from_slice(&[1, 2, 3, 4]);
    assert_eq!(
        parse_subrecords(&ext_oob, 100).unwrap_err().kind,
        ErrorKind::TruncatedSubrecordData
    );

    let mut file_with_bad_xxxx = make_minimal_tes4();
    file_with_bad_xxxx.extend_from_slice(&make_record(
        RecordHeader {
            record_type: FourCc(*b"WEAP"),
            data_size: 0,
            flags: 0,
            form_id: 0x800,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &dangling,
    ));
    let err = walk_err(
        &file_with_bad_xxxx,
        Limits::default(),
        SubrecordPolicy::Strict,
    );
    assert_eq!(err.category, ErrorCategory::Malformed);
    assert_eq!(err.kind, ErrorKind::DanglingXxxx);
    assert_eq!(err.record_seq, Some(1));
    assert_eq!(err.offset, 42 + 24);
}

#[test]
fn quotas_are_distinct_limit_exceeded_errors() {
    let tes4 = make_minimal_tes4();

    let mut nested = Vec::new();
    for _ in 0..5 {
        nested = make_group(*b"CELL", 0, [0; 8], &nested);
    }
    let mut depth_file = tes4.clone();
    depth_file.extend_from_slice(&nested);
    let ok_lim = Limits {
        max_group_depth: 5,
        ..Limits::default()
    };
    assert!(walk_plugin(&depth_file, ok_lim, SubrecordPolicy::Strict, |_| Ok(())).is_ok());
    let fail_lim = Limits {
        max_group_depth: 4,
        ..Limits::default()
    };
    let err = walk_err(&depth_file, fail_lim, SubrecordPolicy::Strict);
    assert_eq!(err.category, ErrorCategory::LimitExceeded);
    assert_eq!(err.kind, ErrorKind::GroupDepthExceeded);

    let mut grp_cnt_file = tes4.clone();
    for _ in 0..4 {
        grp_cnt_file.extend_from_slice(&make_group(*b"KYWD", 0, [0; 8], &[]));
    }
    assert!(walk_plugin(
        &grp_cnt_file,
        Limits {
            max_total_groups: 4,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
        |_| Ok(())
    )
    .is_ok());
    let err = walk_err(
        &grp_cnt_file,
        Limits {
            max_total_groups: 3,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
    );
    assert_eq!(err.category, ErrorCategory::LimitExceeded);
    assert_eq!(err.kind, ErrorKind::GroupCountExceeded);

    let mut rec_cnt_file = tes4.clone();
    for i in 0..3u32 {
        rec_cnt_file.extend_from_slice(&make_record(
            RecordHeader {
                record_type: FourCc(*b"KYWD"),
                data_size: 0,
                flags: 0,
                form_id: 0x800 + i,
                timestamp: 0,
                version_control_info: 0,
                internal_version: 131,
                unknown: 0,
            },
            &[],
        ));
    }
    assert!(walk_plugin(
        &rec_cnt_file,
        Limits {
            max_total_records: 4,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
        |_| Ok(())
    )
    .is_ok());
    let err = walk_err(
        &rec_cnt_file,
        Limits {
            max_total_records: 3,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
    );
    assert_eq!(err.category, ErrorCategory::LimitExceeded);
    assert_eq!(err.kind, ErrorKind::RecordCountExceeded);

    let mut comp_file = tes4.clone();
    comp_file.extend_from_slice(&make_compressed_record(
        RecordHeader {
            record_type: FourCc(*b"LAND"),
            data_size: 0,
            flags: 0,
            form_id: 0x900,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        1024,
        &[0x78, 0x9C, 1, 2, 3, 4],
    ));
    let err = walk_err(
        &comp_file,
        Limits {
            max_single_record_bytes: 512,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
    );
    assert_eq!(err.category, ErrorCategory::LimitExceeded);
    assert_eq!(err.kind, ErrorKind::OversizedRecord);

    let err_total = walk_err(
        &comp_file,
        Limits {
            max_total_decoded_bytes: 1000,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
    );
    assert_eq!(err_total.category, ErrorCategory::LimitExceeded);
    assert_eq!(err_total.kind, ErrorKind::TotalDecodedBytesExceeded);
    assert_eq!(err_total.record_seq, Some(1));

    assert!(walk_plugin(
        &comp_file,
        Limits {
            max_total_decoded_bytes: 18 + 1024,
            ..Limits::default()
        },
        SubrecordPolicy::Strict,
        |_| Ok(())
    )
    .is_ok());
}

#[test]
fn byte_span_slice_rejects_overflowing_absolute_span_and_window_ends() {
    let err_span_max = ByteSpan::new(u64::MAX, 1)
        .slice(u64::MAX, &[0])
        .unwrap_err();
    assert_eq!(err_span_max.category, ErrorCategory::Malformed);
    assert_eq!(err_span_max.kind, ErrorKind::OffsetOverflow);
    assert_eq!(err_span_max.offset, u64::MAX);

    let err_span_wrap = ByteSpan::new(u64::MAX - 1, 2)
        .slice(u64::MAX - 1, &[1, 2])
        .unwrap_err();
    assert_eq!(err_span_wrap.kind, ErrorKind::OffsetOverflow);
    assert_eq!(err_span_wrap.offset, u64::MAX - 1);

    let err_win_max = ByteSpan::new(u64::MAX, 0)
        .slice(u64::MAX, &[0])
        .unwrap_err();
    assert_eq!(err_win_max.kind, ErrorKind::OffsetOverflow);
    assert_eq!(err_win_max.offset, u64::MAX);

    let err_win_wrap = ByteSpan::new(u64::MAX - 2, 2)
        .slice(u64::MAX - 2, &[1, 2, 3])
        .unwrap_err();
    assert_eq!(err_win_wrap.kind, ErrorKind::OffsetOverflow);
    assert_eq!(err_win_wrap.offset, u64::MAX - 2);

    assert_eq!(
        ByteSpan::new(u64::MAX - 2, 2)
            .slice(u64::MAX - 2, &[0xAA, 0xBB])
            .unwrap(),
        &[0xAA, 0xBB]
    );
    assert_eq!(
        ByteSpan::new(u64::MAX, 0).slice(u64::MAX, &[]).unwrap(),
        &[]
    );

    let err_oob_before = ByteSpan::new(9, 1).slice(10, &[1, 2, 3]).unwrap_err();
    assert_eq!(err_oob_before.kind, ErrorKind::IndexOutOfRange);

    let err_oob_after = ByteSpan::new(10, 5).slice(10, &[1, 2, 3]).unwrap_err();
    assert_eq!(err_oob_after.kind, ErrorKind::IndexOutOfRange);
    assert_eq!(err_oob_after.expected, Some(5));
    assert_eq!(err_oob_after.available, Some(3));
}
