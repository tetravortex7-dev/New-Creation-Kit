use super::*;
use ck_format::RECORD_HEADER_SIZE;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const PLUGINS: [&str; 8] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
    "SimSettlements.esm",
];
const EXPECTED_V131: [usize; 8] = [18260, 364, 105, 1367, 280, 480, 1615, 14316];
const EXPECTED_LEGACY_DNAM8: [(u16, usize); 18] = [
    (25, 5),
    (34, 2),
    (35, 4),
    (41, 1),
    (57, 6),
    (59, 6),
    (60, 4),
    (63, 2),
    (71, 1),
    (76, 2),
    (84, 30),
    (87, 12),
    (90, 2),
    (98, 1),
    (99, 334),
    (100, 1),
    (105, 1),
    (106, 1),
];
const EXPECTED_LEGACY_DNAM16: [(u16, usize); 14] = [
    (108, 8),
    (109, 13),
    (111, 3),
    (118, 3),
    (119, 3),
    (120, 9),
    (122, 114),
    (124, 22),
    (125, 2),
    (126, 358),
    (127, 12),
    (128, 42),
    (129, 11),
    (130, 93),
];
const DNAM8_HEX: &str = "0000b44200000000";
const DNAM16_HEX: &str = "0000b442000000000000803f0000803f";
const ZEROS12_HEX: &str = "000000000000000000000000";

