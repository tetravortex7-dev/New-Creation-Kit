mod common;

use ck_format::{
    parse_raw_header, parse_subrecords, reconstruct_from_bytes, verify_roundtrip, walk_plugin,
    ByteSpan, FourCc, GroupLabelKind, GroupType, HedrFields, Limits, PluginParser, RecordHeader,
    RecordPayload, RecordSemantics, StepOutcome, SubrecordPolicy, SubrecordSizeKind,
    UncompressedLayout, WalkEvent, FILE_FLAG_ESL, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, FOURCC_TES4,
    RECORD_FLAG_COMPRESSED,
};
use common::{
    append_subrecord, append_xxxx_subrecord, load_lab_meta_fnv64, make_compressed_record,
    make_group, make_minimal_tes4, make_record, make_tes4_with_extras,
};

#[test]
fn tes4_only_preserves_exact_bits_masters_and_unknown_flags() {
    let flags = FILE_FLAG_ESM | FILE_FLAG_LOCALIZED | FILE_FLAG_ESL | 0xA000_0040;
    let hedr = HedrFields {
        version_bits: 0x7FC0_1234,
        num_records: u32::MAX,
        next_form_id: 0x0012_3456,
    };
    let masters: [(&[u8], Option<u64>); 5] = [
        (b"Fallout4.esm\0", Some(0)),
        (b"Fallout4.esm\0", Some(0x1122_3344_5566_7788)),
        (b"NoNulMaster.esp", Some(42)),
        (b"Embed\0Nul\0\0.esl", None),
        (b"\xFF\xFE\x00", Some(9)),
    ];
    let extras: [([u8; 4], &[u8]); 3] = [
        (*b"CNAM", b"Author\0"),
        (*b"SNAM", b"Desc1\0"),
        (*b"SNAM", b"Desc2\0"),
    ];
    let mut bytes = make_tes4_with_extras(flags, hedr, &masters, &extras);
    bytes[16..24].copy_from_slice(&[0x12, 0x34, 0x56, 0x78, 0x83, 0x00, 0xAB, 0xCD]);

    let (reconstructed, report) =
        reconstruct_from_bytes(&bytes, Limits::default(), SubrecordPolicy::Strict).unwrap();
    assert_eq!(reconstructed, bytes);
    assert_eq!(report.summary.record_count, 1);
    assert_eq!(report.summary.group_count, 0);
    assert_eq!(report.summary.compressed_record_count, 0);
    assert_eq!(report.summary.tes4.hedr, hedr);
    assert!(report.summary.tes4.is_esm());
    assert!(report.summary.tes4.is_localized());
    assert!(report.summary.tes4.is_esl());
    assert_eq!(report.summary.tes4.unknown_flag_bits(), 0xA000_0040);
    assert_eq!(report.summary.tes4.header.timestamp, 0x3412);
    assert_eq!(report.summary.tes4.header.version_control_info, 0x7856);
    assert_eq!(report.summary.tes4.header.internal_version, 0x0083);
    assert_eq!(report.summary.tes4.header.unknown, 0xCDAB);
    assert_eq!(report.summary.tes4.masters.len(), 5);

    for (i, (expected_name, expected_data)) in masters.iter().enumerate() {
        let entry = &report.summary.tes4.masters[i];
        let raw = entry.data_span.slice(0, &bytes).unwrap();
        assert_eq!(raw, *expected_name);
        assert_eq!(entry.data.map(|d| d.value), *expected_data);
    }
}

