use super::*;
use crate::test_sha256::sha256_hex;
use std::collections::HashSet;
#[path = "evidence.rs"]
mod evidence;
use evidence::{installed_fields, HEADER, LEGACY_ANCHORS};
#[path = "../../../ck-fields/src/soun_legacy_evidence.rs"]
pub(super) mod legacy;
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
                if tag == b"SOUN" {
                    assert!(identities.insert((seq, h as u64)));
                }
                seq += 1;
                h += 24 + size;
            }
        }
    }
    identities
}

#[test]
fn soun_scan_counts_records_inside_groups() {
    let raw = [
        tes4(1, 1, &[]),
        group(
            b"SOUN",
            &[record_ver(b"SOUN", 0x810, 0, 131, &body(ORDERS[0], 12))],
        ),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory(
        "Base.esm",
        raw.clone(),
        false,
    )]);
    let win = doc
        .inspect_typed_by_key(&doc.revision(), "Base.esm", 0x810)
        .unwrap();
    let header = tes4(1, 1, &[]).len() + 24;
    assert_eq!(raw_masters(&raw), Vec::<String>::new());
    assert_eq!(
        evidence::framing(&raw[header + 24..], header as u64, 131).len(),
        3
    );
    assert_eq!(win.winner_record_seq, Some(1));
    assert_eq!(
        win.winner_header_offset,
        Some(tes4(1, 1, &[]).len() as u64 + 24)
    );
    assert_eq!(
        physical_identities(&raw),
        HashSet::from([(1, tes4(1, 1, &[]).len() as u64 + 24)])
    );
}

fn single_soun(doc: &Document, max_candidates: usize) -> CatalogRow {
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_SOUN)
        .with_max_candidates(max_candidates);
    let (mut rows, _, _) = crate::catalog_tests::collect_all_pages(doc, &query);
    assert_eq!(rows.len(), 1);
    let row = rows.pop().unwrap();
    assert_ne!(row.scope, Scope::Blocked);
    assert_ne!(row.scope, Scope::Inactive);
    assert_eq!((row.local_id, row.version_count), (0x810, 1));
    row
}

