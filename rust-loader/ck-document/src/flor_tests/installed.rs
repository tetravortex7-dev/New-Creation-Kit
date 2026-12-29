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

fn oracle(
    slot: usize,
    p: &TypedVersionProvenance,
    f: &FlorV131Fields,
    total: usize,
    scan: &mut Scan,
) {
    let (size, count, positions, fixed) = match (slot, p.raw_form_id) {
        (0, 0x001F24B5) => (
            427,
            18,
            [
                (6, 23),
                (35, 12),
                (73, 37),
                (375, 4),
                (395, 2),
                (403, 4),
                (413, 4),
            ],
            [
                "90ffa6fffcff610067001700",
                "cc4c3300",
                "0000",
                "b6241f00",
                "0c3d2200",
            ],
        ),
        (3, 0x0104DCB5) => (
            255,
            11,
            [
                (6, 22),
                (34, 12),
                (62, 49),
                (203, 4),
                (223, 2),
                (231, 4),
                (241, 4),
            ],
            [
                "e5fff2ffdbff09000e000200",
                "cc4c3300",
                "0000",
                "73e70401",
                "23a52300",
            ],
        ),
        (5, 0x01004BD2) => (
            316,
            13,
            [
                (6, 17),
                (95, 12),
                (123, 47),
                (264, 4),
                (284, 2),
                (292, 4),
                (302, 4),
            ],
            [
                "e8fff1ff000018000f002300",
                "cc4c3300",
                "0000",
                "d34b0001",
                "c8240001",
            ],
        ),
        (6, 0x0101CD25) => (
            251,
            11,
            [
                (6, 20),
                (32, 12),
                (60, 47),
                (199, 4),
                (219, 2),
                (227, 4),
                (237, 4),
            ],
            [
                "c6ffb9fff2ff3b003d005700",
                "cc4c3300",
                "0000",
                "24cd0101",
                "093d2200",
            ],
        ),
        (7, 0x0100A707) => (
            462,
            18,
            [
                (6, 32),
                (44, 12),
                (92, 41),
                (406, 4),
                (430, 2),
                (438, 4),
                (448, 4),
            ],
            [
                "a3ff6ffff8ff6b007c007200",
                "cc4c3300",
                "0000",
                "0e401c00",
                "4c2c2200",
            ],
        ),

        _ => return,
    };
    assert!(scan.seen_oracles.insert((slot, p.raw_form_id)));
    assert_eq!((p.payload_len, total), (size, count));
    assert_eq!(
        [
            f.edid().framing,
            f.obnd().framing,
            f.modl().framing,
            f.pnam().framing,
            f.fnam().framing,
            f.pfig().framing,
            f.snam().framing
        ]
        .map(|x| rel(p, x)),
        positions
    );
    assert_eq!(
        [
            f.obnd().raw_bytes(),
            f.pnam().raw_bytes(),
            f.fnam().raw_bytes(),
            f.pfig().raw_bytes(),
            f.snam().raw_bytes()
        ]
        .map(hex),
        fixed
    );
}
fn physical_offsets(raw: &[u8]) -> HashSet<u64> {
    let mut offsets = HashSet::new();
    let mut ends = vec![raw.len()];
    let mut h = 0;
    while let Some(&end) = ends.last() {
        if h == end {
            ends.pop();
            continue;
        }
        assert!(h + 24 <= end);
        let size = u32::from_le_bytes(raw[h + 4..h + 8].try_into().unwrap()) as usize;
        match &raw[h..h + 4] {
            b"GRUP" => {
                assert!(size >= 24 && h + size <= end);
                ends.push(h + size);
                h += 24;
            }
            tag => {
                if tag == b"FLOR" {
                    assert!(offsets.insert(h as u64));
                }
                h += 24 + size;
            }
        }
    }
    offsets
}
fn verify_raw_body(
    raw: &[u8],
    p: &TypedVersionProvenance,
    parts: [(TypedFieldFraming, &[u8]); 7],
    (total, opaque): (usize, usize),
) {
    let h = p.header_offset as usize;
    assert_eq!(&raw[h..h + 4], b"FLOR");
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
            let (frame, b) = parts[i];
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
                0 => assert_eq!(n, 0),
                1 => assert_eq!(len, 12),
                2 => (),
                3 | 5 | 6 => assert_eq!(len, 4),
                4 => assert_eq!(len, 2),
                _ => unreachable!(),
            }
            if i == 0 || i == 2 {
                assert!(matches!(bytes.split_last(), Some((&0, head)) if !head.contains(&0)));
            }
        }
        o = payload + len;
        n += 1;
    }
    assert!(seen.into_iter().all(|v| v));
    assert_eq!(n, total);
    assert_eq!(opaque + 7, n);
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
fn flor_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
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
    verify_session(&doc, slots, scan);
}