#[test]
fn nested_and_empty_sibling_groups_exact_tree_order_and_labels() {
    let tes4 = make_minimal_tes4();
    let rec_a = make_record(
        RecordHeader {
            record_type: FourCc(*b"CELL"),
            data_size: 0,
            flags: 0x0000_0400,
            form_id: 0x0000_0D74,
            timestamp: 1,
            version_control_info: 2,
            internal_version: 131,
            unknown: 3,
        },
        &[],
    );
    let rec_b = make_record(
        RecordHeader {
            record_type: FourCc(*b"REFR"),
            data_size: 0,
            flags: 0,
            form_id: 0x0000_0D75,
            timestamp: 4,
            version_control_info: 5,
            internal_version: 131,
            unknown: 6,
        },
        &{
            let mut p = Vec::new();
            append_subrecord(&mut p, *b"EDID", b"Ref1\0");
            p
        },
    );

    let g_empty_1 = make_group(*b"KYWD", 0, [1, 2, 3, 4, 5, 6, 7, 8], &[]);
    let g_empty_2 = make_group(*b"ACTI", 0, [8, 7, 6, 5, 4, 3, 2, 1], &[]);

    let g_persistent = make_group(0x0000_0D74u32.to_le_bytes(), 8, [0; 8], &rec_b);
    let g_temp_empty = make_group(0x0000_0D74u32.to_le_bytes(), 9, [9; 8], &[]);
    let mut cell_children_body = Vec::new();
    cell_children_body.extend_from_slice(&g_persistent);
    cell_children_body.extend_from_slice(&g_temp_empty);
    let g_cell_children = make_group(0x0000_0D74u32.to_le_bytes(), 6, [0; 8], &cell_children_body);

    let mut ext_sub_body = Vec::new();
    ext_sub_body.extend_from_slice(&rec_a);
    ext_sub_body.extend_from_slice(&g_cell_children);
    let mut grid_label = [0u8; 4];
    grid_label[0..2].copy_from_slice(&(-5i16).to_le_bytes());
    grid_label[2..4].copy_from_slice(&(12i16).to_le_bytes());
    let g_ext_sub = make_group(grid_label, 5, [0; 8], &ext_sub_body);
    let g_ext_blk = make_group(grid_label, 4, [0; 8], &g_ext_sub);
    let g_world = make_group(0x0000_003Cu32.to_le_bytes(), 1, [0; 8], &g_ext_blk);

    let mut file = Vec::new();
    file.extend_from_slice(&tes4);
    file.extend_from_slice(&g_empty_1);
    file.extend_from_slice(&g_empty_2);
    file.extend_from_slice(&g_world);

    let mut trace = Vec::new();
    let summary = walk_plugin(&file, Limits::default(), SubrecordPolicy::Strict, |ev| {
        match ev {
            WalkEvent::BeginGroup(g) => trace.push(format!(
                "BG:{}:{:?}:d={}:off={}:len={}:{:?}",
                g.group_id,
                g.parent_group_id,
                g.depth,
                g.header_span.offset,
                g.total_span.len,
                g.header.typed_label()
            )),
            WalkEvent::EndGroup(g) => trace.push(format!(
                "EG:{}:{:?}:d={}:end={}",
                g.group_id,
                g.parent_group_id,
                g.depth,
                g.total_span.checked_end().unwrap()
            )),
            WalkEvent::Record(r) => trace.push(format!(
                "R:seq={}:tag={}:{:?}:d={}:off={}",
                r.seq, r.header.record_type, r.parent_group_id, r.depth, r.header_span.offset
            )),
        }
        Ok(())
    })
    .unwrap();

    assert_eq!(summary.record_count, 3);
    assert_eq!(summary.group_count, 8);
    assert_eq!(summary.max_group_depth_seen, 5);

    assert_eq!(
        trace,
        vec![
            "R:seq=0:tag=TES4:None:d=0:off=0",
            "BG:0:None:d=0:off=42:len=24:RecordType(FourCc(\"KYWD\" / 0x4457594B))",
            "EG:0:None:d=0:end=66",
            "BG:1:None:d=0:off=66:len=24:RecordType(FourCc(\"ACTI\" / 0x49544341))",
            "EG:1:None:d=0:end=90",
            "BG:2:None:d=0:off=90:len=203:ParentFormId(60)",
            "BG:3:Some(2):d=1:off=114:len=179:GridCoord { y: -5, x: 12 }",
            "BG:4:Some(3):d=2:off=138:len=155:GridCoord { y: -5, x: 12 }",
            "R:seq=1:tag=CELL:Some(4):d=3:off=162",
            "BG:5:Some(4):d=3:off=186:len=107:ParentFormId(3444)",
            "BG:6:Some(5):d=4:off=210:len=59:ParentFormId(3444)",
            "R:seq=2:tag=REFR:Some(6):d=5:off=234",
            "EG:6:Some(5):d=4:end=269",
            "BG:7:Some(5):d=4:off=269:len=24:ParentFormId(3444)",
            "EG:7:Some(5):d=4:end=293",
            "EG:5:Some(4):d=3:end=293",
            "EG:4:Some(3):d=2:end=293",
            "EG:3:Some(2):d=1:end=293",
            "EG:2:None:d=0:end=293",
        ]
    );

    let report = verify_roundtrip(&file, Limits::default(), SubrecordPolicy::Strict).unwrap();
    assert_eq!(report.group_headers_emitted, 8);
    assert_eq!(report.group_ends_checked, 8);
    assert_eq!(report.records_emitted, 3);
}