#[test]
fn sparse_soun_between_empty_catalog_pages() {
    let raw = [
        tes4(1, 3, &[]),
        group(b"STAT", &[record_ver(b"STAT", 0x80f, 0, 131, &[])]),
        group(
            b"SOUN",
            &[record_ver(b"SOUN", 0x810, 0, 131, &body(ORDERS[0], 12))],
        ),
        group(b"WEAP", &[record_ver(b"WEAP", 0x5000, 0, 131, &[])]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", raw, false)]);
    let rev = doc.revision();
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_SOUN)
        .with_max_candidates(1);
    let first = doc.catalog_page(&rev, &query, None).unwrap();
    assert!(first.rows.is_empty());
    assert_eq!(first.next_cursor.as_ref().unwrap().next_position(), 1);
    let middle = doc
        .catalog_page(&rev, &query, first.next_cursor.as_ref())
        .unwrap();
    assert_eq!(middle.rows.len(), 1);
    assert_eq!(middle.next_cursor.as_ref().unwrap().next_position(), 2);
    let last = doc
        .catalog_page(&rev, &query, middle.next_cursor.as_ref())
        .unwrap();
    assert!(last.rows.is_empty() && last.exhausted && last.next_cursor.is_none());
    assert_eq!(last.cumulative_returned, 1);
    let row = single_soun(&doc, 1);
    let winner = doc
        .inspect_typed_by_key(&rev, &row.namespace, row.local_id)
        .unwrap();
    assert!(matches!(
        winner.payload,
        TypedInspectionPayload::SounV131 { .. }
    ));
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight verified single-link ESM copies"]
fn installed_soun_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut layouts = std::collections::BTreeMap::new();
    let mut legacy_counts = std::collections::BTreeMap::new();
    let mut union = HashSet::new();
    let mut v131_union = HashSet::new();
    let mut legacy_union = HashSet::new();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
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
        assert_eq!(pinned.len(), slots.len());

        let mut identities = Vec::new();
        let mut namespaces = Vec::new();
        for (source, &slot) in pinned.iter().zip(slots) {
            assert!(source.name.eq_ignore_ascii_case(ESM[slot]));
            let raw = source.source.as_slice();
            let mut names = raw_masters(raw);
            if slot == 0 {
                assert!(names.is_empty());
            } else {
                assert_eq!(names, ["Fallout4.esm"]);
            }
            names.push(source.name.clone());
            namespaces.push(names);
            let ids = physical_identities(raw);
            let expected = [4, 17, 6, 26, 0, 0, 69, 1][slot];
            assert_eq!(ids.len(), expected + if slot == 0 { 217 } else { 0 });
            let v131 = ids
                .iter()
                .filter(|&&(_, h)| raw[h as usize + 20..h as usize + 22] == 131u16.to_le_bytes())
                .count();
            assert_eq!(v131, expected);
            for (index, id, seq, h, len, hash, offsets) in [
                (
                    0,
                    0x00248d37u32,
                    10343u64,
                    2665738usize,
                    66usize,
                    "4b54119e10be620ab8a884fd54d6b794fb58bda28d818805c41cf4061274ea17",
                    &[(6usize, 32usize), (44, 12), (62, 4)][..],
                ),
                (
                    0,
                    0x0022bec0,
                    10375,
                    2668846,
                    90,
                    "94bb6bcd389c90d375495b9710c566ea9fe41e6aa064852549f80ae19bb25ed0",
                    &[(6, 41), (53, 12), (71, 4), (81, 9)],
                ),
                (
                    1,
                    0x01011072,
                    307,
                    152555,
                    62,
                    "d311968ea2274406023658acead236d6a70ecdab62ca45fe8f6df9d8592de0c3",
                    &[(6, 28), (40, 12), (58, 4)],
                ),
                (
                    1,
                    0x0100d319,
                    313,
                    153164,
                    85,
                    "9696bb93881b0829f5e9e2b11e3bb1c69ac4d98d36aecb00c07eead48349e612",
                    &[(6, 36), (48, 12), (66, 4), (76, 9)],
                ),
                (
                    6,
                    0x01056cb1,
                    912,
                    402475,
                    93,
                    "ba45091539f5f124c38d994ed33a2acb4d5f2c131158df72cb8415c9ed616b68",
                    &[(6, 44), (56, 12), (74, 4), (84, 9)],
                ),
                (
                    7,
                    0x01004b9c,
                    988,
                    236284,
                    62,
                    "7d7aa933e4410fa12e2b7959fadfc34fb8a31363b470fc747c28ccd7469a668b",
                    &[(6, 28), (40, 12), (58, 4)],
                ),
            ] {
                if slot != index {
                    continue;
                }
                assert!(ids.contains(&(seq, h as u64)));
                let spans = evidence::framing(&raw[h + 24..h + 24 + len], h as u64, 131)
                    .into_iter()
                    .map(|(_, o, b)| ((o as usize) - h - 24, b.len()))
                    .collect::<Vec<_>>();
                assert_eq!(spans, offsets);
                assert_eq!(&raw[h + 12..h + 16], &id.to_le_bytes());
                assert_eq!(&raw[h + 4..h + 8], &(len as u32).to_le_bytes());
                assert_eq!(&raw[h + 20..h + 22], &131u16.to_le_bytes());
                assert_eq!(sha256_hex(&raw[h + 24..h + 24 + len]), hash);
                if slot == 0 && h as u64 == HEADER {
                    installed_fields(&raw[h..h + 24 + len]);
                }
            }
            if slot == 0 {
                for &(version, id, seq, header_off, len, hash, offsets) in LEGACY_ANCHORS {
                    assert!(ids.contains(&(seq, header_off)));
                    let h = header_off as usize;
                    assert_eq!(&raw[h..h + 4], b"SOUN");
                    assert_eq!(&raw[h + 4..h + 8], &(len as u32).to_le_bytes());
                    assert_eq!(&raw[h + 8..h + 12], &[0; 4]);
                    assert_eq!(&raw[h + 12..h + 16], &id.to_le_bytes());
                    assert_eq!(&raw[h + 20..h + 22], &version.to_le_bytes());
                    assert_eq!(sha256_hex(&raw[h + 24..h + 24 + len]), hash);
                    let spans = evidence::framing(&raw[h + 24..h + 24 + len], header_off, version)
                        .into_iter()
                        .map(|(_, o, b)| ((o as usize) - h - 24, b.len()))
                        .collect::<Vec<_>>();
                    assert_eq!(spans, offsets);
                }
            }
            identities.push(ids);
        }
        let query = CatalogQuery::new()
            .with_record_type(FOURCC_SOUN)
            .with_page_size(16);
        let (rows, pages, _) = crate::catalog_tests::collect_all_pages(&doc, &query);
        assert!(pages > 1);
        let count = rows.len();
        let mut available = 0;
        let mut legacy_available = 0;
        for row in rows {
            assert_eq!(row.version_count, 1);
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
            let v = VersionSelector::Index(0);
            let info = doc.inspect_typed_version(&rev, &sel, v).unwrap();
            let p = &info.version.provenance;
            let identity = (slots[p.plugin_index], p.record_seq, p.header_offset);
            let first_seen = union.insert(identity);
            if p.internal_version == 131 {
                v131_union.insert(identity);
            } else {
                assert_eq!(p.plugin_index, 0);
                legacy_union.insert(identity);
                legacy_available += 1;
            }
            assert!(identities[p.plugin_index].remove(&(p.record_seq, p.header_offset)));
            assert!(p
                .plugin_name
                .as_str()
                .eq_ignore_ascii_case(ESM[slots[p.plugin_index]]));
            assert_eq!(p.record_type, FOURCC_SOUN);
            assert_eq!(p.version_index, 0);
            assert_eq!(row.local_id, p.raw_form_id & 0xffffff);
            assert!(row
                .namespace
                .as_str()
                .eq_ignore_ascii_case(&namespaces[p.plugin_index][(p.raw_form_id >> 24) as usize]));
            assert!(p.is_winner && win.read_only && info.read_only);
            assert_eq!(win.winner_version, Some(p.handle));
            let h = p.header_offset as usize;
            let raw = pinned[p.plugin_index].source.as_slice();
            assert_eq!(&raw[h + 4..h + 8], &(p.payload_len as u32).to_le_bytes());
            assert_eq!(&raw[h + 8..h + 12], &p.flags.raw.to_le_bytes());
            assert_eq!(&raw[h + 12..h + 16], &p.raw_form_id.to_le_bytes());
            assert_eq!(&raw[h + 20..h + 22], &p.internal_version.to_le_bytes());
            let cmp = doc.compare_typed_versions(&rev, &sel, [v, v]).unwrap();
            assert!(cmp.read_only && !cmp.full_record_equality_claimed);
            for side in cmp.sides {
                assert_eq!(side, info.version);
            }
            assert_eq!(p.flags.raw, 0);
            assert!(!p.is_compressed);
            let expected = evidence::framing(
                &raw[h + 24..h + 24 + p.payload_len as usize],
                p.header_offset,
                p.internal_version,
            );
            if first_seen {
                if p.internal_version == 131 {
                    let order = expected.iter().map(|f| f.0).collect::<Vec<_>>().join(" ");
                    *layouts.entry(order).or_insert(0usize) += 1;
                } else {
                    let rept = expected
                        .iter()
                        .find(|f| f.0 == "REPT")
                        .map(|f| f.2.len() as u64);
                    *legacy_counts
                        .entry((p.internal_version, rept))
                        .or_insert(0usize) += 1;
                }
            }
            let (fields, total_subrecords, decoded_body_bytes) = match &info.version.payload {
                TypedVersionPayload::SounV131 {
                    fields,
                    total_subrecords,
                    total_opaque_fields: 0,
                    decoded_body_bytes,
                    ..
                } if p.internal_version == 131 => (fields, total_subrecords, decoded_body_bytes),
                TypedVersionPayload::SounLegacy {
                    fields,
                    total_subrecords,
                    total_opaque_fields: 0,
                    decoded_body_bytes,
                    ..
                } if p.internal_version != 131 => (fields, total_subrecords, decoded_body_bytes),
                _ => panic!(),
            };
            assert_eq!(*decoded_body_bytes, p.payload_len);
            assert_eq!(*total_subrecords, expected.len());
            assert_eq!(fields.raw_fields().len(), expected.len());
            assert!(match &win.payload {
                TypedInspectionPayload::SounV131 { fields: w, .. } =>
                    p.internal_version == 131 && w == fields,
                TypedInspectionPayload::SounLegacy { fields: w, .. } =>
                    p.internal_version != 131 && w == fields,
                _ => false,
            });
            for (i, ((f, b), (tag, offset, bytes))) in fields.raw_fields().zip(expected).enumerate()
            {
                assert_eq!(f.tag.0, tag.as_bytes());
                assert_eq!(f.subrecord_index, i);
                assert_eq!(f.offset, TypedFieldOffset::SourceFile(offset));
                assert_eq!(f.data_len, bytes.len() as u64);
                assert!(!f.extended_size && b == bytes);
            }
            assert!(match cmp.outcome {
                TypedVersionCompareOutcome::SounV131(d) =>
                    p.internal_version == 131 && !d.any_known_field_different,
                TypedVersionCompareOutcome::SounLegacy(d) =>
                    p.internal_version != 131 && !d.any_known_field_different,
                _ => false,
            });
            available += 1;
        }
        assert!(identities.iter().all(HashSet::is_empty));
        assert_eq!(
            (count, available, legacy_available),
            match slots.len() {
                1 => (221, 221, 217),
                7 => (339, 339, 217),
                2 => (222, 222, 217),
                _ => panic!(),
            }
        );
        assert!(!doc.is_dirty());
        doc.check_revision(&rev).unwrap();
    }
    for (order, count) in [("EDID OBND SDSC", 94), ("EDID OBND SDSC REPT", 29)] {
        assert_eq!(layouts.remove(order), Some(count));
    }
    assert!(layouts.is_empty());
    assert_eq!(legacy_counts.len(), 34);
    for &(version, rept, count) in legacy::MATRIX {
        assert_eq!(legacy_counts.remove(&(version, rept)), Some(count));
    }
    assert!(legacy_counts.is_empty());
    assert_eq!(
        (union.len(), v131_union.len(), legacy_union.len()),
        (340, 123, 217)
    );
}
