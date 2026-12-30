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
                if tag == b"TREE" {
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
fn tree_scan_counts_records_inside_groups() {
    let raw = [
        tes4(1, 1, &[]),
        group(b"TREE", &[record_ver(b"TREE", 0x810, 0, 126, &body(6))]),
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

fn single_tree(doc: &Document, max_candidates: usize) -> CatalogRow {
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_TREE)
        .with_max_candidates(max_candidates);
    let (mut rows, _, _) = crate::catalog_tests::collect_all_pages(doc, &query);
    assert_eq!(rows.len(), 1);
    let row = rows.pop().unwrap();
    assert_ne!(row.scope, Scope::Blocked);
    assert_ne!(row.scope, Scope::Inactive);
    assert_eq!((row.local_id, row.version_count), (0x4d13, 1));
    row
}

#[test]
fn sparse_tree_between_empty_catalog_pages() {
    let raw = [
        tes4(1, 3, &[]),
        group(b"STAT", &[record_ver(b"STAT", 0x810, 0, 131, &[])]),
        group(b"TREE", &[record_ver(b"TREE", 0x4d13, 0, 126, &body(6))]),
        group(b"WEAP", &[record_ver(b"WEAP", 0x5000, 0, 131, &[])]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", raw, false)]);
    let rev = doc.revision();
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_TREE)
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
    let row = single_tree(&doc, 1);
    let winner = doc
        .inspect_typed_by_key(&rev, &row.namespace, row.local_id)
        .unwrap();
    assert!(matches!(
        winner.payload,
        TypedInspectionPayload::TreeV126 { .. }
    ));
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight verified single-link ESM copies"]
fn installed_tree_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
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
        for (source, &slot) in pinned.iter().zip(slots) {
            assert!(source.name.eq_ignore_ascii_case(ESM[slot]));
            let ids = physical_identities(source.source.as_slice());
            if slot == 0 {
                assert_eq!(ids, HashSet::from([(46446, HEADER)]));
            } else {
                assert!(ids.is_empty());
            }
        }
        let row = single_tree(&doc, MAX_CATALOG_CANDIDATES_PER_CALL);
        assert!(row.namespace.as_str().eq_ignore_ascii_case(ESM[0]));
        let sel = doc.resolve_selection_by_key(&rev, ESM[0], 0x4d13).unwrap();
        let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let v = VersionSelector::Index(0);
        let info = doc.inspect_typed_version(&rev, &sel, v).unwrap();
        let p = &info.version.provenance;
        assert!(p.plugin_name.as_str().eq_ignore_ascii_case(ESM[0]));
        assert_eq!(
            (
                p.record_type,
                p.internal_version,
                p.raw_form_id,
                p.flags.raw
            ),
            (FOURCC_TREE, 126, 0x4d13, 0)
        );
        assert_eq!(
            (
                p.plugin_index,
                p.version_index,
                p.record_seq,
                p.header_offset,
                p.payload_len
            ),
            (0, 0, 46446, HEADER, 174)
        );
        assert!(
            p.is_winner && !p.is_tombstone && !p.is_compressed && info.read_only && win.read_only
        );
        assert_eq!(win.winner_version, Some(p.handle));
        let TypedVersionPayload::TreeV126 {
            fields,
            total_subrecords: 6,
            total_opaque_fields: 0,
            decoded_body_bytes: 174,
            ..
        } = &info.version.payload
        else {
            panic!()
        };
        assert!(matches!(&win.payload,TypedInspectionPayload::TreeV126{fields:w,..} if w==fields));
        let raw = pinned[0].source.as_slice();
        let expected = installed_fields(&raw[HEADER as usize..HEADER as usize + 198]);
        for (i, ((f, b), (tag, offset, bytes))) in
            fields.raw_fields().into_iter().zip(expected).enumerate()
        {
            assert_eq!(f.tag.0, tag.as_bytes());
            assert_eq!(f.subrecord_index, i);
            assert_eq!(f.offset, TypedFieldOffset::SourceFile(offset));
            assert_eq!(f.data_len, bytes.len() as u64);
            assert!(!f.extended_size && b == bytes);
        }
        let cmp = doc.compare_typed_versions(&rev, &sel, [v, v]).unwrap();
        assert!(cmp.read_only && !cmp.full_record_equality_claimed);
        assert!(
            matches!(cmp.outcome,TypedVersionCompareOutcome::TreeV126(d) if !d.any_known_field_different)
        );
        for side in cmp.sides {
            assert_eq!(side, info.version);
        }
        assert!(!doc.is_dirty());
        doc.check_revision(&rev).unwrap();
    }
}