#[test]
fn unknown_types_flags_and_all_group_type_classifications() {
    let tes4 = make_minimal_tes4();
    let rec_unknown = make_record(
        RecordHeader {
            record_type: FourCc([0x80, 0x01, 0xFF, 0x00]),
            data_size: 0,
            flags: 0xDEAD_BEEF & !RECORD_FLAG_COMPRESSED,
            form_id: 0x1234_5678,
            timestamp: 0x1111,
            version_control_info: 0x2222,
            internal_version: 0x3333,
            unknown: 0x4444,
        },
        &{
            let mut p = Vec::new();
            append_subrecord(&mut p, [0x00, 0xFF, 0x7F, 0x80], &[1, 2, 3]);
            p
        },
    );

    let g_unknown_neg = make_group([0xAA, 0xBB, 0xCC, 0xDD], -7, [0x55; 8], &rec_unknown);
    let g_unknown_hi = make_group([0x01, 0x02, 0x03, 0x04], 99, [0x66; 8], &[]);
    let g_int_blk = make_group((-42i32).to_le_bytes(), 2, [0; 8], &[]);
    let g_int_sub = make_group(7i32.to_le_bytes(), 3, [0; 8], &[]);
    let g_topic = make_group(0x0000_1234u32.to_le_bytes(), 7, [0; 8], &[]);
    let g_vis_dist = make_group(0x0000_5678u32.to_le_bytes(), 10, [0; 8], &[]);

    let mut file = Vec::new();
    file.extend_from_slice(&tes4);
    file.extend_from_slice(&g_unknown_neg);
    file.extend_from_slice(&g_unknown_hi);
    file.extend_from_slice(&g_int_blk);
    file.extend_from_slice(&g_int_sub);
    file.extend_from_slice(&g_topic);
    file.extend_from_slice(&g_vis_dist);

    let mut group_checks = Vec::new();
    let mut rec_semantics = Vec::new();
    let summary = walk_plugin(&file, Limits::default(), SubrecordPolicy::Strict, |ev| {
        match ev {
            WalkEvent::BeginGroup(g) => {
                group_checks.push((
                    g.header.group_type(),
                    g.header.typed_label(),
                    g.header.is_unknown_semantics(),
                ));
            }
            WalkEvent::Record(r) => {
                rec_semantics.push((
                    r.header.record_type,
                    r.header.record_type.is_printable_ascii(),
                    r.semantics,
                ));
            }
            WalkEvent::EndGroup(_) => {}
        }
        Ok(())
    })
    .unwrap();

    assert_eq!(summary.unknown_group_type_count, 2);
    assert_eq!(
        group_checks,
        vec![
            (
                GroupType::Unknown(-7),
                GroupLabelKind::Opaque([0xAA, 0xBB, 0xCC, 0xDD]),
                true
            ),
            (
                GroupType::Unknown(99),
                GroupLabelKind::Opaque([0x01, 0x02, 0x03, 0x04]),
                true
            ),
            (
                GroupType::InteriorCellBlock,
                GroupLabelKind::BlockNumber(-42),
                false
            ),
            (
                GroupType::InteriorCellSubBlock,
                GroupLabelKind::SubBlockNumber(7),
                false
            ),
            (
                GroupType::TopicChildren,
                GroupLabelKind::ParentFormId(0x1234),
                false
            ),
            (
                GroupType::CellVisibleDistantChildren,
                GroupLabelKind::ParentFormId(0x5678),
                false
            ),
        ]
    );
    assert_eq!(
        rec_semantics,
        vec![
            (FOURCC_TES4, true, RecordSemantics::FileHeader),
            (
                FourCc([0x80, 0x01, 0xFF, 0x00]),
                false,
                RecordSemantics::UnknownSchema
            ),
        ]
    );
    verify_roundtrip(&file, Limits::default(), SubrecordPolicy::Strict).unwrap();
}

