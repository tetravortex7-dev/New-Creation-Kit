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
    legacy: BTreeMap<u16, usize>,
    flags: BTreeMap<u16, BTreeMap<u32, usize>>,
    available: usize,
    blocked: usize,
    supported: [usize; 8],
    seen_oracles: HashSet<(usize, u32)>,
}

fn oracle(slot: usize, p: &TypedVersionProvenance, selected: [&[u8]; 4], scan: &mut Scan) {
    let (ver, seq, h, flags, len, obnd, data) = match (slot, p.raw_form_id) {
        (0, 0x249fe1) => (
            131u16,
            40081u64,
            0x100b7c9u64,
            0x300u32,
            125u64,
            "008000800080ff7fff7fff7f",
            0u8,
        ),
        (1, 0x1010a69) => (
            131,
            1796,
            0xb0a9c,
            0x10000,
            127,
            "f0fef1fe18000e010e011800",
            1,
        ),
        (3, 0x104dc91) => (
            131,
            3106,
            0x172fb5,
            0x10000,
            334,
            "9effddff000062003200b400",
            1,
        ),
        (5, 0x10053dc) => (131, 1022, 0x8a30f, 0, 274, "d5fff5ffa4ff2b0011008300", 1),
        (6, 0x1055a4d) => (131, 3974, 0x1c4858, 0, 162, "efffdfff97000d00e8ffa900", 1),
        (7, 0x100723e) => (
            131,
            20333,
            0x146fea0,
            0x6000000,
            341,
            "edffedff0000130013006100",
            1,
        ),
        (0, 0x23d900) => (130, 40098, 0x100c777, 0, 236, "000000000000000000000000", 1),
        (0, 0x21113d) => (
            128,
            40121,
            0x100e3c3,
            0x10200,
            149,
            "c3ffc3fffcff3d003d008d00",
            0,
        ),
        (0, 0x1e32c3) => (127, 40147, 0x10102a3, 0, 233, "aaff53ff0600aa0059004001", 1),
        (0, 0x1e2f2b) => (126, 40148, 0x10103a4, 0, 117, "dafee3feedff13011d01ed00", 1),
        (0, 0x1c989f) => (122, 40178, 0x1011cfe, 0, 213, "ceffcfff0000620031000100", 0),
        (0, 0x1ad3f2) => (
            129,
            40360,
            0x102434e,
            0x10000,
            155,
            "29fc69fe0300eb03b5010300",
            1,
        ),
        (0, 0x19401e) => (119, 40411, 0x102aeaa, 0, 125, "000000000000000000000000", 0),
        (0, 0xf9451) => (120, 40764, 0x104277e, 0, 184, "d6ffd1ff0000240020008500", 1),
        (0, 0xd51b2) => (
            99,
            40819,
            0x1045e98,
            0x10000,
            268,
            "71ff71ffefff8f008f009101",
            1,
        ),
        (0, 0x24855) => (
            109,
            40990,
            0x10528e9,
            0x2000000,
            146,
            "d9ffedff0000280015004400",
            1,
        ),
        _ => return,
    };
    assert!(scan.seen_oracles.insert((slot, p.raw_form_id)));
    assert_eq!(
        (
            p.internal_version,
            p.record_seq,
            p.header_offset,
            p.flags.raw,
            p.payload_len
        ),
        (ver, seq, h, flags, len)
    );
    assert_eq!(
        selected[1]
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>(),
        obnd
    );
    assert_eq!(selected[3], &[data]);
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
                if tag == b"MSTT" {
                    assert!(identities.insert((seq, h as u64)));
                }
                seq += 1;
                h += 24 + size;
            }
        }
    }
    identities
}