#[derive(Default)]
struct Scan {
    offsets: [HashSet<u64>; 8],
    v131_counts: [usize; 8],
    legacy_versions: BTreeMap<u16, usize>,
    legacy_dnam8: usize,
    legacy_dnam16: usize,
    legacy_modl_present: usize,
    legacy_modl_absent: usize,
    v131_shapes: [usize; 4],
    v131_oracles: HashSet<(usize, u32)>,
    legacy_oracles: HashSet<u32>,
    oracle_20_edid: Option<Vec<u8>>,
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn rel_pos(p: &TypedVersionProvenance, frame: TypedFieldFraming) -> (u64, u64) {
    let start = p.header_offset + RECORD_HEADER_SIZE;
    let TypedFieldOffset::SourceFile(off) = frame.offset else {
        panic!("{p:?}")
    };
    (off - start, frame.data_len)
}

fn check_v131_oracle(slot: usize, p: &TypedVersionProvenance, f: &StatV131Fields, scan: &mut Scan) {
    let key = (slot, p.raw_form_id);
    let (body, edid, obnd_off, obnd, modl, dnam_off, dnam) = match key {
        (0, 0x0024A419) => (
            152,
            Some(21),
            33,
            "1cfd25fda0fee600c7026601",
            Some((51, 43)),
            136,
            Some(DNAM16_HEX),
        ),
        (0, 0x0018B996) => (
            6837,
            Some(33),
            45,
            "71fe45feefff8f01bb01ff01",
            Some((73, 56)),
            545,
            Some(DNAM16_HEX),
        ),
        (1, 0x01009273) => (
            131,
            None,
            6,
            "8bffe4ff8bff75001c007500",
            Some((24, 59)),
            115,
            None,
        ),
        (3, 0x0100DAB2) => (40, None, 6, ZEROS12_HEX, None, 24, Some(DNAM16_HEX)),
        (7, 0x01000809) => (
            244,
            Some(37),
            49,
            "c0ff0000c0ff400000004000",
            Some((67, 69)),
            228,
            Some(DNAM16_HEX),
        ),
        (7, 0x01009C33) => (
            148,
            Some(59),
            71,
            "edfff5fff5ff0a000b000b00",
            None,
            132,
            Some("00000000000000000000000000000000"),
        ),
        _ => return,
    };
    assert!(scan.v131_oracles.insert(key));
    assert_eq!(p.payload_len, body);
    assert_eq!(
        f.edid().map(|e| rel_pos(p, e.framing)),
        edid.map(|len| (6, len))
    );
    assert_eq!(rel_pos(p, f.obnd().framing), (obnd_off, 12));
    assert_eq!(hex_lower(f.obnd().raw_bytes()), obnd);
    assert_eq!(f.modl().map(|m| rel_pos(p, m.framing)), modl);
    assert_eq!(rel_pos(p, f.dnam().framing), (dnam_off, 16));
    if let Some(dnam) = dnam {
        assert_eq!(hex_lower(f.dnam().raw_bytes()), dnam);
    }
}

fn check_legacy_oracle(p: &TypedVersionProvenance, f: &StatLegacyFields, scan: &mut Scan) {
    let (ver, body, edid_len, obnd_off, obnd, modl, dnam_off, dnam_len, dnam) = match p.raw_form_id
    {
        0x00000020 => (25, 51, 13, 25, ZEROS12_HEX, None, 43, 8, DNAM8_HEX),
        0x000E3542 => (
            99,
            180,
            18,
            30,
            "f2fffcff00000e000c001300",
            Some((48, 48)),
            172,
            8,
            DNAM8_HEX,
        ),
        0x00129DB6 => (
            106,
            110,
            16,
            28,
            "f7fef5ff06005d000b006201",
            Some((46, 28)),
            102,
            8,
            DNAM8_HEX,
        ),
        0x000DFFD1 => (
            108,
            200,
            13,
            25,
            "eaffeaff0000160016008f00",
            Some((43, 41)),
            184,
            16,
            DNAM16_HEX,
        ),
        0x00000023 => (109, 60, 14, 26, ZEROS12_HEX, None, 44, 16, DNAM16_HEX),
        0x00231F9A => (
            130,
            228,
            20,
            32,
            "00002bff55ff560181004c00",
            Some((50, 58)),
            212,
            16,
            DNAM16_HEX,
        ),
        _ => return,
    };
    assert!(scan.legacy_oracles.insert(p.raw_form_id));
    assert_eq!((p.internal_version, p.payload_len), (ver, body));
    assert_eq!(rel_pos(p, f.edid().framing), (6, edid_len));
    assert_eq!(rel_pos(p, f.obnd().framing), (obnd_off, 12));
    assert_eq!(hex_lower(f.obnd().raw_bytes()), obnd);
    assert_eq!(f.modl().map(|m| rel_pos(p, m.framing)), modl);
    assert_eq!(rel_pos(p, f.dnam().framing()), (dnam_off, dnam_len));
    assert_eq!(hex_lower(f.dnam().raw_bytes()), dnam);
    if p.raw_form_id == 0x00000020 {
        scan.oracle_20_edid = Some(f.edid().raw_bytes().to_vec());
    }
}

fn check_frame_order(
    p: &TypedVersionProvenance,
    frames: impl IntoIterator<Item = TypedFieldFraming>,
) {
    let mut previous = None;
    let start = p.header_offset + RECORD_HEADER_SIZE;
    for frame in frames {
        assert!(!frame.extended_size);
        assert!(previous.is_none_or(|i| i < frame.subrecord_index));
        previous = Some(frame.subrecord_index);
        let TypedFieldOffset::SourceFile(off) = frame.offset else {
            panic!("{p:?}")
        };
        assert!(off >= start + 6 && off + frame.data_len <= start + p.payload_len);
    }
}

fn check_v131_fields(f: &StatV131Fields, p: &TypedVersionProvenance, scan: &mut Scan) {
    check_frame_order(
        p,
        [
            f.edid().map(|e| e.framing),
            Some(f.obnd().framing),
            f.modl().map(|m| m.framing),
            Some(f.dnam().framing),
        ]
        .into_iter()
        .flatten(),
    );
    assert_eq!(f.obnd().framing.data_len, 12);
    assert_eq!(f.dnam().framing.data_len, 16);
    if let Some(e) = f.edid() {
        assert_eq!(e.framing.subrecord_index, 0);
        assert!((6..=72).contains(&e.raw_bytes().len()));
        assert!(e.nul_terminated() && !e.has_interior_nul());
    }
    if let Some(m) = f.modl() {
        assert!((12..=108).contains(&m.raw_bytes().len()));
        assert!(matches!(m.raw_bytes().split_last(), Some((&0, b)) if !b.contains(&0)));
    }
    let mask = usize::from(f.edid().is_none()) * 2 + usize::from(f.modl().is_none());
    scan.v131_shapes[mask] += 1;
}

fn check_legacy_fields(f: &StatLegacyFields, p: &TypedVersionProvenance, scan: &mut Scan) {
    check_frame_order(
        p,
        [
            Some(f.edid().framing),
            Some(f.obnd().framing),
            f.modl().map(|m| m.framing),
            Some(f.dnam().framing()),
        ]
        .into_iter()
        .flatten(),
    );
    assert_eq!(f.edid().framing.subrecord_index, 0);
    assert!(f.edid().nul_terminated() && !f.edid().has_interior_nul());
    assert_eq!(f.obnd().framing.data_len, 12);
    if let Some(m) = f.modl() {
        assert!(matches!(m.raw_bytes().split_last(), Some((&0, b)) if !b.contains(&0)));
        scan.legacy_modl_present += 1;
    } else {
        scan.legacy_modl_absent += 1;
    }
    let expected_width = stat_dnam_width(p.internal_version).unwrap();
    assert_eq!(f.dnam().len(), expected_width);
    assert_eq!(f.dnam().framing().data_len, expected_width as u64);
    match f.dnam() {
        StatLegacyDnam::Bytes8(_) => {
            assert_eq!(expected_width, 8);
            scan.legacy_dnam8 += 1;
        }
        StatLegacyDnam::Bytes16(_) => {
            assert_eq!(expected_width, 16);
            scan.legacy_dnam16 += 1;
        }
    }
}

fn session(root: &Path, slots: &[usize], scan: &mut Scan) {
    let inputs = slots
        .iter()
        .map(|&i| PluginInput::from_file(root.join(PLUGINS[i]), false).unwrap())
        .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let query = CatalogQuery {
        record_type: Some(FourCc(*b"STAT")),
        ..Default::default()
    };
    let mut cursor = None;
    let mut base_offsets = HashSet::new();
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            for index in 0..row.version_count {
                let side = doc
                    .inspect_typed_version(&rev, &sel, VersionSelector::Index(index))
                    .unwrap()
                    .version;
                let p = &side.provenance;
                let slot = PLUGINS
                    .iter()
                    .position(|name| name.eq_ignore_ascii_case(p.plugin_name.as_str()))
                    .unwrap();
                assert!(slots.contains(&slot));
                assert_eq!(p.record_type.0, *b"STAT");
                assert_eq!(row.local_id, p.raw_form_id & 0x00ff_ffff);
                if slot == 0 && slots.len() > 1 {
                    assert!(base_offsets.insert(p.header_offset));
                    continue;
                }
                assert!(
                    scan.offsets[slot].insert(p.header_offset),
                    "duplicate {p:?}"
                );
                assert!(!p.is_compressed);
                if p.internal_version != 131 {
                    assert_eq!(slot, 0);
                    let TypedVersionPayload::StatLegacy {
                        decoded_body_bytes,
                        total_subrecords,
                        fields,
                        opaque_fields,
                        total_opaque_fields,
                        opaque_fields_truncated,
                    } = side.payload
                    else {
                        panic!("{p:?}")
                    };
                    assert_eq!(decoded_body_bytes, p.payload_len);
                    assert!(!opaque_fields_truncated);
                    assert_eq!(opaque_fields.len(), total_opaque_fields);
                    assert_eq!(
                        total_subrecords,
                        total_opaque_fields + 3 + usize::from(fields.modl().is_some())
                    );
                    check_legacy_fields(&fields, p, scan);
                    check_legacy_oracle(p, &fields, scan);
                    *scan.legacy_versions.entry(p.internal_version).or_default() += 1;
                    if p.is_winner {
                        let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
                        assert!(
                            winner.read_only && winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES
                        );
                        assert_eq!(winner.winner_header_offset, Some(p.header_offset));
                        let TypedInspectionPayload::StatLegacy { fields: w, .. } = winner.payload
                        else {
                            panic!("{p:?}")
                        };
                        assert_eq!(w, fields);
                    }
                    if matches!(p.raw_form_id, 0x00000020 | 0x00231F9A) {
                        let cmp = doc
                            .compare_typed_versions(
                                &rev,
                                &sel,
                                [VersionSelector::Index(index), VersionSelector::Index(index)],
                            )
                            .unwrap();
                        assert!(
                            !cmp.full_record_equality_claimed
                                && cmp.metadata_differences.same_version_handle
                                && !cmp.metadata_differences.internal_version
                        );
                        assert!(matches!(
                            cmp.outcome,
                            TypedVersionCompareOutcome::StatLegacy {
                                any_known_field_different: false,
                                opaque_fields_compared: false,
                                ..
                            }
                        ));
                    }
                    continue;
                }
                let TypedVersionPayload::StatV131 {
                    decoded_body_bytes,
                    total_subrecords,
                    fields,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated,
                } = side.payload
                else {
                    panic!("{p:?}")
                };
                assert_eq!(decoded_body_bytes, p.payload_len);
                assert!((40..=6837).contains(&decoded_body_bytes));
                assert!((2..=10).contains(&total_subrecords));
                assert!(!opaque_fields_truncated);
                assert_eq!(opaque_fields.len(), total_opaque_fields);
                assert_eq!(
                    total_subrecords,
                    total_opaque_fields
                        + 2
                        + usize::from(fields.edid().is_some())
                        + usize::from(fields.modl().is_some())
                );
                check_v131_fields(&fields, p, scan);
                check_v131_oracle(slot, p, &fields, scan);
                scan.v131_counts[slot] += 1;
                if p.is_winner {
                    let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(winner.read_only && winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(winner.winner_header_offset, Some(p.header_offset));
                    let TypedInspectionPayload::StatV131 { fields: w, .. } = winner.payload else {
                        panic!("{p:?}")
                    };
                    assert_eq!(w, fields);
                }
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    if slots.len() > 1 {
        assert_eq!(base_offsets, scan.offsets[0]);
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

fn check_synthetic_override_and_gap(root: &Path, oracle_20_edid: &[u8]) {
    let dnam16 = [
        0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x80,
        0x3f,
    ];
    let override_body = [
        sub(b"EDID", oracle_20_edid),
        sub(b"OBND", &[0; 12]),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let gap_body = [sub(b"OBND", &[0; 12]), sub(b"DNAM", &dnam16)].concat();
    let patch_bytes = [
        tes4(0, 3, &[b"Fallout4.esm\0"]),
        group(
            b"STAT",
            &[
                record_ver(b"STAT", 0x00000020, 0, 131, &override_body),
                record_ver(b"STAT", 0x01000801, 0, 107, &gap_body),
                record_ver(b"STAT", 0x01000802, 0, 132, &gap_body),
            ],
        ),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_file(root.join(PLUGINS[0]), false).unwrap(),
            PluginInput::from_memory("StatSynth.esp", patch_bytes, false),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let rev = doc.revision();
    let sel_20 = doc
        .resolve_selection_by_key(&rev, "Fallout4.esm", 0x20)
        .unwrap();
    let cmp = doc
        .compare_typed_versions(
            &rev,
            &sel_20,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(
        !cmp.full_record_equality_claimed
            && cmp.metadata_differences.internal_version
            && !cmp.metadata_differences.same_version_handle
    );
    assert_eq!(
        (
            cmp.sides[0].provenance.internal_version,
            cmp.sides[1].provenance.internal_version
        ),
        (25, 131)
    );
    use TypedFieldDifference::*;
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::StatLegacy {
            fields: StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: BothAbsent,
                dnam: DifferentValue,
            },
            any_known_field_different: true,
            opaque_fields_compared: false,
            ..
        }
    ));
    for (local, ver) in [(0x801, 107u16), (0x802, 132)] {
        assert!(matches!(
            doc.inspect_typed_by_key(&rev, "StatSynth.esp", local)
                .unwrap()
                .payload,
            TypedInspectionPayload::Unavailable(
                TypedInspectionUnavailable::UnsupportedInternalVersion {
                    internal_version,
                    supported_versions,
                    reason: "stat_internal_version_not_observed",
                    ..
                }
            ) if internal_version == ver && supported_versions == STAT_SUPPORTED_INTERNAL_VERSIONS
        ));
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight single-link ESM copies"]
fn installed_stat_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }
    assert_eq!(scan.v131_counts, EXPECTED_V131);
    assert_eq!(scan.v131_counts.iter().sum::<usize>(), 36787);
    let expected_legacy: BTreeMap<u16, usize> = EXPECTED_LEGACY_DNAM8
        .into_iter()
        .chain(EXPECTED_LEGACY_DNAM16)
        .collect();
    assert_eq!(scan.legacy_versions, expected_legacy);
    assert_eq!(scan.legacy_dnam8, 415);
    assert_eq!(scan.legacy_dnam16, 693);
    assert_eq!(scan.legacy_dnam8 + scan.legacy_dnam16, 1108);
    assert_eq!(scan.legacy_modl_present, 1098);
    assert_eq!(scan.legacy_modl_absent, 10);
    assert_eq!(scan.v131_shapes, [36780, 5, 1, 1]);
    assert_eq!(scan.v131_shapes[2] + scan.v131_shapes[3], 2);
    assert_eq!(scan.v131_shapes[1] + scan.v131_shapes[3], 6);
    assert_eq!(scan.v131_oracles.len(), 6);
    assert_eq!(scan.legacy_oracles.len(), 6);
    assert_eq!(scan.offsets.iter().map(HashSet::len).sum::<usize>(), 37895);
    check_synthetic_override_and_gap(&root, scan.oracle_20_edid.as_deref().unwrap());
}
