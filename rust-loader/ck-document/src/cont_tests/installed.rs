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
    shapes: [usize; 2],
    legacy_versions: BTreeMap<u16, usize>,
    seen_oracles: HashSet<(usize, u32)>,
    legacy_oracles: HashSet<u32>,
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
fn oracle(
    slot: usize,
    p: &TypedVersionProvenance,
    f: &ContV131Fields,
    total: usize,
    scan: &mut Scan,
) {
    let key = (slot, p.raw_form_id);
    let (b, n, e, ob, oh, m, dt, dh, s, q) = match key {
        (0, 0x0024A336) => (
            677,
            10,
            37,
            497,
            "a3ffd7ff00005a001d007e00",
            (525, 41),
            598,
            "0000000000",
            None,
            None,
        ),
        (0, 0x001E7DC9) => (
            8187,
            579,
            21,
            33,
            "e5fff4ff00001b000a001700",
            (61, 23),
            8182,
            "0000000000",
            None,
            None,
        ),
        (1, 0x0100A5F4) => (
            130,
            6,
            17,
            29,
            "efffecff0000110010009400",
            (57, 36),
            125,
            "0200000000",
            None,
            None,
        ),
        (0, 0x00247E89) => (
            311,
            10,
            42,
            54,
            "e9fff3ffe6ff180000001a00",
            (72, 60),
            286,
            "0300000000",
            Some((297, "3e1d0b00")),
            Some((307, "3d1d0b00")),
        ),
        (7, 0x01007278) => (
            423,
            16,
            49,
            61,
            "e4ffe4ff00001c001c004e00",
            (141, 55),
            376,
            "0300000000",
            Some((409, "f2580700")),
            Some((419, "f0580700")),
        ),
        _ => return,
    };
    assert!(scan.seen_oracles.insert(key));
    assert_eq!((p.payload_len, total), (b, n));
    assert_eq!(rel(p, f.edid().framing), (6, e));
    assert_eq!(rel(p, f.modl().framing), m);
    assert_eq!(
        (rel(p, f.obnd().framing), hex(f.obnd().raw_bytes())),
        ((ob, 12), oh.into())
    );
    assert_eq!(
        (rel(p, f.data().framing), hex(f.data().raw_bytes())),
        ((dt, 5), dh.into())
    );
    for (a, b) in [(f.snam(), s), (f.qnam(), q)] {
        assert_eq!(
            a.map(|v| (rel(p, v.framing), hex(v.raw_bytes()))),
            b.map(|(o, h)| ((o, 4), h.into()))
        );
    }
}
fn legacy_oracle(p: &TypedVersionProvenance, f: &ContFields, total: usize, scan: &mut Scan) {
    let (ver, b, n, e, ob, m, dt) = match p.raw_form_id {
        0x0000000E => (121, 110, 7, 8, 20, (38, 19), 85),
        0x00181DE6 => (127, 185, 9, 24, 36, (54, 42), 180),
        0x0022B4A3 => (128, 174, 8, 27, 39, (57, 42), 169),
        0x001338A5 => (129, 276, 16, 17, 29, (47, 42), 271),
        0x001A45A9 => (130, 195, 10, 20, 32, (50, 42), 190),
        _ => return,
    };
    assert!(scan.legacy_oracles.insert(p.raw_form_id));
    assert_eq!((p.internal_version, p.payload_len, total), (ver, b, n));
    assert_eq!(p.flags.raw, 0);
    assert_eq!(rel(p, f.edid().framing), (6, e));
    assert_eq!(
        (rel(p, f.obnd().framing), hex(f.obnd().raw_bytes())),
        ((ob, 12), "000000000000000000000000".into())
    );
    assert_eq!(rel(p, f.modl().framing), m);
    assert_eq!(
        (rel(p, f.data().framing), hex(f.data().raw_bytes())),
        ((dt, 5), "0200000000".into())
    );
    assert!(f.snam().is_none() && f.qnam().is_none());
}
fn verify_raw(
    raw: &[u8],
    p: &TypedVersionProvenance,
    f: &ContFields,
    total: usize,
    opaque: usize,
) -> usize {
    let h = p.header_offset as usize;
    assert_eq!(&raw[h..h + 4], b"CONT");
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
    let legacy = p.internal_version != 131;
    let start = h + 24;
    let body = &raw[start..start + p.payload_len as usize];
    let parts = [
        Some((f.edid().framing, f.edid().raw_bytes())),
        Some((f.obnd().framing, f.obnd().raw_bytes())),
        Some((f.modl().framing, f.modl().raw_bytes())),
        Some((f.data().framing, f.data().raw_bytes())),
        f.snam().map(|v| (v.framing, v.raw_bytes())),
        f.qnam().map(|v| (v.framing, v.raw_bytes())),
    ];
    let mut o = 0;
    let mut n = 0;
    let mut seen = [false; 6];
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
                    assert!((if legacy { 8..=33 } else { 9..=49 }).contains(&len));
                }
                1 => assert_eq!(len, 12),
                2 => assert!((if legacy { 19..=42 } else { 22..=82 }).contains(&len)),
                3 => assert_eq!(len, 5),
                4 | 5 => {
                    assert!(!legacy);
                    assert_eq!(len, 4);
                }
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
    assert_eq!(seen[4], seen[5]);
    if legacy {
        assert!(!seen[4] && !seen[5]);
    }
    usize::from(seen[4])
}
fn raw_masters(raw: &[u8]) -> Vec<String> {
    assert_eq!(&raw[..4], b"TES4");
    let size = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
    let mut body = &raw[24..24 + size];
    let mut names = Vec::new();
    while !body.is_empty() {
        let tag = &body[..4];
        let len = u16::from_le_bytes(body[4..6].try_into().unwrap()) as usize;
        let (mut data, rest) = body[6..].split_at(len);
        body = rest;
        let tag = if tag == b"XXXX" {
            let len = u32::from_le_bytes(data.try_into().unwrap()) as usize;
            let next = &body[..4];
            assert_ne!(next, b"XXXX");
            (data, body) = body[6..].split_at(len);
            next
        } else {
            tag
        };
        if tag == b"MAST" {
            let name = data.strip_suffix(&[0]).unwrap();
            assert!(!name.is_empty() && !name.contains(&0));
            names.push(std::str::from_utf8(name).unwrap().to_owned());
        }
    }
    names
}

