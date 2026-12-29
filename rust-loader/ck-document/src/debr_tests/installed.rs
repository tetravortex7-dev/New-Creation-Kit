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

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        write!(out, "{word:08x}").unwrap();
    }
    out
}

#[derive(Default)]
struct Scan {
    physical: [HashSet<(u64, u64)>; 8],
    all_keys: HashSet<(String, u32)>,
    flags: BTreeMap<u32, usize>,
    keys: HashSet<(String, u32)>,
    pairs: usize,
    supported: [usize; 8],
    seen_oracles: HashSet<u32>,
}

fn oracle(
    slot: usize,
    raw: &[u8],
    p: &TypedVersionProvenance,
    f: &DebrV131Fields,
    scan: &mut Scan,
) {
    if slot != 0 {
        return;
    }
    let (seq, h, body_len, edid_len, pair_count, data_w, modt_w, body_sha) = match p.raw_form_id {
        0x000C1C14 => (
            1514238,
            0x1352B20F,
            861,
            15,
            7,
            DEBR_DATA_LEN_40,
            DEBR_MODT_LEN_68,
            "25dc66dedc80b23fce4e1338fbbe56a4b3dac5a9354b4a4d545832d87423b8c0",
        ),
        0x000C1C13 => (
            1514239,
            0x1352B584,
            623,
            17,
            5,
            DEBR_DATA_LEN_40,
            DEBR_MODT_LEN_68,
            "f4ef8bb646e06b3bcb3af33f4599d99bfe40f4674555565b6f65de9b6b1a6366",
        ),
        0x000C1C12 => (
            1514240,
            0x1352B80B,
            1338,
            12,
            11,
            DEBR_DATA_LEN_40,
            DEBR_MODT_LEN_68,
            "aff4350dca8a008c9174bee750763dc878b62f3964478166513fa2d30ed19401",
        ),
        0x0003E252 => (
            1514241,
            0x1352BD5D,
            526,
            20,
            4,
            DEBR_DATA_LEN_33,
            DEBR_MODT_LEN_80,
            "2ff6888ff16f3162ef7108f1996a35bd97a24d88841fe88f3b9d4180bffa504c",
        ),
        0x0003E24C => (
            1514242,
            0x1352BF83,
            522,
            16,
            4,
            DEBR_DATA_LEN_33,
            DEBR_MODT_LEN_80,
            "09bc912d29c7bbe304343b33fa9f2e498bed16625dc8ac2bdb6086ec21cbb6f1",
        ),
        _ => return,
    };
    assert!(scan.seen_oracles.insert(p.raw_form_id));
    assert_eq!(
        (
            p.internal_version,
            p.record_seq,
            p.header_offset,
            p.payload_len,
            p.flags.raw
        ),
        (131, seq, h, body_len, 0)
    );
    assert_eq!(
        f.edid().framing.offset,
        TypedFieldOffset::SourceFile(h + 24 + 6)
    );
    assert_eq!(f.edid().raw_bytes().len(), edid_len);
    assert_eq!(f.pairs().len(), pair_count);
    for pair in f.pairs() {
        assert_eq!(pair.data.raw_bytes().len(), data_w);
        assert_eq!(pair.modt.raw_bytes().len(), modt_w);
    }
    let start = h as usize + 24;
    assert_eq!(sha256_hex(&raw[start..start + body_len as usize]), body_sha);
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
                if tag == b"DEBR" {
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
    let TypedVersionPayload::DebrV131 {
        fields: f,
        total_subrecords,
        decoded_body_bytes,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
    } = payload
    else {
        panic!()
    };
    let start = p.header_offset as usize + 24;
    let body = &raw[start..start + p.payload_len as usize];
    let mut selected = vec![(f.edid().framing, f.edid().raw_bytes())];
    for pair in f.pairs() {
        selected.push((pair.data.framing, pair.data.raw_bytes()));
        selected.push((pair.modt.framing, pair.modt.raw_bytes()));
    }
    let mut opaque = Vec::new();
    let (mut o, mut n, mut i) = (0, 0, 0);
    let mut pending_data_len: Option<usize> = None;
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
        if let Some(dlen) = pending_data_len.take() {
            assert_eq!(tag, b"MODT");
            assert_eq!(
                len,
                if dlen == DEBR_DATA_LEN_40 {
                    DEBR_MODT_LEN_68
                } else {
                    DEBR_MODT_LEN_80
                }
            );
            assert_eq!(selected[i], (frame, b));
            i += 1;
        } else {
            match tag {
                b"EDID" => {
                    assert_eq!(i, 0);
                    assert_eq!(n, 0);
                    assert!(!b.strip_suffix(&[0]).unwrap().contains(&0));
                    assert_eq!(selected[i], (frame, b));
                    i += 1;
                }
                b"DATA" => {
                    assert!(i >= 1);
                    assert!(matches!(len, DEBR_DATA_LEN_33 | DEBR_DATA_LEN_40));
                    pending_data_len = Some(len);
                    assert_eq!(selected[i], (frame, b));
                    i += 1;
                }
                b"MODT" => panic!(),
                _ => opaque.push(frame),
            }
        }
        o += len;
        n += 1;
    }
    assert!(pending_data_len.is_none());
    assert!(i >= 3);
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
fn debr_raw_masters_preserve_slot_order_and_stop_at_tes4_end() {
    let mut file = tes4(1, 0, &[b"Z.esm\0", b"A.esm\0"]);
    file.extend(sub(b"MAST", b"Outside.esm\0"));
    assert_eq!(raw_masters(&file), ["Z.esm", "A.esm"]);
}

#[test]
fn debr_sha256_matches_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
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
fn debr_independent_scan_matches_memory_catalog_and_override() {
    let p1 = [sub(b"EDID", b"DebrisBase01\0"), pair_40_68(1, 2)].concat();
    let p2 = [sub(b"EDID", b"DebrisBase02\0"), pair_33_80(3, 4)].concat();
    let base = || {
        PluginInput::from_memory(
            ESM[0],
            [
                tes4(1, 2, &[]),
                group(
                    b"DEBR",
                    &[
                        record_ver(b"DEBR", 0x821, 0, 131, &p1),
                        record_ver(b"DEBR", 0x822, 0, 131, &p2),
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
                b"DEBR",
                &[
                    record_ver(b"DEBR", 0x821, 0, 131, &p2),
                    record_ver(b"DEBR", 0x1000823, 0, 131, &p1),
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
    assert_eq!((scan.keys.len(), scan.pairs), (3, 4));
    assert_eq!(scan.flags, BTreeMap::from([(0, 4)]));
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
                    record_type: Some(FOURCC_DEBR),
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
                assert_eq!(p.record_type, FOURCC_DEBR);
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
                assert_eq!(flags, 0);
                assert_eq!(&raw[h..h + 4], b"DEBR");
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
                assert_eq!(version, 131);
                assert!(!p.is_compressed);
                assert_ne!(row.scope, Scope::Inactive);
                assert!(info.winner.active_version().is_some());
                let payload = &info.version.payload;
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
                let TypedVersionPayload::DebrV131 { fields, .. } = payload else {
                    panic!()
                };
                if !repeated {
                    scan.keys.insert(key);
                    scan.supported[slot] += 1;
                    scan.pairs += fields.pairs().len();
                    *scan.flags.entry(flags).or_default() += 1;
                    oracle(slot, raw, p, fields, scan);
                }
                if p.is_winner {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(w.scope, info.scope);
                    assert_eq!(w.winner_flags.unwrap().raw, flags);
                    assert_eq!(w.winner_version, Some(p.handle));
                    assert_eq!(w.winner_header_offset, Some(p.header_offset));
                    assert!(matches!(
                        w.payload,
                        TypedInspectionPayload::DebrV131 { fields: ref f, .. } if f == fields
                    ));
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
                assert!(matches!(
                    cmp.outcome,
                    TypedVersionCompareOutcome::DebrV131(ref d)
                        if !d.opaque_fields_compared
                            && !d.any_known_field_different
                            && d.fields.edid == TypedFieldDifference::Same
                            && d.fields.pairs == TypedFieldDifference::Same
                ));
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
fn installed_debr_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for (slots, expected) in [(&[0][..], 5), (&[0, 1, 2, 3, 4, 5, 6], 5), (&[0, 7], 5)] {
        assert_eq!(session(&root, slots, &mut scan), expected);
    }
    assert_eq!(scan.supported, [5, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(scan.flags, BTreeMap::from([(0, 5)]));
    assert_eq!(scan.seen_oracles.len(), 5);
    let physical = scan.physical.iter().map(HashSet::len).sum::<usize>();
    assert_eq!(physical, 5);
    assert_eq!(scan.all_keys.len(), 5);
    assert_eq!(scan.keys.len(), 5);
    assert_eq!(scan.pairs, 31);
    let expected_keys: HashSet<(String, u32)> = [
        ("fallout4.esm".to_owned(), 0x000C1C14),
        ("fallout4.esm".to_owned(), 0x000C1C13),
        ("fallout4.esm".to_owned(), 0x000C1C12),
        ("fallout4.esm".to_owned(), 0x0003E252),
        ("fallout4.esm".to_owned(), 0x0003E24C),
    ]
    .into_iter()
    .collect();
    assert_eq!(scan.keys, expected_keys);
}