fn raw_fields<'a>(
    raw: &'a [u8],
    p: &TypedVersionProvenance,
    version_payload: &TypedVersionPayload,
) -> [&'a [u8]; 4] {
    let start = p.header_offset as usize + 24;
    let is_v131 = p.internal_version == 131;
    if is_v131 {
        assert!((99..=2108).contains(&p.payload_len));
    } else {
        assert!((95..=484).contains(&p.payload_len));
    }
    let body = &raw[start..start + p.payload_len as usize];
    let mut selected = [&[][..]; 4];
    let mut count = 0;
    let mut o = 0;
    let mut n = 0;
    let mut opaque = Vec::new();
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

        assert_ne!(tag, b"XXXX");
        let frame = TypedFieldFraming {
            tag: ck_format::FourCc(tag.try_into().unwrap()),
            offset: TypedFieldOffset::SourceFile((start + payload) as u64),
            data_len: len as u64,
            subrecord_index: n,
            extended_size: extended,
        };
        if let Some(i) = TAGS.iter().position(|t| t.as_slice() == tag) {
            assert_eq!(i, count);
            assert!(!extended);
            match i {
                0 => {
                    assert_eq!(n, 0);
                    if is_v131 {
                        assert!((7..=56).contains(&len));
                    } else {
                        assert!((8..=41).contains(&len));
                    }
                }
                1 => assert_eq!(len, 12),
                2 => {
                    if is_v131 {
                        assert!((14..=94).contains(&len));
                    } else {
                        assert!((17..=69).contains(&len));
                    }
                }
                3 => assert_eq!(len, 1),
                _ => unreachable!(),
            }
            if i == 0 || i == 2 {
                assert!(!bytes.strip_suffix(&[0]).unwrap().contains(&0));
            }
            selected[i] = bytes;
            count += 1;
            if let TypedVersionPayload::MsttV131 { fields, .. }
            | TypedVersionPayload::MsttLegacy { fields, .. } = version_payload
            {
                let parts = [
                    (fields.edid().framing, fields.edid().raw_bytes()),
                    (fields.obnd().framing, fields.obnd().raw_bytes()),
                    (fields.modl().framing, fields.modl().raw_bytes()),
                    (fields.data().framing, fields.data().raw_bytes()),
                ];
                assert_eq!(parts[i], (frame, bytes));
            }
        } else {
            opaque.push(frame);
        }
        o = payload + len;
        n += 1;
    }
    assert_eq!(count, 4);
    if let TypedVersionPayload::MsttV131 {
        total_subrecords,
        decoded_body_bytes,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    }
    | TypedVersionPayload::MsttLegacy {
        total_subrecords,
        decoded_body_bytes,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    } = version_payload
    {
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
    selected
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
fn mstt_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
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
fn mstt_independent_scan_matches_memory_catalog_and_override() {
    let payload = [
        sub(b"EDID", b"SyntheticModel01\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"MODL", b"Meshes\\SyntheticModelExample000.nif\0"),
        sub(b"MODT", &[0; 68]),
        sub(b"DATA", &[1]),
    ]
    .concat();
    let base = || {
        PluginInput::from_memory(
            ESM[0],
            [
                tes4(1, 4, &[]),
                group(
                    b"MSTT",
                    &[
                        record_ver(b"MSTT", 0x821, 0x300, 131, &payload),
                        record_ver(b"MSTT", 0x822, 0, 130, &payload),
                        record_ver(b"MSTT", 0x823, 0x2000000, 109, &payload),
                        record_ver(b"MSTT", 0x824, 0, 121, &[]),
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
            tes4(1, 3, &[b"Fallout4.esm\0"]),
            group(
                b"MSTT",
                &[
                    record_ver(b"MSTT", 0x821, 0x300, 131, &payload),
                    record_ver(b"MSTT", 0x822, 0, 131, &payload),
                    record_ver(b"MSTT", 0x01000825, 0, 131, &payload),
                ],
            ),
        ]
        .concat(),
        false,
    );
    let mut scan = Scan::default();
    assert_eq!(verify_session(&open_doc(vec![base()]), &[0], &mut scan), 3);
    let combined = open_doc(vec![base(), patch]);
    assert_eq!(verify_session(&combined, &[0, 3], &mut scan), 6);
    let rev = combined.revision();
    let sel = combined
        .resolve_selection_by_key(&rev, ESM[0], 0x822)
        .unwrap();
    let cmp = combined
        .compare_typed_versions(
            &rev,
            &sel,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(cmp.metadata_differences.internal_version);
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::MsttLegacy(ref d)
            if !d.any_known_field_different && !d.opaque_fields_compared
    ));
    assert_eq!(scan.legacy, BTreeMap::from([(109, 1), (130, 1)]));
    assert_eq!(
        scan.flags,
        BTreeMap::from([
            (109, BTreeMap::from([(0x2000000, 1)])),
            (130, BTreeMap::from([(0, 1)])),
            (131, BTreeMap::from([(0, 2), (0x300, 2)])),
        ])
    );
    assert_eq!(scan.available, 6);
    assert_eq!(scan.blocked, 0);
    assert_eq!(scan.supported, [1, 0, 0, 3, 0, 0, 0, 0]);
}

fn verify_session(doc: &Document, slots: &[usize], scan: &mut Scan) -> usize {
    let mut session_available = 0;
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
                    record_type: Some(FOURCC_MSTT),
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
                assert_eq!(p.record_type, FOURCC_MSTT);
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

                assert_eq!(&raw[h..h + 4], b"MSTT");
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
                let supported_ver = MSTT_SUPPORTED_INTERNAL_VERSIONS.contains(&version);
                if supported_ver {
                    assert!(!p.is_compressed);
                    let parts = raw_fields(raw, p, payload);
                    if version != 131 {
                        assert_eq!(slot, 0);
                    }
                    if !repeated {
                        if version == 131 {
                            scan.supported[slot] += 1;
                        } else {
                            *scan.legacy.entry(version).or_default() += 1;
                        }
                        *scan
                            .flags
                            .entry(version)
                            .or_default()
                            .entry(flags)
                            .or_default() += 1;
                        oracle(slot, p, parts, scan);
                    }
                }
                use TypedVersionPayload::Unavailable;
                use TypedVersionUnavailable as U;
                if info.scope == Scope::Blocked {
                    assert!(matches!(payload, Unavailable(U::Blocked { .. })));
                    if !repeated {
                        scan.blocked += 1;
                    }
                } else if flags & 0x1000 != 0 {
                    assert!(matches!(payload, Unavailable(U::IgnoredVersion { .. })));
                } else if flags & 0x20 != 0 || p.is_tombstone {
                    assert!(
                        matches!(payload, Unavailable(U::DeletedVersion { is_tombstone, .. }) if *is_tombstone == p.is_tombstone)
                    );
                } else if !supported_ver {
                    assert!(
                        matches!(payload, Unavailable(U::UnsupportedInternalVersion { record_type: FOURCC_MSTT, internal_version, supported_versions, reason: "mstt_internal_version_not_observed", .. }) if *internal_version == version && *supported_versions == MSTT_SUPPORTED_INTERNAL_VERSIONS)
                    );
                } else if version == 131 {
                    assert!(
                        matches!(payload, TypedVersionPayload::MsttV131 { .. }),
                        "{p:?}"
                    );
                    session_available += 1;
                    if !repeated {
                        scan.available += 1;
                    }
                } else {
                    assert!(
                        matches!(payload, TypedVersionPayload::MsttLegacy { .. }),
                        "{p:?}"
                    );
                    session_available += 1;
                    if !repeated {
                        scan.available += 1;
                    }
                }
                if idx == 0 || p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.scope, info.scope);
                    match w.scope {
                        Scope::Blocked => assert!(matches!(
                            w.payload,
                            TypedInspectionPayload::Unavailable(
                                TypedInspectionUnavailable::Blocked { .. }
                            )
                        )),
                        Scope::Inactive => assert!(
                            matches!(w.payload, TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive { winner, .. }) if winner == info.winner)
                        ),
                        _ if p.is_winner => {
                            assert_eq!(w.winner_flags.unwrap().raw, flags);
                            assert_eq!(w.winner_version, Some(p.handle));
                            assert_eq!(w.winner_header_offset, Some(p.header_offset));
                            match payload {
                                TypedVersionPayload::MsttV131 { fields, .. } => assert!(
                                    matches!(w.payload, TypedInspectionPayload::MsttV131 { fields: f, .. } if f == *fields)
                                ),
                                TypedVersionPayload::MsttLegacy { fields, .. } => assert!(
                                    matches!(w.payload, TypedInspectionPayload::MsttLegacy { fields: f, .. } if f == *fields)
                                ),
                                _ => assert!(
                                    matches!(w.payload, TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion { internal_version, .. }) if internal_version == version)
                                ),
                            }
                        }
                        _ => {}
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

                if info.scope == Scope::Blocked {
                    assert!(matches!(
                        cmp.outcome,
                        TypedVersionCompareOutcome::Unavailable(
                            TypedVersionCompareUnavailable::Blocked { .. }
                        )
                    ));
                } else if matches!(payload, Unavailable(_)) {
                    assert!(matches!(
                        cmp.outcome,
                        TypedVersionCompareOutcome::Unavailable(
                            TypedVersionCompareUnavailable::SideUnavailable {
                                left_available: false,
                                right_available: false,
                                ..
                            }
                        )
                    ));
                } else if version == 131 {
                    assert!(
                        matches!(cmp.outcome, TypedVersionCompareOutcome::MsttV131(ref d) if !d.opaque_fields_compared && !d.any_known_field_different)
                    );
                } else {
                    assert!(
                        matches!(cmp.outcome, TypedVersionCompareOutcome::MsttLegacy(ref d) if !d.opaque_fields_compared && !d.any_known_field_different)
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
    session_available
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight independent single-link ESM copies"]
fn installed_mstt_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for (slots, expected) in [
        (&[0][..], 961),
        (&[0, 1, 2, 3, 4, 5, 6], 1106),
        (&[0, 7], 1171),
    ] {
        assert_eq!(session(&root, slots, &mut scan), expected);
    }

    assert_eq!(scan.supported, [764, 22, 0, 53, 0, 1, 69, 210]);
    assert_eq!(scan.seen_oracles.len(), 16);
    assert_eq!(
        scan.legacy,
        BTreeMap::from([
            (99, 36),
            (109, 1),
            (119, 2),
            (120, 1),
            (122, 32),
            (126, 86),
            (127, 17),
            (128, 8),
            (129, 2),
            (130, 12),
        ])
    );
    assert_eq!(
        scan.flags,
        BTreeMap::from([
            (99, BTreeMap::from([(0, 15), (0x10000, 20), (0x6000000, 1)])),
            (109, BTreeMap::from([(0x2000000, 1)])),
            (119, BTreeMap::from([(0, 2)])),
            (120, BTreeMap::from([(0, 1)])),
            (122, BTreeMap::from([(0, 24), (0x10000, 8)])),
            (
                126,
                BTreeMap::from([
                    (0, 33),
                    (0x200, 1),
                    (0x10000, 41),
                    (0x10200, 7),
                    (0x4000000, 2),
                    (0x4010000, 2),
                ])
            ),
            (
                127,
                BTreeMap::from([(0, 8), (0x10000, 4), (0x10200, 4), (0x90000, 1)])
            ),
            (128, BTreeMap::from([(0, 1), (0x10000, 6), (0x10200, 1)])),
            (129, BTreeMap::from([(0x10000, 2)])),
            (130, BTreeMap::from([(0, 8), (0x10000, 3), (0x4010000, 1)])),
            (
                131,
                BTreeMap::from([
                    (0, 773),
                    (0x100, 3),
                    (0x200, 8),
                    (0x300, 2),
                    (0x800, 1),
                    (0x10000, 144),
                    (0x10200, 9),
                    (0x90000, 1),
                    (0x2000000, 10),
                    (0x4000000, 30),
                    (0x4010000, 10),
                    (0x6000000, 29),
                    (0x6010000, 4),
                    (0x8000000, 30),
                    (0x8002100, 2),
                    (0xa000000, 63),
                ])
            ),
        ])
    );
    assert_eq!(scan.legacy.values().sum::<usize>(), 197);
    assert_eq!(scan.flags[&131].values().sum::<usize>(), 1119);
    assert_eq!(
        scan.flags
            .iter()
            .filter(|(&v, _)| v != 131)
            .map(|(_, m)| m.values().sum::<usize>())
            .sum::<usize>(),
        197
    );
    assert_eq!(scan.available, 1316);
    assert_eq!(scan.blocked, 0);
    println!(
        "MSTT available={} v131=1119 legacy=197 blocked={}",
        scan.available, scan.blocked
    );
    assert_eq!(scan.physical.iter().map(HashSet::len).sum::<usize>(), 1316);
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
