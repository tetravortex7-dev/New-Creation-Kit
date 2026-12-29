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
    physical: [HashSet<(u64, u64)>; 8],
    supported: [usize; 8],
    legacy: [usize; 8],
    shapes: [usize; 16],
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
        131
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
                    assert!((6..=54).contains(&len))
                }
                1 => assert_eq!(len, 12),
                2 => assert!((12..=105).contains(&len)),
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
                if p.internal_version != 131 {
                    assert_eq!(slot, 0);
                    assert!(
                        matches!(info.version.payload,TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion{record_type:FOURCC_ACTI,internal_version,supported_versions:[131],..}) if internal_version==p.internal_version)
                    );
                    if !repeated {
                        scan.legacy[slot] += 1;
                    }
                    continue;
                }
                let TypedVersionPayload::ActiV131 {
                    fields,
                    decoded_body_bytes,
                    total_subrecords,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated: false,
                } = &info.version.payload
                else {
                    panic!("{p:?}")
                };
                assert_eq!(*decoded_body_bytes, p.payload_len);
                assert_eq!(opaque_fields.len(), *total_opaque_fields);
                assert!(
                    (36..=9249).contains(decoded_body_bytes) && (3..=26).contains(total_subrecords)
                );
                let mask = verify_raw(raw, p, fields, *total_subrecords, *total_opaque_fields);
                if !repeated {
                    scan.supported[slot] += 1;
                    scan.shapes[mask] += 1;
                    oracle(slot, p, fields, scan);
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(
                        matches!(w.payload,TypedInspectionPayload::ActiV131{fields:f,..} if f==*fields)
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
}
