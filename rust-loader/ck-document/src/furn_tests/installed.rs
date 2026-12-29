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
    zero_flags_v131: usize,
    legacy_versions: BTreeMap<u16, usize>,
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
    f: &FurnV131Fields,
    total: usize,
    scan: &mut Scan,
) {
    let key = (slot, p.raw_form_id);
    let (fl, b, n, e, ob, oh, m, pn, ph, fn_off, fh, mn, mh, wb, wh) = match key {
        (6, 0x01037B80) => (
            0x2000u32,
            201u64,
            11usize,
            21u64,
            33u64,
            "000000000000000000000000",
            (51u64, 31u64),
            142u64,
            "00000000",
            152u64,
            "0000",
            160u64,
            "01000040",
            170u64,
            "00",
        ),
        (0, 0x0018863A) => (
            0x2000,
            2499,
            19,
            18,
            826,
            "9affe4fedcff6600ce004202",
            (864, 59),
            1287,
            "00000000",
            1307,
            "0000",
            1315,
            "01000040",
            1325,
            "00",
        ),
        (0, 0x0024A33A) => (
            0x2010,
            1664,
            21,
            32,
            1340,
            "cfff93ff0000320059005300",
            (1378, 73),
            1555,
            "00000000",
            1565,
            "0200",
            1573,
            "01000040",
            1583,
            "00",
        ),
        (1, 0x0100C579) => (
            0x0200_2000,
            661,
            22,
            31,
            236,
            "d8ffe1ff000028000e008a00",
            (264, 61),
            389,
            "00000000",
            409,
            "0200",
            455,
            "03000040",
            465,
            "08",
        ),
        (6, 0x01055A2E) => (
            0x2010,
            426,
            12,
            29,
            41,
            "cbffb7ffd2ff320024000400",
            (59, 50),
            321,
            "00000000",
            331,
            "0000",
            339,
            "01000080",
            349,
            "00",
        ),
        (7, 0x010032AB) => (
            0x12010,
            668,
            18,
            36,
            48,
            "29ffd6fe1effd900db002201",
            (106, 48),
            296,
            "00000000",
            327,
            "0000",
            335,
            "01000040",
            345,
            "00",
        ),
        _ => return,
    };
    assert!(scan.seen_oracles.insert(key));
    assert_eq!((p.flags.raw, p.payload_len, total), (fl, b, n));
    assert_eq!(rel(p, f.edid().framing), (6, e));
    assert_eq!(
        (rel(p, f.obnd().framing), hex(f.obnd().raw_bytes())),
        ((ob, 12), oh.into())
    );
    assert_eq!(rel(p, f.modl().framing), m);
    assert_eq!(
        (rel(p, f.pnam().framing), hex(f.pnam().raw_bytes())),
        ((pn, 4), ph.into())
    );
    assert_eq!(
        (rel(p, f.fnam().framing), hex(f.fnam().raw_bytes())),
        ((fn_off, 2), fh.into())
    );
    assert_eq!(
        (rel(p, f.mnam().framing), hex(f.mnam().raw_bytes())),
        ((mn, 4), mh.into())
    );
    assert_eq!(
        (rel(p, f.wbdt().framing), hex(f.wbdt().raw_bytes())),
        ((wb, 1), wh.into())
    );
}