#[test]
fn flor_independent_scan_matches_memory_catalog_and_override() {
    let mut payload = body(RAW, &[0; 140]);
    for _ in 0..3 {
        payload.extend(sub(b"MODT", &[1; 4]));
    }
    let base = || {
        PluginInput::from_memory(
            ESM[0],
            [
                tes4(1, 1, &[]),
                group(b"FLOR", &[record_ver(b"FLOR", 0x821, 0, 131, &payload)]),
            ]
            .concat(),
            false,
        )
    };
    let patch = PluginInput::from_memory(
        ESM[3],
        [
            tes4(1, 2, &[b"Fallout4.esm\0"]),
            group(
                b"FLOR",
                &[
                    record_ver(b"FLOR", 0x821, 0, 131, &payload),
                    record_ver(b"FLOR", 0x01000822, 0, 131, &payload),
                ],
            ),
        ]
        .concat(),
        false,
    );
    let mut scan = Scan::default();
    verify_session(&open_doc(vec![base()]), &[0], &mut scan);
    verify_session(&open_doc(vec![base(), patch]), &[0, 3], &mut scan);
    assert_eq!(scan.supported, [1, 0, 0, 2, 0, 0, 0, 0]);
}
fn verify_session(doc: &Document, slots: &[usize], scan: &mut Scan) {
    let rev = doc.revision();
    let pinned = &doc.state.as_ref().unwrap().pinned;
    let links: Vec<_> = pinned
        .iter()
        .map(|p| {
            let slot = ESM
                .iter()
                .position(|n| n.eq_ignore_ascii_case(&p.name))
                .unwrap();
            let mut names = raw_masters(p.source.as_slice());
            if slot == 0 {
                assert!(names.is_empty());
            } else {
                assert_eq!(names.len(), 1);
                assert!(names[0].eq_ignore_ascii_case("Fallout4.esm"));
            }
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
                    record_type: Some(FOURCC_FLOR),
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
                assert_eq!(p.record_type, FOURCC_FLOR);
                let identity = (p.record_seq, p.header_offset);
                let repeated = slot == 0 && slots.len() > 1;
                if repeated {
                    assert!(repeated_base.insert(identity));
                } else {
                    assert!(scan.physical[slot].insert(identity));
                }
                let raw = pinned[src].source.as_slice();
                let h = p.header_offset as usize;
                let flags = u32::from_le_bytes(raw[h + 8..h + 12].try_into().unwrap());
                assert_eq!(p.flags.raw, flags);
                assert_eq!((p.internal_version, flags), (131, 0));
                assert!(!p.is_compressed);
                let TypedVersionPayload::FlorV131 {
                    fields,
                    decoded_body_bytes,
                    total_subrecords,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated,
                } = &info.version.payload
                else {
                    panic!("{p:?}")
                };
                assert_eq!(*decoded_body_bytes, p.payload_len);
                assert!(
                    (230..=672).contains(decoded_body_bytes)
                        && (11..=23).contains(total_subrecords)
                );
                assert_eq!(
                    opaque_fields.len(),
                    (*total_opaque_fields).min(MAX_TYPED_OPAQUE_FIELDS)
                );
                assert_eq!(
                    *opaque_fields_truncated,
                    *total_opaque_fields > opaque_fields.len()
                );
                verify_raw_body(
                    raw,
                    p,
                    [
                        (fields.edid().framing, fields.edid().raw_bytes()),
                        (fields.obnd().framing, fields.obnd().raw_bytes()),
                        (fields.modl().framing, fields.modl().raw_bytes()),
                        (fields.pnam().framing, fields.pnam().raw_bytes()),
                        (fields.fnam().framing, fields.fnam().raw_bytes()),
                        (fields.pfig().framing, fields.pfig().raw_bytes()),
                        (fields.snam().framing, fields.snam().raw_bytes()),
                    ],
                    (*total_subrecords, *total_opaque_fields),
                );
                if !repeated {
                    scan.supported[slot] += 1;
                    oracle(slot, p, fields, *total_subrecords, scan);
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.winner_flags.unwrap().raw, flags);
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(
                        matches!(w.payload, TypedInspectionPayload::FlorV131 { fields: f, .. } if f == *fields)
                    );
                }
                let cmp = doc
                    .compare_typed_versions(
                        &rev,
                        &sel,
                        [VersionSelector::Index(idx), VersionSelector::Index(idx)],
                    )
                    .unwrap();
                assert!(
                    cmp.read_only
                        && !cmp.full_record_equality_claimed
                        && cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES
                );

                assert!(
                    matches!(cmp.outcome,TypedVersionCompareOutcome::FlorV131(ref d) if !d.opaque_fields_compared && !d.any_known_field_different)
                );
                assert!(cmp
                    .sides
                    .iter()
                    .all(|side| side.payload == info.version.payload && side.provenance == *p));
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

    for file in pinned.iter() {
        let slot = ESM
            .iter()
            .position(|x| x.eq_ignore_ascii_case(&file.name))
            .unwrap();
        assert_eq!(
            physical_offsets(file.source.as_slice()),
            scan.physical[slot].iter().map(|x| x.1).collect()
        );
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight independent single-link ESM copies"]
fn installed_flor_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }

    assert_eq!(scan.supported, [53, 0, 0, 8, 0, 1, 2, 19]);
    assert_eq!(scan.seen_oracles.len(), 5);
    assert_eq!(scan.physical.iter().map(HashSet::len).sum::<usize>(), 83);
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
