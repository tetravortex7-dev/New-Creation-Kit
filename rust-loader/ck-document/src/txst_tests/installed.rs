use super::*;
use crate::test_sha256::sha256_hex;
use std::collections::HashSet;
#[path = "evidence.rs"]
mod evidence;
use evidence::{installed_fields, HEADER};
#[path = "../../../ck-fields/src/txst_legacy_evidence.rs"]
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
                if tag == b"TXST" {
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
fn txst_scan_counts_records_inside_groups() {
    let raw = [
        tes4(1, 1, &[]),
        group(
            b"TXST",
            &[record_ver(b"TXST", 0x810, 0, 131, &body(ORDERS[0], 12))],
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
        evidence::framing(&raw[header + 24..], header as u64).len(),
        8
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

fn single_txst(doc: &Document, max_candidates: usize) -> CatalogRow {
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_TXST)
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
fn sparse_txst_between_empty_catalog_pages() {
    let raw = [
        tes4(1, 3, &[]),
        group(b"STAT", &[record_ver(b"STAT", 0x80f, 0, 131, &[])]),
        group(
            b"TXST",
            &[record_ver(b"TXST", 0x810, 0, 131, &body(ORDERS[0], 12))],
        ),
        group(b"WEAP", &[record_ver(b"WEAP", 0x5000, 0, 131, &[])]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", raw, false)]);
    let rev = doc.revision();
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_TXST)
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
    let row = single_txst(&doc, 1);
    let winner = doc
        .inspect_typed_by_key(&rev, &row.namespace, row.local_id)
        .unwrap();
    assert!(matches!(
        winner.payload,
        TypedInspectionPayload::TxstV131 { .. }
    ));
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight verified single-link ESM copies"]
fn installed_txst_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut layouts = std::collections::BTreeMap::new();
    let mut legacy_counts = std::collections::BTreeMap::new();
    let mut union = HashSet::new();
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
            names.push(source.name.clone());
            namespaces.push(names);
            let ids = physical_identities(raw);
            let expected = [31, 1, 0, 37, 17, 1, 73, 1][slot];
            assert_eq!(ids.len(), expected + if slot == 0 { 351 } else { 0 });
            let v131 = ids
                .iter()
                .filter(|&&(_, h)| raw[h as usize + 20..h as usize + 22] == 131u16.to_le_bytes())
                .count();
            assert_eq!(v131, expected);
            for (index, id, seq, h, len, hash) in [
                (
                    0,
                    0x00247ABEu32,
                    7436,
                    0x926deusize,
                    117usize,
                    "51e81ffd340620f8899deae228af8a6ff8322746754ff508d802002e4673f835",
                ),
                (
                    0,
                    0x002402D0u32,
                    7437,
                    0x9276busize,
                    181usize,
                    "3b1a3f548e4a644a386c0c191d410d8e38c8a89a08aebd19a0eb1bb9c9323b79",
                ),
                (
                    0,
                    0x0010742Fu32,
                    7663,
                    0x9caf7usize,
                    279usize,
                    "c3ab4429865c211db62b3287f7fe48167aa587cbd019151062da7d936c6442be",
                ),
                (
                    6,
                    0x010383B0u32,
                    449,
                    0xc168usize,
                    62usize,
                    "93ac3c7826cfe5d9d3584fbba6e229405c28ab597aff908e8bbeee604a4e3453",
                ),
                (
                    7,
                    0x0101170Fu32,
                    630,
                    0x1049dusize,
                    222usize,
                    "a5fa6fddc502cf182e8e653e0861453be9f4f1289bce676dbe84d0166840c14e",
                ),
            ] {
                if slot != index {
                    continue;
                }
                assert!(ids.contains(&(seq, h as u64)));
                assert_eq!(&raw[h + 12..h + 16], &id.to_le_bytes());
                assert_eq!(&raw[h + 4..h + 8], &(len as u32).to_le_bytes());
                assert_eq!(&raw[h + 20..h + 22], &131u16.to_le_bytes());
                assert_eq!(sha256_hex(&raw[h + 24..h + 24 + len]), hash);
                if slot == 0 && h as u64 == HEADER {
                    installed_fields(&raw[h..h + 24 + len]);
                }
            }
            if slot == 0 {
                for &(version, id, seq, len, hash) in evidence::LEGACY_DIGESTS {
                    let (_, h) = ids.iter().find(|(s, _)| *s == seq).unwrap();
                    let h = *h as usize;
                    assert_eq!(&raw[h + 12..h + 16], &id.to_le_bytes());
                    assert_eq!(&raw[h + 20..h + 22], &version.to_le_bytes());
                    assert_eq!(&raw[h + 4..h + 8], &(len as u32).to_le_bytes());
                    assert_eq!(sha256_hex(&raw[h + 24..h + 24 + len]), hash);
                }
            }
            identities.push(ids);
        }
        let query = CatalogQuery::new()
            .with_record_type(FOURCC_TXST)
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
            assert!(identities[p.plugin_index].remove(&(p.record_seq, p.header_offset)));
            assert!(p
                .plugin_name
                .as_str()
                .eq_ignore_ascii_case(ESM[slots[p.plugin_index]]));
            assert_eq!(p.record_type, FOURCC_TXST);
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
            if p.internal_version != 131 {
                assert_eq!(p.plugin_index, 0);
                legacy_available += 1;
            } else {
                assert!((62..=378).contains(&p.payload_len));
            }
            assert_eq!(p.flags.raw, 0);
            assert!(!p.is_compressed);
            union.insert((slots[p.plugin_index], p.record_seq, p.header_offset));
            let expected = evidence::framing(
                &raw[h + 24..h + 24 + p.payload_len as usize],
                p.header_offset,
            );
            if slots.len() == 7 || slots[p.plugin_index] == 7 {
                let order = expected.iter().map(|f| f.0).collect::<Vec<_>>().join(" ");
                if p.internal_version == 131 {
                    *layouts.entry(order).or_insert(0usize) += 1;
                } else {
                    *legacy_counts
                        .entry((p.internal_version, order))
                        .or_insert(0usize) += 1;
                }
            }
            let (fields, total_subrecords, decoded_body_bytes) = match &info.version.payload {
                TypedVersionPayload::TxstV131 {
                    fields,
                    total_subrecords,
                    total_opaque_fields: 0,
                    decoded_body_bytes,
                    ..
                } if p.internal_version == 131 => (fields, total_subrecords, decoded_body_bytes),
                TypedVersionPayload::TxstLegacy {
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
                TypedInspectionPayload::TxstV131 { fields: w, .. } =>
                    p.internal_version == 131 && w == fields,
                TypedInspectionPayload::TxstLegacy { fields: w, .. } =>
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
                TypedVersionCompareOutcome::TxstV131(d) =>
                    p.internal_version == 131 && !d.any_known_field_different,
                TypedVersionCompareOutcome::TxstLegacy(d) =>
                    p.internal_version != 131 && !d.any_known_field_different,
                _ => false,
            });
            available += 1;
        }
        assert!(identities.iter().all(HashSet::is_empty));
        assert_eq!(
            (count, available, legacy_available),
            match slots.len() {
                1 => (382, 382, 351),
                7 => (511, 511, 351),
                2 => (383, 383, 351),
                _ => panic!(),
            }
        );
        assert!(!doc.is_dirty());
        doc.check_revision(&rev).unwrap();
    }
    for (order, count) in [
        ("EDID OBND TX00 TX01 TX07 DODT DNAM", 52),
        ("EDID OBND DODT DNAM MNAM", 49),
        ("EDID OBND TX00 TX01 DODT DNAM", 22),
        ("EDID OBND TX00 TX01 TX07 DNAM", 13),
        ("EDID OBND TX00 TX07 DODT DNAM", 7),
        ("EDID OBND TX00 TX01 TX03 TX07 DODT DNAM", 3),
        ("EDID OBND DNAM MNAM", 3),
        ("EDID OBND TX00 TX01 TX03 DODT DNAM", 2),
        ("EDID OBND TX00 TX01 TX04 DODT DNAM", 2),
        ("EDID OBND DNAM", 2),
        ("EDID OBND TX00 TX01 TX04 TX07 DODT DNAM", 1),
        ("EDID OBND TX00 TX01 TX04 TX02 TX07 DNAM", 1),
        ("EDID OBND TX00 DODT DNAM", 1),
        ("EDID OBND DODT DNAM", 1),
        ("EDID OBND TX00 TX01 TX05 TX07 DODT DNAM", 1),
        ("EDID OBND TX00 TX01 TX03 TX07 DNAM", 1),
    ] {
        assert_eq!(layouts.remove(order), Some(count));
    }
    assert!(layouts.is_empty());
    assert_eq!(union.len(), 512);
    assert_eq!(legacy_counts.len(), 43);
    for &(version, suffix, count) in legacy::MATRIX {
        assert_eq!(
            legacy_counts.remove(&(version, format!("EDID OBND {suffix}"))),
            Some(count)
        );
    }
    assert!(legacy_counts.is_empty());
}
