#[path = "../../../ck-fields/src/addn_legacy_evidence.rs"]
mod legacy_evidence;
use super::*;
use crate::test_sha256::sha256_hex;
use std::collections::HashSet;
#[path = "evidence.rs"]
mod evidence;
use evidence::{installed_fields, HEADER};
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
                if tag == b"ADDN" {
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
fn addn_scan_counts_records_inside_groups() {
    let raw = [
        tes4(1, 1, &[]),
        group(
            b"ADDN",
            &[record_ver(b"ADDN", 0x810, 0, 131, &body(ORDERS[0], 12))],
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
        5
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

fn single_addn(doc: &Document, max_candidates: usize) -> CatalogRow {
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_ADDN)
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
fn sparse_addn_between_empty_catalog_pages() {
    let raw = [
        tes4(1, 3, &[]),
        group(b"STAT", &[record_ver(b"STAT", 0x80f, 0, 131, &[])]),
        group(
            b"ADDN",
            &[record_ver(b"ADDN", 0x810, 0, 131, &body(ORDERS[0], 12))],
        ),
        group(b"WEAP", &[record_ver(b"WEAP", 0x5000, 0, 131, &[])]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", raw, false)]);
    let rev = doc.revision();
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_ADDN)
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
    let row = single_addn(&doc, 1);
    let winner = doc
        .inspect_typed_by_key(&rev, &row.namespace, row.local_id)
        .unwrap();
    assert!(matches!(
        winner.payload,
        TypedInspectionPayload::AddnV131 { .. }
    ));
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight verified single-link ESM copies"]
fn installed_addn_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut layouts = std::collections::BTreeMap::new();
    let mut all_keys = HashSet::new();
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
            let expected = [29, 10, 29, 25, 16, 2, 32, 7][slot];
            assert_eq!(ids.len(), expected + if slot == 0 { 226 } else { 0 });
            let v131 = ids
                .iter()
                .filter(|&&(_, h)| raw[h as usize + 20..h as usize + 22] == 131u16.to_le_bytes())
                .count();
            assert_eq!(v131, expected);
            for (index, id, h, len, hash) in [
                (
                    0,
                    0x0024a1c7u32,
                    0x13603425usize,
                    138usize,
                    "c885177634d5ddbfab5551e19f5e9e4f0c5e391157e12ed1c27f7c5e583ac15b",
                ),
                (
                    3,
                    0x01056a1d,
                    0x468ac81,
                    77,
                    "82d51655b5375e57a61cbe7312abb88e19cefca03132e435963a7b836bde9729",
                ),
                (
                    7,
                    0x0101575c,
                    0x17ab7f5,
                    92,
                    "1317406533cae480a22b6e29f4e129702264931eb60edb6e707ad89cb7dc8621",
                ),
            ] {
                if slot != index {
                    continue;
                }
                assert!(ids.iter().any(|&(_, offset)| offset == h as u64));
                assert_eq!(&raw[h + 12..h + 16], &id.to_le_bytes());
                assert_eq!(&raw[h + 4..h + 8], &(len as u32).to_le_bytes());
                assert_eq!(&raw[h + 20..h + 22], &131u16.to_le_bytes());
                assert_eq!(sha256_hex(&raw[h + 24..h + 24 + len]), hash);
                if slot == 0 && h as u64 == HEADER {
                    installed_fields(&raw[h..h + 24 + len]);
                }
            }
            if slot == 0 {
                for (ver, seq, offset, id, len, sha) in evidence::LEGACY_ANCHORS {
                    let h = offset as usize;
                    assert!(ids.contains(&(seq, offset)));
                    assert_eq!(&raw[h..h + 4], b"ADDN");
                    assert_eq!(&raw[h + 4..h + 8], &(len as u32).to_le_bytes());
                    assert_eq!(&raw[h + 12..h + 16], &id.to_le_bytes());
                    assert_eq!(&raw[h + 20..h + 22], &ver.to_le_bytes());
                    assert_eq!(sha256_hex(&raw[h + 24..h + 24 + len]), sha);
                }
            }
            identities.push(ids);
        }
        let query = CatalogQuery::new()
            .with_record_type(FOURCC_ADDN)
            .with_page_size(16);
        let (rows, pages, _) = crate::catalog_tests::collect_all_pages(&doc, &query);
        assert!(pages > 1);
        let count = rows.len();
        let mut available = 0;
        let mut matrix = std::collections::BTreeMap::new();
        let mut legacy = std::collections::BTreeMap::new();
        let mut keys = HashSet::new();
        for row in rows {
            let key = (row.namespace.as_str().to_ascii_lowercase(), row.local_id);
            assert!(keys.insert(key.clone()));
            let first_seen = all_keys.insert(key);
            assert_eq!(row.form_type, FormTypeSummary::Uniform(FOURCC_ADDN));
            assert!(!matches!(row.scope, Scope::Inactive | Scope::Blocked));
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
            assert_eq!(p.record_type, FOURCC_ADDN);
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
                *legacy.entry(p.internal_version).or_insert(0usize) += 1;
            }
            assert_eq!(p.flags.raw, 0);
            assert!(!p.is_compressed);
            let expected = evidence::framing_version(
                &raw[h + 24..h + 24 + p.payload_len as usize],
                p.header_offset,
                p.internal_version,
            );
            if p.internal_version != 131 {
                let order = expected.iter().map(|f| f.0).collect::<Vec<_>>().join(" ");
                let letter = match order.as_str() {
                    "EDID OBND DATA LNAM DNAM" => 'A',
                    "EDID OBND MODL MODT DATA DNAM" => 'B',
                    "EDID OBND MODL MODT DATA LNAM DNAM" => 'C',
                    "EDID OBND MODL MODT DATA SNAM DNAM" => 'D',
                    "EDID OBND DATA DNAM" => 'E',
                    _ => panic!("unobserved raw field sequence"),
                };
                let width = expected
                    .iter()
                    .find(|f| f.0 == "MODT")
                    .map_or(0, |f| f.2.len());
                *matrix
                    .entry((p.internal_version, letter, width))
                    .or_insert(0usize) += 1;
            } else if first_seen {
                let order = expected.iter().map(|f| f.0).collect::<Vec<_>>().join(" ");
                *layouts.entry(order).or_insert(0usize) += 1;
            }
            let (fields, total_subrecords, decoded_body_bytes) =
                match (&info.version.payload, p.internal_version) {
                    (
                        TypedVersionPayload::AddnV131 {
                            fields,
                            total_subrecords,
                            decoded_body_bytes,
                            total_opaque_fields: 0,
                            ..
                        },
                        131,
                    ) => (fields, total_subrecords, decoded_body_bytes),
                    (
                        TypedVersionPayload::AddnLegacy {
                            fields,
                            total_subrecords,
                            decoded_body_bytes,
                            total_opaque_fields: 0,
                            ..
                        },
                        v,
                    ) if v != 131 => (fields, total_subrecords, decoded_body_bytes),
                    _ => panic!(),
                };
            assert_eq!(*decoded_body_bytes, p.payload_len);
            assert_eq!(*total_subrecords, expected.len());
            assert_eq!(fields.raw_fields().len(), expected.len());
            match (&win.payload, p.internal_version) {
                (TypedInspectionPayload::AddnV131 { fields: w, .. }, 131) => assert_eq!(w, fields),
                (TypedInspectionPayload::AddnLegacy { fields: w, .. }, v) if v != 131 => {
                    assert_eq!(w, fields)
                }
                _ => panic!(),
            }
            let present = TAGS.map(|t| expected.iter().any(|f| f.0.as_bytes() == t));
            for (i, ((f, b), (tag, offset, bytes))) in fields.raw_fields().zip(expected).enumerate()
            {
                assert_eq!(f.tag.0, tag.as_bytes());
                assert_eq!(f.subrecord_index, i);
                assert_eq!(f.offset, TypedFieldOffset::SourceFile(offset));
                assert_eq!(f.data_len, bytes.len() as u64);
                assert!(!f.extended_size && b == bytes);
            }
            let diff = match (cmp.outcome, p.internal_version) {
                (TypedVersionCompareOutcome::AddnV131(d), 131) => d,
                (TypedVersionCompareOutcome::AddnLegacy(d), v) if v != 131 => d,
                _ => panic!(),
            };
            assert!(!diff.any_known_field_different);
            assert_eq!(
                statuses(diff.fields),
                present.map(|yes| if yes {
                    TypedFieldDifference::Same
                } else {
                    TypedFieldDifference::BothAbsent
                })
            );
            available += 1;
        }
        assert_eq!(
            legacy,
            std::collections::BTreeMap::from([
                (126, 110),
                (130, 24),
                (128, 21),
                (122, 19),
                (127, 13),
                (119, 11),
                (129, 8),
                (120, 8),
                (118, 3),
                (112, 2),
                (124, 1),
                (111, 1),
                (109, 1),
                (116, 1),
                (99, 1),
                (96, 1),
                (72, 1)
            ])
        );
        assert_eq!(matrix, legacy_evidence::expected());
        assert!(identities.iter().all(HashSet::is_empty));
        assert_eq!(
            (count, available, count - available),
            match slots.len() {
                1 => (255, 255, 0),
                7 => (369, 369, 0),
                2 => (262, 262, 0),
                _ => panic!(),
            }
        );
        assert!(!doc.is_dirty());
        doc.check_revision(&rev).unwrap();
    }
    assert_eq!(all_keys.len(), 376);
    for (order, count) in [
        ("EDID OBND DATA LNAM DNAM", 83),
        ("EDID OBND MODL MODT DATA DNAM", 51),
        ("EDID OBND MODL MODT DATA LNAM DNAM", 6),
        ("EDID OBND MODL MODT DATA SNAM DNAM", 5),
        ("EDID OBND MODL MODT DATA SNAM LNAM DNAM", 5),
    ] {
        assert_eq!(layouts.remove(order), Some(count));
    }
    assert!(layouts.is_empty());
}
