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
    legacy_oracles: HashSet<u32>,
    all_keys: HashSet<(String, u32)>,
    legacy: BTreeMap<u16, usize>,
    flags: BTreeMap<u32, usize>,
    keys: HashSet<(String, u32)>,
    pairs: usize,
    supported: [usize; 8],
    seen_oracles: HashSet<(usize, u32)>,
}

fn oracle(slot: usize, p: &TypedVersionProvenance, f: &ScolV131Fields, scan: &mut Scan) {
    let (seq, h, len, obnd, pairs, data) = match (slot, p.raw_form_id) {
        (0, 0x249df2) => (37464, 0xdb38e9, 924, "00fe00fef4ff080108020002", 4, 560),
        (1, 0x1011290) => (1644, 0x75bf6, 1818, "3cff80fee0ff9e004f02f404", 9, 1568),
        (2, 0x2239cf) => (591, 0x47d33, 1069, "cffff1ff5dff2d0038006602", 8, 224),
        (3, 0x1057127) => (2871, 0x131b0b, 473, "50fe45fe3d00af01fb00a900", 1, 140),
        (5, 0x100207e) => (803, 0x539cb, 356, "e0ffebff0000220025007d00", 2, 84),
        (6, 0x1056dbd) => (3687, 0x18985d, 498, "f4fe00ffe8ff0c0100037701", 1, 56),
        (7, 0x1002674) => (17891, 0x103e56b, 197, "85ff6bffe6ff9400b800d100", 2, 56),
        _ => return,
    };
    assert!(scan.seen_oracles.insert((slot, p.raw_form_id)));
    assert_eq!(
        (p.record_seq, p.header_offset, p.payload_len, p.flags.raw),
        (seq, h, len, 0)
    );
    assert_eq!(
        f.obnd()
            .raw_bytes()
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>(),
        obnd
    );
    assert_eq!(f.pairs().len(), pairs);
    assert_eq!(
        f.pairs()
            .iter()
            .map(|x| x.data.raw_bytes().len())
            .sum::<usize>(),
        data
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
                if tag == b"SCOL" {
                    assert!(identities.insert((seq, h as u64)));
                }
                seq += 1;
                h += 24 + size;
            }
        }
    }
    identities
}