#[test]
fn subrecord_boundary_lengths_0_65535_65536_xxxx_and_repeated() {
    let mut payload = Vec::new();
    append_subrecord(&mut payload, *b"ZERO", &[]);
    let data_65535 = vec![0x5Au8; 65535];
    append_subrecord(&mut payload, *b"MAXS", &data_65535);
    let data_65536 = vec![0xA5u8; 65536];
    append_xxxx_subrecord(&mut payload, *b"BIG1", 0x0000, &data_65536);
    append_subrecord(&mut payload, *b"NEXT", b"after_xxxx");
    let data_ext_weird_short = vec![0x33u8; 70000];
    append_xxxx_subrecord(&mut payload, *b"BIG1", 0x1234, &data_ext_weird_short);
    append_subrecord(&mut payload, *b"NEXT", b"repeat_ok");

    let parsed = parse_subrecords(&payload, 1000).unwrap();
    assert_eq!(parsed.len(), 6);
    assert_eq!(parsed[0].data_span.len, 0);
    assert_eq!(parsed[0].size_kind, SubrecordSizeKind::Short(0));
    assert_eq!(parsed[1].data_span.len, 65535);
    assert_eq!(parsed[1].size_kind, SubrecordSizeKind::Short(65535));
    assert_eq!(parsed[2].raw_short_len, 0);
    assert_eq!(parsed[2].data_span.len, 65536);
    assert!(matches!(
        parsed[2].size_kind,
        SubrecordSizeKind::Extended {
            extended_len: 65536,
            ..
        }
    ));
    assert_eq!(parsed[3].size_kind, SubrecordSizeKind::Short(10));
    assert_eq!(parsed[4].raw_short_len, 0x1234);
    assert_eq!(parsed[4].data_span.len, 70000);
    assert!(matches!(
        parsed[4].size_kind,
        SubrecordSizeKind::Extended {
            extended_len: 70000,
            ..
        }
    ));
    assert_eq!(parsed[5].size_kind, SubrecordSizeKind::Short(9));

    let mut tes4_payload = Vec::new();
    let hedr = HedrFields {
        version_bits: 1.0f32.to_bits(),
        num_records: 1,
        next_form_id: 0x801,
    };
    let mut hedr_bytes = Vec::new();
    hedr.write_to(&mut hedr_bytes);
    append_subrecord(&mut tes4_payload, *b"HEDR", &hedr_bytes);
    let large_onam = vec![0x77u8; 65540];
    append_xxxx_subrecord(&mut tes4_payload, *b"ONAM", 0, &large_onam);
    let tes4 = make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: FILE_FLAG_ESM,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &tes4_payload,
    );

    let big_rec = make_record(
        RecordHeader {
            record_type: FourCc(*b"LAND"),
            data_size: 0,
            flags: 0,
            form_id: 0x800,
            timestamp: 10,
            version_control_info: 20,
            internal_version: 131,
            unknown: 30,
        },
        &payload,
    );

    let mut file = Vec::new();
    file.extend_from_slice(&tes4);
    file.extend_from_slice(&make_group(*b"LAND", 0, [0; 8], &big_rec));

    let report = verify_roundtrip(&file, Limits::default(), SubrecordPolicy::Strict).unwrap();
    assert_eq!(report.xxxx_markers_emitted, 3);
    assert_eq!(report.subrecords_emitted, 8);
}