#[test]
fn cont_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
    let mut file = tes4(1, 0, &[b"Z.esm\0", b"A.esm\0"]);
    file.extend(sub(b"MAST", b"Outside.esm\0"));
    assert_eq!(raw_masters(&file), ["Z.esm", "A.esm"]);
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
            let mut names = raw_masters(p.source.as_slice());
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
                    record_type: Some(FOURCC_CONT),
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
                assert_eq!(p.record_type, FOURCC_CONT);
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
                assert_eq!(&raw[h..h + 4], b"CONT");
                assert_eq!(
                    u32::from_le_bytes(raw[h + 4..h + 8].try_into().unwrap()) as u64,
                    p.payload_len
                );
                assert_eq!(
                    u32::from_le_bytes(raw[h + 12..h + 16].try_into().unwrap()),
                    p.raw_form_id
                );
                let flags = u32::from_le_bytes(raw[h + 8..h + 12].try_into().unwrap());
                assert_eq!(p.flags.raw, flags);
                assert_eq!(
                    p.is_compressed,
                    flags & ck_format::RECORD_FLAG_COMPRESSED != 0
                );
                assert!(!p.is_compressed);
                let legacy = p.internal_version != 131;
                let (TypedVersionPayload::ContV131 {
                    fields,
                    decoded_body_bytes,
                    total_subrecords,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated,
                }
                | TypedVersionPayload::ContLegacy {
                    fields,
                    decoded_body_bytes,
                    total_subrecords,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated,
                }) = &info.version.payload
                else {
                    panic!("{p:?}")
                };
                assert_eq!(
                    legacy,
                    matches!(info.version.payload, TypedVersionPayload::ContLegacy { .. })
                );
                assert_eq!(*decoded_body_bytes, p.payload_len);
                assert_eq!(
                    opaque_fields.len(),
                    (*total_opaque_fields).min(MAX_TYPED_OPAQUE_FIELDS)
                );
                assert_eq!(
                    *opaque_fields_truncated,
                    *total_opaque_fields > opaque_fields.len()
                );
                let mask = verify_raw(raw, p, fields, *total_subrecords, *total_opaque_fields);
                if legacy {
                    assert_eq!(slot, 0);
                    assert_eq!(flags, 0);
                    assert!(
                        (110..=307).contains(decoded_body_bytes)
                            && (5..=18).contains(total_subrecords)
                    );
                    if !repeated {
                        scan.legacy[slot] += 1;
                        *scan.legacy_versions.entry(p.internal_version).or_default() += 1;
                        legacy_oracle(p, fields, *total_subrecords, scan);
                    }
                } else {
                    assert!(
                        (130..=8187).contains(decoded_body_bytes)
                            && (5..=579).contains(total_subrecords)
                    );
                    if !repeated {
                        scan.supported[slot] += 1;
                        scan.shapes[mask] += 1;
                        oracle(slot, p, fields, *total_subrecords, scan);
                    }
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.winner_flags.unwrap().raw, flags);
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(
                        matches!((legacy, w.payload), (false, TypedInspectionPayload::ContV131 { fields: f, .. }) | (true, TypedInspectionPayload::ContLegacy { fields: f, .. }) if f == *fields)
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
fn installed_cont_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }
    assert_eq!(scan.supported, [447, 15, 2, 37, 33, 20, 57, 90]);
    assert_eq!(scan.legacy, [24, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        scan.legacy_versions,
        BTreeMap::from([(121, 2), (127, 14), (128, 3), (129, 1), (130, 4)])
    );
    assert_eq!(scan.shapes, [328, 373]);
    assert_eq!(scan.seen_oracles.len(), 5);
    assert_eq!(scan.legacy_oracles.len(), 5);
    assert_eq!(scan.physical.iter().map(HashSet::len).sum::<usize>(), 725);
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
}
