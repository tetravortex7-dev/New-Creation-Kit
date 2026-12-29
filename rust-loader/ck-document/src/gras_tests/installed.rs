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
    f: &GrasV131Fields,
    total: usize,
    scan: &mut Scan,
) {
    let (size, count, positions, fixed) = match (slot, p.raw_form_id) {
        (0, 0x0023AD22) => (
            193,
            5,
            [(6, 17), (29, 12), (47, 34), (161, 32)],
            [
                "eeffe7fffdff200012000800",
                "0200373f4000803e07000000000000429a99993e8fc2753c0000204107000000",
            ],
        ),
        (3, 0x0100D821) => (
            226,
            5,
            [(6, 32), (44, 12), (62, 52), (194, 32)],
            [
                "f0fff1ffffff10000f000900",
                "0a003c3f0000803e00000000000000420000803ecdcc4c3d0000204105000000",
            ],
        ),
        (6, 0x0100B8FE) => (
            196,
            5,
            [(6, 23), (35, 12), (53, 31), (164, 32)],
            [
                "ddfff5fffdff340021001e00",
                "03001e0000000000000000000000a0419a99993e9a99193e0000c84207000000",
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
            f.data().framing,
        ]
        .map(|x| rel(p, x)),
        positions
    );
    assert_eq!(
        [f.obnd().raw_bytes(), f.data().raw_bytes(),].map(hex),
        fixed
    );
}
fn physical_identities(raw: &[u8]) -> HashSet<(u64, u64)> {
    let mut identities = HashSet::new();
    let mut ends = vec![raw.len()];
    let mut h = 0;
    let mut seq = 0_u64;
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
                assert!(h + 24 + size <= end);
                if tag == b"GRAS" {
                    assert!(identities.insert((seq, h as u64)));
                }
                seq += 1;
                h += 24 + size;
            }
        }
    }
    identities
}
fn verify_raw_body(
    raw: &[u8],
    p: &TypedVersionProvenance,
    parts: [(TypedFieldFraming, &[u8]); 4],
    (total, opaque): (usize, usize),
) {
    let h = p.header_offset as usize;
    assert_eq!(&raw[h..h + 4], b"GRAS");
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
    let mut seen = [false; 4];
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
        assert_eq!(tag, [b"EDID", b"OBND", b"MODL", b"MODT", b"DATA"][n]);
        if tag == b"MODT" {
            assert!(matches!(len, 68 | 80));
        }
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
                0 => assert!((15..=32).contains(&len)),
                1 => assert_eq!(len, 12),
                2 => assert!((31..=52).contains(&len)),
                3 => assert_eq!(len, 32),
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
    assert_eq!(opaque + 4, n);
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
fn gras_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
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
fn gras_independent_scan_matches_memory_catalog_and_override() {
    let payload = [
        sub(b"EDID", b"SyntheticGrass01\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"MODL", b"Meshes\\SyntheticGrassExample000.nif\0"),
        sub(b"MODT", &[0; 68]),
        sub(b"DATA", &[0; 32]),
    ]
    .concat();
    let base = || {
        PluginInput::from_memory(
            ESM[0],
            [
                tes4(1, 1, &[]),
                group(b"GRAS", &[record_ver(b"GRAS", 0x821, 0, 131, &payload)]),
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
                b"GRAS",
                &[
                    record_ver(b"GRAS", 0x821, 0, 131, &payload),
                    record_ver(b"GRAS", 0x01000822, 0, 131, &payload),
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
                    record_type: Some(FOURCC_GRAS),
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
                assert_eq!(p.version_index, idx);
                assert_eq!(p.plugin_index, src);
                assert!(!p.is_tombstone);
                assert_eq!(p.is_winner, idx + 1 == row.version_count);
                let encoded_slot = (p.raw_form_id >> 24) as usize;
                assert!(row
                    .namespace
                    .as_str()
                    .eq_ignore_ascii_case(&links[src][encoded_slot]));
                assert_eq!(row.local_id, p.raw_form_id & 0xffffff);
                assert_eq!(p.record_type, FOURCC_GRAS);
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
                let TypedVersionPayload::GrasV131 {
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
                assert!((189..=226).contains(decoded_body_bytes) && *total_subrecords == 5);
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
                        (fields.data().framing, fields.data().raw_bytes()),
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
                    assert_eq!(w.winner_source_plugin.as_ref(), Some(&p.plugin_name));
                    assert_eq!(w.winner_raw_form_id, Some(p.raw_form_id));
                    assert_eq!(w.winner_record_seq, Some(p.record_seq));
                    assert_eq!(w.winner_payload_len, Some(p.payload_len));
                    assert_eq!(w.winner_version, Some(p.handle));
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(
                        matches!(w.payload, TypedInspectionPayload::GrasV131 { fields: f, .. } if f == *fields)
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
                    matches!(cmp.outcome,TypedVersionCompareOutcome::GrasV131(ref d) if !d.opaque_fields_compared && !d.any_known_field_different)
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
            physical_identities(file.source.as_slice()),
            scan.physical[slot]
        );
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight independent single-link ESM copies"]
fn installed_gras_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }

    assert_eq!(scan.supported, [82, 0, 0, 10, 0, 0, 15, 0]);
    assert_eq!(scan.seen_oracles.len(), 3);
    assert_eq!(scan.physical.iter().map(HashSet::len).sum::<usize>(), 107);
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