#[test]
fn compressed_envelope_and_opaque_payload_policies() {
    let tes4 = make_minimal_tes4();
    let fake_zlib_bytes = [0x78u8, 0x9C, 0x01, 0x02, 0x03, 0xDE, 0xAD, 0xBE, 0xEF];
    let comp_rec = make_compressed_record(
        RecordHeader {
            record_type: FourCc(*b"NAVM"),
            data_size: 0,
            flags: 0x0000_0002,
            form_id: 0x0000_0801,
            timestamp: 7,
            version_control_info: 8,
            internal_version: 131,
            unknown: 9,
        },
        4096,
        &fake_zlib_bytes,
    );

    let mut opaque_payload = Vec::new();
    append_subrecord(&mut opaque_payload, *b"EDID", b"LabSynthetic1234");
    opaque_payload.extend_from_slice(&[0xFF, 0x01, 0x02, 0x03, 0x04]);
    let opaque_rec = make_record(
        RecordHeader {
            record_type: FourCc(*b"NPC_"),
            data_size: 0,
            flags: 0,
            form_id: 0x0000_0802,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &opaque_payload,
    );

    let mut grp_body = Vec::new();
    grp_body.extend_from_slice(&comp_rec);
    grp_body.extend_from_slice(&opaque_rec);
    let mut file = Vec::new();
    file.extend_from_slice(&tes4);
    file.extend_from_slice(&make_group(*b"NAVM", 0, [0; 8], &grp_body));

    assert!(verify_roundtrip(&file, Limits::default(), SubrecordPolicy::Strict).is_err());

    let report = verify_roundtrip(&file, Limits::default(), SubrecordPolicy::AllowOpaque).unwrap();
    assert_eq!(report.summary.record_count, 3);
    assert_eq!(report.summary.compressed_record_count, 1);
    assert_eq!(
        report.summary.total_compressed_stream_bytes,
        fake_zlib_bytes.len() as u64
    );
    assert_eq!(report.summary.opaque_record_count, 1);
    assert_eq!(report.compressed_envelopes_emitted, 1);
    assert_eq!(report.opaque_payloads_emitted, 1);

    let mut saw_comp = false;
    let mut saw_opaque = false;
    walk_plugin(
        &file,
        Limits::default(),
        SubrecordPolicy::AllowOpaque,
        |ev| {
            if let WalkEvent::Record(r) = ev {
                match r.payload {
                    RecordPayload::Compressed(env) => {
                        saw_comp = true;
                        assert_eq!(env.declared_uncompressed_size, 4096);
                        assert_eq!(env.stream_span.slice(0, &file).unwrap(), &fake_zlib_bytes);
                    }
                    RecordPayload::Uncompressed {
                        layout: UncompressedLayout::Opaque,
                    } => {
                        saw_opaque = true;
                        assert_eq!(r.payload_span.slice(0, &file).unwrap(), &opaque_payload);
                    }
                    _ => {}
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(saw_comp && saw_opaque);

    let def_report = verify_roundtrip(&file, Limits::default(), SubrecordPolicy::Deferred).unwrap();
    assert_eq!(def_report.summary.record_count, 3);
}

#[test]
fn label_and_vc_mutations_detected_despite_identical_load_lab_digest() {
    let tes4 = make_minimal_tes4();
    let mut rec_payload = Vec::new();
    append_subrecord(&mut rec_payload, *b"EDID", b"Weapon01\0");
    let rec = make_record(
        RecordHeader {
            record_type: FourCc(*b"WEAP"),
            data_size: 0,
            flags: 0,
            form_id: 0x0000_0810,
            timestamp: 0x1020,
            version_control_info: 0x3040,
            internal_version: 131,
            unknown: 0x5060,
        },
        &rec_payload,
    );
    let grp = make_group(*b"WEAP", 0, [1, 2, 3, 4, 5, 6, 7, 8], &rec);
    let mut base = Vec::new();
    base.extend_from_slice(&tes4);
    base.extend_from_slice(&grp);

    let collect_lab_digest = |buf: &[u8]| -> u64 {
        let mut items = Vec::new();
        walk_plugin(buf, Limits::default(), SubrecordPolicy::Strict, |ev| {
            if let WalkEvent::Record(r) = ev {
                let p = r.payload_span.slice(0, buf).unwrap();
                items.push((
                    r.seq,
                    r.header.record_type.0,
                    r.header.form_id,
                    r.header.flags,
                    p,
                ));
            }
            Ok(())
        })
        .unwrap();
        load_lab_meta_fnv64(&items)
    };

    let (base_recon, _) =
        reconstruct_from_bytes(&base, Limits::default(), SubrecordPolicy::Strict).unwrap();
    assert_eq!(base_recon, base);
    let base_digest = collect_lab_digest(&base);

    let mutation_offsets = [
        42 + 8,
        42 + 16,
        42 + 24 + 16,
        42 + 24 + 18,
        42 + 24 + 20,
        42 + 24 + 22,
    ];

    for off in mutation_offsets {
        let mut mutated = base.clone();
        mutated[off] ^= 0x01;
        assert_eq!(collect_lab_digest(&mutated), base_digest);
        let (mut_recon, _) =
            reconstruct_from_bytes(&mutated, Limits::default(), SubrecordPolicy::Strict).unwrap();
        assert_eq!(mut_recon, mutated);
        assert_ne!(mut_recon, base_recon);
    }
}

#[test]
fn streaming_window_sizes_match_full_slice_walk() {
    let tes4 = make_minimal_tes4();
    let mut p1 = Vec::new();
    append_subrecord(&mut p1, *b"EDID", b"StreamTest\0");
    let r1 = make_record(
        RecordHeader {
            record_type: FourCc(*b"KYWD"),
            data_size: 0,
            flags: 0,
            form_id: 0x800,
            timestamp: 1,
            version_control_info: 2,
            internal_version: 131,
            unknown: 3,
        },
        &p1,
    );
    let r2 = make_compressed_record(
        RecordHeader {
            record_type: FourCc(*b"CELL"),
            data_size: 0,
            flags: 0,
            form_id: 0x801,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        2048,
        &[0x78, 0x9C, 0xAA, 0xBB, 0xCC],
    );
    let mut body = Vec::new();
    body.extend_from_slice(&r1);
    body.extend_from_slice(&r2);
    let mut file = Vec::new();
    file.extend_from_slice(&tes4);
    file.extend_from_slice(&make_group(*b"KYWD", 0, [0; 8], &body));

    let mut expected_events = Vec::new();
    walk_plugin(&file, Limits::default(), SubrecordPolicy::Strict, |ev| {
        expected_events.push(ev.clone());
        Ok(())
    })
    .unwrap();

    for &init_win in &[1usize, 2, 23, 24, 25, 48] {
        let mut parser = PluginParser::new(
            file.len() as u64,
            Limits::default(),
            SubrecordPolicy::Strict,
        );
        let mut got_events = Vec::new();
        let mut win_start: usize = 0;
        let mut win_end: usize = init_win.min(file.len());
        let mut max_requested_offset: u64 = 0;
        let mut steps = 0usize;
        let max_steps = expected_events.len() * 6 + 32;

        loop {
            steps += 1;
            assert!(steps <= max_steps);
            match parser
                .next_step(win_start as u64, &file[win_start..win_end])
                .unwrap()
            {
                StepOutcome::Event(ev) => got_events.push(ev),
                StepOutcome::NeedMoreBytes(need) => {
                    assert!(need.min_bytes > 0);
                    assert!(need.missing() > 0);
                    assert!(need.offset >= max_requested_offset);
                    max_requested_offset = need.offset;
                    win_start = need.offset as usize;
                    let req = need.min_bytes as usize;
                    win_end = (win_start + req.max(init_win)).min(file.len());
                }
                StepOutcome::Finished => break,
            }
        }
        assert_eq!(got_events, expected_events);
    }

    let raw_hdr = parse_raw_header(&file[0..24], 0).unwrap();
    assert_eq!(raw_hdr.tag, FOURCC_TES4);
    assert_eq!(raw_hdr.flags_le(), 0);
    assert_eq!(ByteSpan::new(0, 24).slice(0, &file).unwrap(), &file[0..24]);
}

#[test]
fn disjoint_header_then_payload_windows_make_strict_monotonic_progress() {
    let tes4 = make_minimal_tes4();
    let mut p1 = Vec::new();
    append_subrecord(&mut p1, *b"EDID", b"MonotonicProgress\0");
    let rec_uncomp = make_record(
        RecordHeader {
            record_type: FourCc(*b"WEAP"),
            data_size: 0,
            flags: 0,
            form_id: 0x0000_0811,
            timestamp: 1,
            version_control_info: 2,
            internal_version: 131,
            unknown: 3,
        },
        &p1,
    );
    let rec_comp = make_compressed_record(
        RecordHeader {
            record_type: FourCc(*b"LAND"),
            data_size: 0,
            flags: 0,
            form_id: 0x0000_0812,
            timestamp: 4,
            version_control_info: 5,
            internal_version: 131,
            unknown: 6,
        },
        512,
        &[0x78, 0x9C, 0x11, 0x22, 0x33, 0x44],
    );
    let mut body = Vec::new();
    body.extend_from_slice(&rec_uncomp);
    body.extend_from_slice(&rec_comp);
    let mut file = Vec::new();
    file.extend_from_slice(&tes4);
    file.extend_from_slice(&make_group(*b"WEAP", 0, [0; 8], &body));

    let mut expected = Vec::new();
    walk_plugin(&file, Limits::default(), SubrecordPolicy::Strict, |ev| {
        expected.push(ev.clone());
        Ok(())
    })
    .unwrap();

    let mut parser = PluginParser::new(
        file.len() as u64,
        Limits::default(),
        SubrecordPolicy::Strict,
    );
    let mut got = Vec::new();
    let mut ws = 0usize;
    let mut we = 0usize;
    let mut prev_need_off: Option<u64> = None;
    let mut need_count = 0usize;

    for _ in 0..128 {
        match parser.next_step(ws as u64, &file[ws..we]).unwrap() {
            StepOutcome::Event(ev) => got.push(ev),
            StepOutcome::NeedMoreBytes(need) => {
                need_count += 1;
                if let Some(prev) = prev_need_off {
                    assert!(need.offset > prev);
                }
                prev_need_off = Some(need.offset);
                ws = need.offset as usize;
                we = ws + need.min_bytes as usize;
                assert!(we <= file.len());
            }
            StepOutcome::Finished => break,
        }
    }

    assert_eq!(got, expected);
    assert!(need_count >= 5);
}

#[test]
fn tes4_zero_length_subrecords_counted_exactly_without_duplicate_bytes() {
    let mut tes4_payload = Vec::new();
    let mut hedr_bytes = Vec::new();
    HedrFields {
        version_bits: 1.0f32.to_bits(),
        num_records: 1,
        next_form_id: 0x801,
    }
    .write_to(&mut hedr_bytes);
    append_subrecord(&mut tes4_payload, *b"HEDR", &hedr_bytes);
    append_subrecord(&mut tes4_payload, *b"CNAM", &[]);
    append_subrecord(&mut tes4_payload, *b"MAST", &[]);
    append_subrecord(
        &mut tes4_payload,
        *b"DATA",
        &0x1122_3344_5566_7788u64.to_le_bytes(),
    );
    append_subrecord(&mut tes4_payload, *b"MAST", b"Fallout4.esm\0");
    append_subrecord(&mut tes4_payload, *b"SNAM", &[]);
    append_subrecord(&mut tes4_payload, *b"MAST", b"XDI.esm\0");
    append_subrecord(&mut tes4_payload, *b"DATA", &0u64.to_le_bytes());
    append_subrecord(&mut tes4_payload, *b"TNAM", &[]);

    let tes4 = make_record(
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
        &tes4_payload,
    );

    let (recon_only, report_only) =
        reconstruct_from_bytes(&tes4, Limits::default(), SubrecordPolicy::Strict).unwrap();
    assert_eq!(recon_only, tes4);
    assert_eq!(report_only.summary.tes4.subrecord_count, 9);
    assert_eq!(report_only.subrecords_emitted, 9);
    assert_eq!(report_only.summary.tes4.masters.len(), 3);
    assert_eq!(
        report_only.summary.tes4.masters[0].data.map(|d| d.value),
        Some(0x1122_3344_5566_7788)
    );
    assert_eq!(report_only.summary.tes4.masters[1].data, None);
    assert_eq!(
        report_only.summary.tes4.masters[2].data.map(|d| d.value),
        Some(0)
    );

    let mut rec_payload = Vec::new();
    append_subrecord(&mut rec_payload, *b"EDID", &[]);
    let extra_rec = make_record(
        RecordHeader {
            record_type: FourCc(*b"KYWD"),
            data_size: 0,
            flags: 0,
            form_id: 0x800,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &rec_payload,
    );
    let mut file = tes4;
    file.extend_from_slice(&extra_rec);

    let (recon_full, report_full) =
        reconstruct_from_bytes(&file, Limits::default(), SubrecordPolicy::Strict).unwrap();
    assert_eq!(recon_full, file);
    assert_eq!(report_full.records_emitted, 2);
    assert_eq!(report_full.subrecords_emitted, 10);
}
