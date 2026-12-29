use super::*;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const ESM: [&str; 8] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
    "SimSettlements.esm",
];
#[derive(Default)]
struct Scan {
    physical: [HashSet<(u64, u64)>; 8],
    supported: [usize; 8],
    legacy: [usize; 8],
    shapes: [usize; 16],
    legacy_shapes: [usize; 16],
    legacy_versions: BTreeMap<u16, usize>,
    legacy_oracles: HashSet<u32>,
    seen_oracles: HashSet<(usize, u32)>,
}
fn rel(p: &TypedVersionProvenance, frame: TypedFieldFraming) -> (u64, u64) {
    let TypedFieldOffset::SourceFile(off) = frame.offset else {
        panic!()
    };
    (off - p.header_offset - 24, frame.data_len)
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn oracle(slot: usize, p: &TypedVersionProvenance, f: &ActiV131Fields, scan: &mut Scan) {
    let key = (slot, p.raw_form_id);
    let (body, edid, obnd_off, obnd, modl, pnam, snam, vnam, fnam) = match key {
        (0, 0x0024A316) => (
            388,
            Some(32),
            236,
            "cefff2ff000007000e00c600",
            Some((274, 40)),
            366,
            None,
            None,
            386,
        ),
        (0, 0x00092015) => (
            270,
            Some(34),
            46,
            "58005d01feff89008d010b00",
            Some((74, 94)),
            248,
            Some((258, "7c070500")),
            None,
            268,
        ),
        (0, 0x001C5E6F) => (
            411,
            Some(10),
            207,
            "cbffd3ff000035002c009100",
            Some((235, 34)),
            389,
            None,
            Some((399, "44cc0900")),
            409,
        ),
        (0, 0x00249E2A) => (
            175,
            Some(36),
            145,
            "80ff80ff70ff800080009000",
            None,
            163,
            None,
            None,
            173,
        ),
        (7, 0x01002F04) => (
            237,
            Some(23),
            35,
            "f6ffc4ff00000a003c003f00",
            Some((84, 49)),
            225,
            None,
            None,
            235,
        ),
        (7, 0x0100342D) => (
            9249,
            Some(54),
            8654,
            "00ffa7fe1cff1801ff001e02",
            Some((8732, 58)),
            8976,
            None,
            None,
            9007,
        ),
        (6, 0x0103B9E7) => (
            36,
            None,
            6,
            "000000000000000000000000",
            None,
            24,
            None,
            None,
            34,
        ),
        _ => return,
    };
    assert!(scan.seen_oracles.insert(key));
    assert_eq!(p.payload_len, body);
    assert_eq!(f.edid().map(|v| rel(p, v.framing)), edid.map(|n| (6, n)));
    assert_eq!(rel(p, f.obnd().framing), (obnd_off, 12));
    assert_eq!(hex(f.obnd().raw_bytes()), obnd);
    assert_eq!(f.modl().map(|v| rel(p, v.framing)), modl);
    assert_eq!(rel(p, f.pnam().framing), (pnam, 4));
    assert_eq!(hex(f.pnam().raw_bytes()), "cc4c3300");
    for (x, want) in [(f.snam(), snam), (f.vnam(), vnam)] {
        assert_eq!(x.map(|v| rel(p, v.framing)), want.map(|(o, _)| (o, 4)));
        if let Some((v, (_, want))) = x.zip(want) {
            assert_eq!(hex(v.raw_bytes()), want);
        }
    }
    assert_eq!(rel(p, f.fnam().framing), (fnam, 2));
    assert_eq!(f.fnam().raw_bytes(), &[0, 0]);
}
fn legacy_oracle(p: &TypedVersionProvenance, f: &ActiFields, n: usize, scan: &mut Scan) {
    let zero = "000000000000000000000000";
    let common = "cc4c3300";
    let (ver, body, count, edid, obnd, ob, model, pnam, pn, sn, vn, fnam) = match p.raw_form_id {
        0x0002E505 => (
            54, 135, 5, 16, 105, zero, None, 123, common, None, None, 133,
        ),
        0x0022E062 => (
            130, 139, 5, 22, 109, zero, None, 127, common, None, None, 137,
        ),
        0x00110025 => (
            128,
            2560,
            7,
            19,
            2472,
            zero,
            Some((2490, 26)),
            2548,
            common,
            None,
            None,
            2558,
        ),
        0x0002D19D => (
            126, 53, 4, 11, 23, zero, None, 41, "ff000000", None, None, 51,
        ),
        0x00054BD1 => (
            126,
            167,
            8,
            12,
            57,
            zero,
            Some((75, 30)),
            145,
            common,
            Some((155, "70320100")),
            None,
            165,
        ),
        0x000F7C5D => (
            122,
            236,
            8,
            20,
            68,
            "f3ff0000fdff0d0000000d00",
            Some((86, 64)),
            214,
            common,
            None,
            Some((224, "6bfe0900")),
            234,
        ),
        0x001ED354 => (
            126,
            120,
            7,
            16,
            28,
            "00fe00fe0000000200020000",
            Some((46, 20)),
            98,
            common,
            None,
            None,
            118,
        ),
        _ => return,
    };
    assert!(scan.legacy_oracles.insert(p.raw_form_id));
    assert_eq!((p.internal_version, p.payload_len, n), (ver, body, count));
    assert_eq!(rel(p, f.edid().unwrap().framing), (6, edid));
    assert_eq!(
        (rel(p, f.obnd().framing), hex(f.obnd().raw_bytes())),
        ((obnd, 12), ob.to_string())
    );
    assert_eq!(f.modl().map(|m| rel(p, m.framing)), model);
    assert_eq!(
        (rel(p, f.pnam().framing), hex(f.pnam().raw_bytes())),
        ((pnam, 4), pn.to_string())
    );
    for (field, expected) in [(f.snam(), sn), (f.vnam(), vn)] {
        assert_eq!(
            field.map(|v| (rel(p, v.framing), hex(v.raw_bytes()))),
            expected.map(|(off, b)| ((off, 4), b.to_string()))
        );
    }
    assert_eq!(rel(p, f.fnam().framing), (fnam, 2));
    assert_eq!(f.fnam().raw_bytes(), &[0, 0]);
}

fn verify_raw(
    raw: &[u8],
    p: &TypedVersionProvenance,
    f: &ActiV131Fields,
    total: usize,
    opaque: usize,
) -> usize {
    let h = p.header_offset as usize;
    assert_eq!(&raw[h..h + 4], b"ACTI");
    assert_eq!(
        u32::from_le_bytes(raw[h + 4..h + 8].try_into().unwrap()) as u64,
        p.payload_len
    );
    assert_eq!(
        u32::from_le_bytes(raw[h + 12..h + 16].try_into().unwrap()),
        p.raw_form_id
    );
    assert_eq!(
        u16::from_le_bytes(raw[h + 20..h + 22].try_into().unwrap()),
        p.internal_version
    );
    let start = h + 24;
    let body = &raw[start..start + p.payload_len as usize];
    let parts = [
        f.edid().map(|v| (v.framing, v.raw_bytes())),
        Some((f.obnd().framing, f.obnd().raw_bytes())),
        f.modl().map(|v| (v.framing, v.raw_bytes())),
        Some((f.pnam().framing, f.pnam().raw_bytes())),
        f.snam().map(|v| (v.framing, v.raw_bytes())),
        f.vnam().map(|v| (v.framing, v.raw_bytes())),
        Some((f.fnam().framing, f.fnam().raw_bytes())),
    ];
    let mut o = 0;
    let mut n = 0;
    let mut seen = [false; 7];
    let mut last = None;
    while o < body.len() {
        let tag = &body[o..o + 4];
        let len = u16::from_le_bytes(body[o + 4..o + 6].try_into().unwrap()) as usize;
        let (tag, payload, len, extended) = if tag == b"XXXX" {
            assert_eq!(len, 4);
            let size = u32::from_le_bytes(body[o + 6..o + 10].try_into().unwrap()) as usize;
            (&body[o + 10..o + 14], o + 16, size, true)
        } else {
            (tag, o + 6, len, false)
        };
        let bytes = &body[payload..payload + len];
        if let Some(i) = TAGS.iter().position(|t| t.as_slice() == tag) {
            assert!(!extended && !seen[i] && last.is_none_or(|prior| prior < i));
            last = Some(i);
            seen[i] = true;
            let (frame, b) = parts[i].unwrap();
            assert_eq!(
                (
                    frame.tag.0,
                    frame.subrecord_index,
                    frame.extended_size,
                    frame.data_len
                ),
                (*TAGS[i], n, false, len as u64)
            );
            assert_eq!(
                frame.offset,
                TypedFieldOffset::SourceFile((start + payload) as u64)
            );
            assert_eq!(b, bytes);
            match i {
                0 => {
                    assert_eq!(n, 0);
                    assert!((if p.internal_version == 131 {
                        6..=54
                    } else {
                        8..=44
                    })
                    .contains(&len))
                }
                1 => assert_eq!(len, 12),
                2 => assert!((if p.internal_version == 131 {
                    12..=105
                } else {
                    18..=84
                })
                .contains(&len)),
                3..=5 => assert_eq!(len, 4),
                6 => assert_eq!(len, 2),
                _ => unreachable!(),
            }
            if i == 0 || i == 2 {
                assert!(matches!(b.split_last(),Some((&0,head)) if !head.contains(&0)));
            }
        }
        o = payload + len;
        n += 1;
    }
    assert_eq!(n, total);
    assert_eq!(seen, parts.map(|p| p.is_some()));
    assert_eq!(opaque + seen.iter().filter(|v| **v).count(), n);
    [0, 2, 4, 5]
        .iter()
        .enumerate()
        .map(|(bit, i)| usize::from(seen[*i]) << bit)
        .sum()
}
fn session(root: &Path, slots: &[usize], scan: &mut Scan) {
    let inputs = slots
        .iter()
        .map(|&i| PluginInput::from_file(root.join(ESM[i]), false).unwrap())
        .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let pinned = &doc.state.as_ref().unwrap().pinned;
    let links: Vec<_> = pinned
        .iter()
        .map(|p| {
            let meta = ck_masters::extract_plugin_metadata_from_bytes(
                p.source.as_slice(),
                Default::default(),
            )
            .unwrap();
            let mut names: Vec<_> = meta
                .masters
                .iter()
                .map(|m| {
                    std::str::from_utf8(m.raw_name.without_single_trailing_nul().unwrap())
                        .unwrap()
                        .to_owned()
                })
                .collect();
            names.push(p.name.clone());
            names
        })
        .collect();
    let mut cursor = None;
    let mut repeated_base = HashSet::new();
    loop {
        let page = doc
            .catalog_page(
                &rev,
                &CatalogQuery {
                    record_type: Some(FOURCC_ACTI),
                    ..Default::default()
                },
                cursor.as_ref(),
            )
            .unwrap();
        for row in page.rows {
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            for idx in 0..row.version_count {
                let info = doc
                    .inspect_typed_version(&rev, &sel, VersionSelector::Index(idx))
                    .unwrap();
                assert!(info.read_only && info.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                let p = &info.version.provenance;
                let src = pinned
                    .iter()
                    .position(|f| f.name.eq_ignore_ascii_case(p.plugin_name.as_str()))
                    .unwrap();
                let slot = ESM
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(&pinned[src].name))
                    .unwrap();
                assert!(slots.contains(&slot));
                let encoded_slot = (p.raw_form_id >> 24) as usize;
                assert!(row
                    .namespace
                    .as_str()
                    .eq_ignore_ascii_case(&links[src][encoded_slot]));
                assert_eq!(row.local_id, p.raw_form_id & 0xffffff);
                assert_eq!(p.record_type, FOURCC_ACTI);
                assert!(!p.is_compressed);
                let identity = (p.record_seq, p.header_offset);
                let repeated = slot == 0 && slots.len() > 1;
                if repeated {
                    assert!(repeated_base.insert(identity));
                } else {
                    assert!(scan.physical[slot].insert(identity));
                }
                let raw = pinned[src].source.as_slice();
                let h = p.header_offset as usize;
                assert_eq!(
                    u16::from_le_bytes(raw[h + 20..h + 22].try_into().unwrap()),
                    p.internal_version
                );
                let legacy = p.internal_version != 131;
                let (TypedVersionPayload::ActiV131 {
                    fields,
                    decoded_body_bytes,
                    total_subrecords,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated: false,
                }
                | TypedVersionPayload::ActiLegacy {
                    fields,
                    decoded_body_bytes,
                    total_subrecords,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated: false,
                }) = &info.version.payload
                else {
                    panic!("{p:?}")
                };
                assert_eq!(
                    legacy,
                    matches!(info.version.payload, TypedVersionPayload::ActiLegacy { .. })
                );
                assert_eq!(*decoded_body_bytes, p.payload_len);
                assert_eq!(opaque_fields.len(), *total_opaque_fields);
                let mask = verify_raw(raw, p, fields, *total_subrecords, *total_opaque_fields);
                if legacy {
                    assert_eq!(slot, 0);
                    assert!(
                        (53..=2560).contains(decoded_body_bytes)
                            && (4..=10).contains(total_subrecords)
                    );
                    if !repeated {
                        scan.legacy[slot] += 1;
                        scan.legacy_shapes[mask] += 1;
                        *scan.legacy_versions.entry(p.internal_version).or_default() += 1;
                        legacy_oracle(p, fields, *total_subrecords, scan);
                    }
                } else {
                    assert!(
                        (36..=9249).contains(decoded_body_bytes)
                            && (3..=26).contains(total_subrecords)
                    );
                    if !repeated {
                        scan.supported[slot] += 1;
                        scan.shapes[mask] += 1;
                        oracle(slot, p, fields, scan);
                    }
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(
                        matches!((legacy, w.payload),(false, TypedInspectionPayload::ActiV131{fields:f,..}) | (true, TypedInspectionPayload::ActiLegacy{fields:f,..}) if f==*fields)
                    );
                }
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    if slots.len() > 1 {
        assert_eq!(repeated_base, scan.physical[0]);
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
#[test]
#[ignore = "requires CK_CLI_DATA with eight independent single-link ESM copies"]
fn installed_acti_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }
    assert_eq!(scan.supported, [853, 56, 298, 108, 172, 52, 226, 949]);
    assert_eq!(scan.legacy, [431, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(scan.physical.iter().map(HashSet::len).sum::<usize>(), 3145);
    for rows in &scan.physical {
        assert_eq!(
            rows.iter().map(|x| x.0).collect::<HashSet<_>>().len(),
            rows.len()
        );
        assert_eq!(
            rows.iter().map(|x| x.1).collect::<HashSet<_>>().len(),
            rows.len()
        );
    }
    let mut shapes = [0; 16];
    for (mask, count) in [(3, 2408), (1, 191), (7, 74), (11, 39), (9, 1), (0, 1)] {
        shapes[mask] = count;
    }
    assert_eq!(scan.shapes, shapes);
    assert_eq!(scan.seen_oracles.len(), 7);
    assert_eq!(scan.legacy_oracles.len(), 7);
    assert_eq!(
        scan.legacy_versions,
        BTreeMap::from([
            (54, 2),
            (55, 2),
            (63, 3),
            (76, 2),
            (77, 3),
            (78, 1),
            (81, 1),
            (86, 2),
            (99, 1),
            (100, 18),
            (105, 2),
            (106, 2),
            (109, 4),
            (110, 4),
            (111, 2),
            (112, 5),
            (116, 1),
            (118, 5),
            (119, 1),
            (120, 8),
            (122, 19),
            (124, 1),
            (126, 250),
            (127, 45),
            (128, 31),
            (129, 4),
            (130, 12)
        ])
    );
    let mut legacy_shapes = [0; 16];
    for (mask, count) in [(1, 259), (3, 168), (7, 1), (11, 3)] {
        legacy_shapes[mask] = count;
    }
    assert_eq!(scan.legacy_shapes, legacy_shapes);
}