fn raw_fields(raw: &[u8], p: &TypedVersionProvenance, payload: &TypedVersionPayload) {
    let (
        f,
        total_subrecords,
        decoded_body_bytes,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
    ) = match payload {
        TypedVersionPayload::ScolV131 {
            fields,
            total_subrecords,
            decoded_body_bytes,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => (
            fields.as_fields(),
            total_subrecords,
            decoded_body_bytes,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        ),
        TypedVersionPayload::ScolLegacy {
            fields,
            total_subrecords,
            decoded_body_bytes,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => (
            fields,
            total_subrecords,
            decoded_body_bytes,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        ),
        _ => panic!(),
    };
    let start = p.header_offset as usize + 24;
    let body = &raw[start..start + p.payload_len as usize];
    let mut selected = vec![
        (f.edid().framing, f.edid().raw_bytes()),
        (f.obnd().framing, f.obnd().raw_bytes()),
    ];
    if let Some(m) = f.modl() {
        selected.push((m.framing, m.raw_bytes()));
    }
    for pair in f.pairs() {
        selected.push((pair.onam.framing, pair.onam.raw_bytes()));
        selected.push((pair.data.framing, pair.data.raw_bytes()));
    }
    let mut opaque = Vec::new();
    let (mut o, mut n, mut i) = (0, 0, 0);
    while o < body.len() {
        let tag: &[u8; 4] = body[o..o + 4].try_into().unwrap();
        assert_ne!(tag, b"XXXX");
        let len = u16::from_le_bytes(body[o + 4..o + 6].try_into().unwrap()) as usize;
        o += 6;
        let b = &body[o..o + len];
        let frame = TypedFieldFraming {
            tag: ck_format::FourCc(*tag),
            offset: TypedFieldOffset::SourceFile((start + o) as u64),
            data_len: len as u64,
            subrecord_index: n,
            extended_size: false,
        };
        if i >= 4 && i % 2 == 0 {
            assert_eq!(tag, b"DATA")
        }
        match tag {
            b"EDID" | b"OBND" | b"MODL" | b"ONAM" | b"DATA" => {
                let expected = match i {
                    0 => b"EDID",
                    1 => b"OBND",
                    2 => b"MODL",
                    _ if i % 2 == 1 => b"ONAM",
                    _ => b"DATA",
                };
                assert_eq!(tag, expected);
                match tag {
                    b"EDID" | b"MODL" => {
                        assert!(!b.strip_suffix(&[0]).unwrap().contains(&0));
                        if i == 0 {
                            assert_eq!(n, 0);
                            assert!((4..=62).contains(&len))
                        } else {
                            assert!((33..=42).contains(&len))
                        }
                    }
                    b"OBND" => assert_eq!(len, 12),
                    b"ONAM" => assert_eq!(len, 4),
                    _ => assert!((28..=15848).contains(&len) && len % 28 == 0),
                }
                assert_eq!(selected[i], (frame, b));
                i += 1;
            }
            _ => opaque.push(frame),
        }
        o += len;
        n += 1;
    }
    assert_eq!(i, selected.len());
    assert_eq!(
        (*total_subrecords, *decoded_body_bytes, *total_opaque_fields),
        (n, p.payload_len, opaque.len())
    );
    assert_eq!(
        *opaque_fields_truncated,
        opaque.len() > MAX_TYPED_OPAQUE_FIELDS
    );
    assert!(opaque_fields
        .iter()
        .map(|o| o.framing)
        .eq(opaque.into_iter().take(MAX_TYPED_OPAQUE_FIELDS)));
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
fn scol_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
    let mut file = tes4(1, 0, &[b"Z.esm\0", b"A.esm\0"]);
    file.extend(sub(b"MAST", b"Outside.esm\0"));
    assert_eq!(raw_masters(&file), ["Z.esm", "A.esm"]);
}

fn session(root: &Path, slots: &[usize], scan: &mut Scan) -> usize {
    let inputs = slots
        .iter()
        .map(|&i| PluginInput::from_file(root.join(ESM[i]), false).unwrap())
        .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    verify_session(&doc, slots, scan)
}

#[test]
fn scol_independent_scan_matches_memory_catalog_and_override() {
    let payload = [
        sub(b"EDID", b"Test\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"MODL", b"Meshes\\SyntheticModelExample000.nif\0"),
        sub(b"MODT", &[0; 24]),
        sub(b"ONAM", &[0; 4]),
        sub(b"DATA", &[2; 28]),
    ]
    .concat();
    let base = || {
        PluginInput::from_memory(
            ESM[0],
            [
                tes4(1, 2, &[]),
                group(
                    b"SCOL",
                    &[
                        record_ver(b"SCOL", 0x821, 0, 131, &payload),
                        record_ver(
                            b"SCOL",
                            0x822,
                            0,
                            126,
                            &[
                                sub(b"EDID", b"Test\0"),
                                sub(b"OBND", &[0; 12]),
                                sub(b"MODL", &[&[1; 32][..], &[0]].concat()),
                            ]
                            .concat(),
                        ),
                    ],
                ),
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
                b"SCOL",
                &[
                    record_ver(b"SCOL", 0x821, 0x400, 131, &payload),
                    record_ver(b"SCOL", 0x1000823, 0, 131, &payload),
                ],
            ),
        ]
        .concat(),
        false,
    );
    let mut scan = Scan::default();
    assert_eq!(verify_session(&open_doc(vec![base()]), &[0], &mut scan), 2);
    assert_eq!(
        verify_session(&open_doc(vec![base(), patch]), &[0, 3], &mut scan),
        3
    );
    assert_eq!((scan.keys.len(), scan.pairs), (2, 3));
    assert_eq!(scan.legacy, BTreeMap::from([(126, 1)]));
}

fn verify_session(doc: &Document, slots: &[usize], scan: &mut Scan) -> usize {
    let mut session_available = HashSet::new();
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
                    record_type: Some(FOURCC_SCOL),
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
                assert_eq!(info.scope, row.scope);
                assert_ne!(row.scope, Scope::Blocked);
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

                assert_eq!(
                    p.is_tombstone,
                    matches!(info.winner, WinnerOutcome::Deleted { tombstone, .. } if tombstone == p.handle)
                );
                assert_eq!(p.is_winner, info.winner.active_version() == Some(p.handle));
                let encoded_slot = (p.raw_form_id >> 24) as usize;
                assert!(row
                    .namespace
                    .as_str()
                    .eq_ignore_ascii_case(&links[src][encoded_slot]));
                assert_eq!(row.local_id, p.raw_form_id & 0xffffff);
                assert_eq!(p.record_type, FOURCC_SCOL);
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

                assert_eq!(&raw[h..h + 4], b"SCOL");
                assert_eq!(
                    p.payload_len,
                    u32::from_le_bytes(raw[h + 4..h + 8].try_into().unwrap()) as u64
                );
                assert_eq!(
                    p.raw_form_id,
                    u32::from_le_bytes(raw[h + 12..h + 16].try_into().unwrap())
                );
                let version = u16::from_le_bytes(raw[h + 20..h + 22].try_into().unwrap());
                assert_eq!(p.internal_version, version);
                assert_eq!(p.is_compressed, flags & 0x40000 != 0);
                let payload = &info.version.payload;

                assert_eq!(flags & 0x1020, 0);

                assert!(!p.is_compressed);
                assert_ne!(row.scope, Scope::Inactive);
                assert!(info.winner.active_version().is_some());
                raw_fields(raw, p, payload);
                let key = (
                    links[src][encoded_slot].to_ascii_lowercase(),
                    p.raw_form_id & 0xffffff,
                );
                if p.is_winner {
                    assert!(session_available.insert(key.clone()));
                }
                if !repeated {
                    scan.all_keys.insert(key.clone());
                }
                if version == 131 {
                    let TypedVersionPayload::ScolV131 { fields, .. } = payload else {
                        panic!()
                    };
                    assert!((127..=43022).contains(&p.payload_len) && fields.pairs().len() <= 370);
                    if !repeated {
                        scan.keys.insert(key);
                        scan.supported[slot] += 1;
                        scan.pairs += fields.pairs().len();
                        *scan.flags.entry(flags).or_default() += 1;
                        oracle(slot, p, fields, scan);
                    }
                } else {
                    assert_eq!(slot, 0);
                    assert_eq!(flags, 0);
                    let TypedVersionPayload::ScolLegacy { fields, .. } = payload else {
                        panic!()
                    };
                    assert!(fields.pairs().is_empty());
                    assert_eq!(
                        fields.modl().map(|m| m.raw_bytes().len()),
                        match version {
                            71 => None,
                            126 => Some(33),
                            _ => panic!(),
                        }
                    );
                    if !repeated {
                        *scan.legacy.entry(version).or_default() += 1;
                        legacy_oracle(p, fields, scan);
                    }
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.scope, info.scope);
                    assert_eq!(w.winner_flags.unwrap().raw, flags);
                    assert_eq!(w.winner_version, Some(p.handle));
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    match payload {
                        TypedVersionPayload::ScolV131 { fields, .. } => assert!(
                            matches!(w.payload, TypedInspectionPayload::ScolV131 { fields: f, .. } if f == *fields)
                        ),
                        TypedVersionPayload::ScolLegacy { fields, .. } => assert!(
                            matches!(w.payload,TypedInspectionPayload::ScolLegacy{fields:f,..} if f==*fields)
                        ),
                        _ => panic!(),
                    }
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

                if version != 131 {
                    let TypedVersionCompareOutcome::ScolLegacy(d) = &cmp.outcome else {
                        panic!()
                    };
                    assert!(!d.opaque_fields_compared && !d.any_known_field_different);
                    assert_eq!(
                        d.fields.modl,
                        if version == 71 {
                            TypedFieldDifference::BothAbsent
                        } else {
                            TypedFieldDifference::Same
                        }
                    );
                    assert_eq!(d.fields.pairs, TypedFieldDifference::Same);
                } else {
                    assert!(
                        matches!(cmp.outcome, TypedVersionCompareOutcome::ScolV131(ref d) if !d.opaque_fields_compared && !d.any_known_field_different)
                    );
                }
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
    session_available.len()
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight independent single-link ESM copies"]
fn installed_scol_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for (slots, expected) in [
        (&[0][..], 2617),
        (&[0, 1, 2, 3, 4, 5, 6], 3509),
        (&[0, 7], 5059),
    ] {
        assert_eq!(session(&root, slots, &mut scan), expected);
    }

    assert_eq!(scan.supported, [2608, 152, 3, 235, 0, 219, 287, 2442]);
    assert_eq!(scan.legacy, BTreeMap::from([(71, 1), (126, 8)]));
    assert_eq!(
        scan.flags,
        BTreeMap::from([
            (0, 5769),
            (0x400, 71),
            (0x10, 61),
            (0x4000000, 20),
            (0x8000000, 18),
            (0x8000010, 5),
            (0x2000000, 2)
        ])
    );
    assert_eq!(scan.seen_oracles.len(), 7);
    assert_eq!(scan.legacy_oracles.len(), 9);
    let physical = scan.physical.iter().map(HashSet::len).sum::<usize>();
    assert_eq!(physical, 5955);
    assert_eq!(scan.all_keys.len(), 5951);
    assert_eq!(physical - scan.all_keys.len(), 4);
    assert_eq!(scan.pairs, 70674);
    assert_eq!(scan.keys.len(), 5942);
    assert_eq!(scan.supported.iter().sum::<usize>() - scan.keys.len(), 4);
}

fn legacy_oracle(p: &TypedVersionProvenance, f: &ScolFields, scan: &mut Scan) {
    let (v, seq, h, len, edid_len, obnd, model) = match p.raw_form_id {
        0x537C1 => (126, 37992, 0xe7aebd, 143, 13, 25, Some(43)),
        0x115795 => (126, 38334, 0xf05864, 100, 15, 27, Some(45)),
        0x854A0 => (71, 38687, 0xf46568, 57, 33, 45, None),
        0x6B7C9 => (126, 39242, 0xf93a66, 107, 11, 23, Some(41)),
        0x6B7C7 => (126, 39243, 0xf93ae9, 107, 11, 23, Some(41)),
        0x6B1C1 => (126, 39244, 0xf93b6c, 111, 15, 27, Some(45)),
        0x6B19B => (126, 39245, 0xf93bf3, 111, 15, 27, Some(45)),
        0x6AB16 => (126, 39247, 0xf93f64, 107, 11, 23, Some(41)),
        0x6953F => (126, 39249, 0xf942fe, 111, 15, 27, Some(45)),
        _ => return,
    };
    assert!(scan.legacy_oracles.insert(p.raw_form_id));
    assert_eq!(
        (
            p.internal_version,
            p.record_seq,
            p.header_offset,
            p.payload_len
        ),
        (v, seq, h, len)
    );
    let offset = |relative: u64| TypedFieldOffset::SourceFile(h + 24 + relative);
    assert_eq!(f.edid().framing.offset, offset(6));
    assert_eq!(f.edid().raw_bytes().len(), edid_len);
    assert_eq!(f.obnd().framing.offset, offset(obnd));
    assert_eq!(f.obnd().raw_bytes(), &[0; 12]);
    assert_eq!(f.modl().map(|m| m.framing.offset), model.map(offset));
}
