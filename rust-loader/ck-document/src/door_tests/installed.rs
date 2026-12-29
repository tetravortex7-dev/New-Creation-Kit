use super::*;
use std::collections::HashSet;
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
    offsets: [HashSet<u64>; 8],
    versions: [[usize; 3]; 8],
    shapes: [[usize; 8]; 2],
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
fn oracle(slot: usize, p: &TypedVersionProvenance, f: &DoorFields, scan: &mut Scan) {
    let key = (slot, p.raw_form_id);
    let (v, body, edid, obnd_off, obnd, modl, snam, anam, fnam) = match key {
        (0, 0x0024A40C) => (
            131,
            86,
            35,
            47,
            "000000000000000000000000",
            None,
            Some((65, "05fd1000")),
            Some((75, "04fd1000")),
            85,
        ),
        (0, 0x0007304F) => (
            131,
            823,
            20,
            32,
            "b5ffa2ff000067004e00e600",
            Some((50, 32)),
            None,
            None,
            822,
        ),
        (1, 0x010087B1) => (
            131,
            366,
            31,
            239,
            "e2ff98fffbff1e007800c700",
            Some((267, 46)),
            None,
            Some((355, "fe052300")),
            365,
        ),
        (7, 0x0100811C) => (
            131,
            151,
            21,
            33,
            "cefffaff010030000800a800",
            Some((62, 46)),
            None,
            None,
            150,
        ),
        (0, 0x00000004) => (
            126,
            90,
            13,
            25,
            "e0ffe0ffc0ff200020004000",
            Some((43, 18)),
            None,
            None,
            89,
        ),
        (0, 0x00044A68) => (
            115,
            111,
            16,
            28,
            "f8fffcff0000080009000000",
            Some((46, 36)),
            None,
            None,
            110,
        ),
        (0, 0x001A43F0) => (
            126,
            458,
            19,
            31,
            "b5ffa2ff000067004e00e600",
            Some((49, 32)),
            None,
            None,
            457,
        ),
        (0, 0x0014F725) => (
            126,
            213,
            24,
            36,
            "ecfff3ffeeff0f00f8ff1200",
            Some((54, 62)),
            Some((192, "49ba1800")),
            Some((202, "4aba1800")),
            212,
        ),
        _ => return,
    };
    assert!(scan.seen_oracles.insert(key));
    assert_eq!((p.internal_version, p.payload_len), (v, body));
    assert_eq!(rel(p, f.edid().framing), (6, edid));
    assert_eq!(rel(p, f.obnd().framing), (obnd_off, 12));
    assert_eq!(hex(f.obnd().raw_bytes()), obnd);
    assert_eq!(f.modl().map(|v| rel(p, v.framing)), modl);
    for (sound, expected) in [(f.snam(), snam), (f.anam(), anam)] {
        assert_eq!(
            sound.map(|v| rel(p, v.framing)),
            expected.map(|(o, _)| (o, 4))
        );
        if let (Some(v), Some((_, s))) = (sound, expected) {
            assert_eq!(hex(v.raw_bytes()), s);
        }
    }
    assert_eq!(rel(p, f.fnam().framing), (fnam, 1));
    assert_eq!(f.fnam().raw_bytes(), &[0]);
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
                    record_type: Some(FOURCC_DOOR),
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
                assert_eq!(p.record_type, FOURCC_DOOR);
                assert!(!p.is_compressed);
                if slot == 0 && slots.len() > 1 {
                    assert!(repeated_base.insert(p.header_offset));
                    continue;
                }
                assert!(scan.offsets[slot].insert(p.header_offset));
                let ver = p.internal_version;
                let band = match ver {
                    115 => 0,
                    126 => 1,
                    131 => 2,
                    _ => panic!("{ver}"),
                };
                scan.versions[slot][band] += 1;
                assert_eq!(
                    matches!(info.version.payload, TypedVersionPayload::DoorV131 { .. }),
                    ver == 131
                );
                let (f, decoded, subs, opaque) = match &info.version.payload {
                    TypedVersionPayload::DoorV131 {
                        fields,
                        decoded_body_bytes,
                        total_subrecords,
                        total_opaque_fields,
                        opaque_fields,
                        opaque_fields_truncated: false,
                    }
                    | TypedVersionPayload::DoorLegacy {
                        fields,
                        decoded_body_bytes,
                        total_subrecords,
                        total_opaque_fields,
                        opaque_fields,
                        opaque_fields_truncated: false,
                    } => {
                        assert_eq!(opaque_fields.len(), *total_opaque_fields);
                        (
                            fields,
                            *decoded_body_bytes,
                            *total_subrecords,
                            *total_opaque_fields,
                        )
                    }
                    _ => panic!("{p:?}"),
                };
                assert_eq!(decoded, p.payload_len);
                let modern = ver == 131;
                assert!((if modern { 75..=823 } else { 90..=458 }).contains(&decoded));
                if modern {
                    assert!((5..=12).contains(&subs));
                }
                assert!(
                    (if modern { 10..=59 } else { 13..=24 }).contains(&f.edid().raw_bytes().len())
                );
                assert_eq!(f.edid().framing.subrecord_index, 0);
                assert!(f.edid().nul_terminated() && !f.edid().has_interior_nul());
                if let Some(m) = f.modl() {
                    assert!((if modern { 21..=93 } else { 18..=62 }).contains(&m.raw_bytes().len()));
                    assert!(matches!(m.raw_bytes().split_last(),Some((&0,b)) if !b.contains(&0)));
                }
                let mask = usize::from(f.modl().is_some())
                    + 2 * usize::from(f.snam().is_some())
                    + 4 * usize::from(f.anam().is_some());
                scan.shapes[usize::from(modern)][mask] += 1;
                assert_eq!(subs, opaque + 3 + mask.count_ones() as usize);
                let raw = pinned[src].source.as_slice();
                let mut last = None;
                for (tag, part) in [
                    (b"EDID", Some((f.edid().framing, f.edid().raw_bytes()))),
                    (b"OBND", Some((f.obnd().framing, f.obnd().raw_bytes()))),
                    (b"MODL", f.modl().map(|x| (x.framing, x.raw_bytes()))),
                    (b"SNAM", f.snam().map(|x| (x.framing, x.raw_bytes()))),
                    (b"ANAM", f.anam().map(|x| (x.framing, x.raw_bytes()))),
                    (b"FNAM", Some((f.fnam().framing, f.fnam().raw_bytes()))),
                ] {
                    if let Some((frame, b)) = part {
                        let TypedFieldOffset::SourceFile(o) = frame.offset else {
                            panic!()
                        };
                        assert!(
                            !frame.extended_size && last.is_none_or(|i| i < frame.subrecord_index)
                        );
                        last = Some(frame.subrecord_index);
                        assert!(
                            o >= p.header_offset + 30
                                && o + frame.data_len <= p.header_offset + 24 + p.payload_len
                        );
                        let o = o as usize;
                        assert_eq!(&raw[o - 6..o - 2], tag);
                        assert_eq!(
                            u16::from_le_bytes(raw[o - 2..o].try_into().unwrap()) as usize,
                            b.len()
                        );
                        assert_eq!(&raw[o..o + b.len()], b);
                    }
                }
                oracle(slot, p, f, scan);
                if p.is_winner {
                    let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(winner.read_only && winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(winner.winner_header_offset, Some(p.header_offset));
                    match winner.payload {
                        TypedInspectionPayload::DoorV131 { fields, .. } if modern => {
                            assert_eq!(fields, *f)
                        }
                        TypedInspectionPayload::DoorLegacy { fields, .. } if !modern => {
                            assert_eq!(fields, *f)
                        }
                        _ => panic!(),
                    }
                }
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    if slots.len() > 1 {
        assert_eq!(repeated_base, scan.offsets[0]);
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
#[test]
#[ignore = "requires CK_CLI_DATA with eight independent single-link ESM copies"]
fn installed_door_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }
    assert_eq!(
        scan.versions,
        [
            [1, 3, 367],
            [0, 0, 3],
            [0, 0, 0],
            [0, 0, 35],
            [0, 0, 10],
            [0, 0, 5],
            [0, 0, 20],
            [0, 0, 121]
        ]
    );
    assert_eq!(
        scan.offsets.each_ref().map(HashSet::len),
        [371, 3, 0, 35, 10, 5, 20, 121]
    );
    assert_eq!(scan.offsets.iter().map(HashSet::len).sum::<usize>(), 565);
    assert_eq!(scan.shapes[0], [0, 3, 0, 0, 0, 0, 0, 1]);
    assert_eq!(scan.shapes[1], [0, 141, 0, 13, 1, 7, 10, 389]);
    for (bit, yes, no) in [(1, 554, 11), (2, 413, 152), (4, 408, 157)] {
        let count = |present| {
            scan.shapes
                .iter()
                .flat_map(|a| a.iter().enumerate())
                .filter(|(i, _)| (i & bit != 0) == present)
                .map(|(_, n)| n)
                .sum::<usize>()
        };
        assert_eq!((count(true), count(false)), (yes, no));
    }
    assert_eq!(scan.seen_oracles.len(), 8);
}