fn verify_raw(
    raw: &[u8],
    p: &TypedVersionProvenance,
    f: &FurnV131Fields,
    total: usize,
    opaque: usize,
) {
    let h = p.header_offset as usize;
    assert_eq!(&raw[h..h + 4], b"FURN");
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
        (f.edid().framing, f.edid().raw_bytes()),
        (f.obnd().framing, f.obnd().raw_bytes()),
        (f.modl().framing, f.modl().raw_bytes()),
        (f.pnam().framing, f.pnam().raw_bytes()),
        (f.fnam().framing, f.fnam().raw_bytes()),
        (f.mnam().framing, f.mnam().raw_bytes()),
        (f.wbdt().framing, f.wbdt().raw_bytes()),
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
                0 => {
                    assert_eq!(n, 0);
                    assert!((7..=59).contains(&len));
                }
                1 => assert_eq!(len, 12),
                2 => assert!((20..=89).contains(&len)),
                3 => assert_eq!(len, 4),
                4 => assert_eq!(len, 2),
                5 => assert_eq!(len, 4),
                6 => assert_eq!(len, 1),
                _ => unreachable!(),
            }
            if i == 0 || i == 2 {
                assert!(matches!(b.split_last(), Some((&0, head)) if !head.contains(&0)));
            }
        }
        o = payload + len;
        n += 1;
    }
    assert_eq!(n, total);
    assert!(seen.into_iter().all(|v| v));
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
fn furn_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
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
                    record_type: Some(FOURCC_FURN),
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
                assert_eq!(p.record_type, FOURCC_FURN);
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
                assert_eq!(&raw[h..h + 4], b"FURN");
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
                if p.internal_version != 131 {
                    assert_eq!(slot, 0);
                    if p.flags.ignored {
                        assert!(matches!(
                            info.version.payload,
                            TypedVersionPayload::Unavailable(
                                TypedVersionUnavailable::IgnoredVersion { .. }
                            )
                        ));
                    } else if p.flags.deleted || p.is_tombstone {
                        assert!(matches!(
                            info.version.payload,
                            TypedVersionPayload::Unavailable(
                                TypedVersionUnavailable::DeletedVersion { .. }
                            )
                        ));
                    } else {
                        assert!(matches!(
                            info.version.payload,
                            TypedVersionPayload::Unavailable(
                                TypedVersionUnavailable::UnsupportedInternalVersion {
                                    record_type: FOURCC_FURN,
                                    internal_version,
                                    supported_version: 131,
                                    supported_versions: [131],
                                    reason: "typed_inspection_verified_only_for_internal_version_131",
                                }
                            ) if internal_version == p.internal_version
                        ));
                        if p.is_winner {
                            let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                            assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                            assert_eq!(w.winner_flags.unwrap().raw, flags);
                            assert!(matches!(
                                w.payload,
                                TypedInspectionPayload::Unavailable(
                                    TypedInspectionUnavailable::UnsupportedInternalVersion {
                                        record_type: FOURCC_FURN,
                                        internal_version,
                                        supported_version: 131,
                                        supported_versions: [131],
                                        reason: "typed_inspection_verified_only_for_internal_version_131",
                                    }
                                ) if internal_version == p.internal_version
                            ));
                        }
                    }
                    if !repeated {
                        scan.legacy[slot] += 1;
                        *scan.legacy_versions.entry(p.internal_version).or_default() += 1;
                    }
                    continue;
                }
                assert!(!p.is_compressed);
                let TypedVersionPayload::FurnV131 {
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
                    (201..=2499).contains(decoded_body_bytes)
                        && (10..=27).contains(total_subrecords)
                );
                assert_eq!(
                    opaque_fields.len(),
                    (*total_opaque_fields).min(MAX_TYPED_OPAQUE_FIELDS)
                );
                assert_eq!(
                    *opaque_fields_truncated,
                    *total_opaque_fields > opaque_fields.len()
                );
                verify_raw(raw, p, fields, *total_subrecords, *total_opaque_fields);
                if !repeated {
                    scan.supported[slot] += 1;
                    if flags == 0 {
                        scan.zero_flags_v131 += 1;
                    }
                    oracle(slot, p, fields, *total_subrecords, scan);
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.winner_flags.unwrap().raw, flags);
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(
                        matches!(w.payload, TypedInspectionPayload::FurnV131 { fields: f, .. } if f == *fields)
                    );
                }
            }
            if row.version_count > 1 {
                let cmp = doc
                    .compare_typed_versions(
                        &rev,
                        &sel,
                        [VersionSelector::Index(0), VersionSelector::Index(1)],
                    )
                    .unwrap();
                assert!(
                    cmp.read_only
                        && !cmp.full_record_equality_claimed
                        && cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES
                );
                let both_v131 = cmp
                    .sides
                    .iter()
                    .all(|s| matches!(s.payload, TypedVersionPayload::FurnV131 { .. }));
                if both_v131 {
                    assert!(matches!(
                        cmp.outcome,
                        TypedVersionCompareOutcome::FurnV131(ref d) if !d.opaque_fields_compared
                    ));
                } else {
                    assert!(matches!(
                        cmp.outcome,
                        TypedVersionCompareOutcome::Unavailable(
                            TypedVersionCompareUnavailable::SideUnavailable { .. }
                        )
                    ));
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
fn installed_furn_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }
    assert_eq!(scan.supported, [410, 11, 29, 32, 3, 54, 56, 488]);
    assert_eq!(scan.legacy, [188, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(scan.zero_flags_v131, 64);
    assert_eq!(
        scan.legacy_versions,
        BTreeMap::from([
            (74, 1),
            (99, 1),
            (101, 1),
            (103, 1),
            (105, 1),
            (106, 7),
            (109, 6),
            (111, 5),
            (112, 6),
            (116, 1),
            (118, 28),
            (119, 2),
            (120, 3),
            (122, 1),
            (123, 1),
            (124, 4),
            (125, 7),
            (126, 32),
            (127, 7),
            (128, 8),
            (129, 59),
            (130, 6),
        ])
    );
    assert_eq!(scan.seen_oracles.len(), 6);
    assert_eq!(scan.physical.iter().map(HashSet::len).sum::<usize>(), 1271);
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
