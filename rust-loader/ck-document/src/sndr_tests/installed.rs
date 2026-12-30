use super::*;
mod legacy;
use legacy::{expected_diff_variant, expected_legacy_counts, legacy_shape};
use std::collections::{BTreeMap, HashSet};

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

const EXPECTED_V131: [usize; 8] = [2311, 476, 85, 459, 263, 104, 565, 177];

#[derive(Debug, Clone, PartialEq, Eq)]
struct RawSub {
    tag: [u8; 4],
    index: usize,
    header_offset: u64,
    data_offset: u64,
    data: Vec<u8>,
    extended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RawSndrClassification {
    Supported {
        selected: Vec<RawSub>,
        opaque: Vec<RawSub>,
        total_subrecords: usize,
    },
    Outlier(TypedRecordErrorKind),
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

fn physical_sndr_identities(raw: &[u8]) -> HashSet<(u64, u64)> {
    let mut identities = HashSet::new();
    let mut ends = vec![raw.len()];
    let mut h = 0usize;
    let mut seq = 0u64;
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
                if tag == b"SNDR" {
                    assert!(identities.insert((seq, h as u64)));
                }
                seq += 1;
                h += 24 + size;
            }
        }
    }
    identities
}

fn parse_raw_subrecords(body: &[u8], record_header_offset: u64) -> Vec<RawSub> {
    let mut subs = Vec::new();
    let mut pos = 0usize;
    let mut index = 0usize;
    while pos < body.len() {
        assert!(pos + 6 <= body.len());
        let tag: [u8; 4] = body[pos..pos + 4].try_into().unwrap();
        let len = u16::from_le_bytes(body[pos + 4..pos + 6].try_into().unwrap()) as usize;
        if &tag == b"XXXX" {
            assert_eq!(len, 4);
            assert!(pos + 10 <= body.len());
            let ext_len = u32::from_le_bytes(body[pos + 6..pos + 10].try_into().unwrap()) as usize;
            let next_pos = pos + 10;
            assert!(next_pos + 6 <= body.len());
            let next_tag: [u8; 4] = body[next_pos..next_pos + 4].try_into().unwrap();
            assert_ne!(&next_tag, b"XXXX");
            let data_start = next_pos + 6;
            assert!(data_start + ext_len <= body.len());
            subs.push(RawSub {
                tag: next_tag,
                index,
                header_offset: record_header_offset + 24 + next_pos as u64,
                data_offset: record_header_offset + 24 + data_start as u64,
                data: body[data_start..data_start + ext_len].to_vec(),
                extended: true,
            });
            pos = data_start + ext_len;
        } else {
            let data_start = pos + 6;
            assert!(data_start + len <= body.len());
            subs.push(RawSub {
                tag,
                index,
                header_offset: record_header_offset + 24 + pos as u64,
                data_offset: record_header_offset + 24 + data_start as u64,
                data: body[data_start..data_start + len].to_vec(),
                extended: false,
            });
            pos = data_start + len;
        }
        index += 1;
    }
    subs
}

fn is_selected_tag(tag: &[u8; 4]) -> bool {
    matches!(tag, b"EDID" | b"CNAM" | b"GNAM" | b"ONAM" | b"LNAM")
}

fn classify_raw_sndr(version: u16, subs: &[RawSub]) -> RawSndrClassification {
    let mut selected: Vec<RawSub> = Vec::new();
    let mut opaque: Vec<RawSub> = Vec::new();
    for s in subs {
        if !is_selected_tag(&s.tag) {
            opaque.push(s.clone());
            continue;
        }
        let tag = FourCc(s.tag);
        if s.extended {
            return RawSndrClassification::Outlier(TypedRecordErrorKind::UnsupportedSndrLayout {
                tag,
                subrecord_index: Some(s.index),
                offset: Some(s.header_offset),
                reason: "extended_size_not_supported",
            });
        }
        if selected.iter().any(|prev| prev.tag == s.tag) {
            return RawSndrClassification::Outlier(TypedRecordErrorKind::DuplicateField {
                tag,
                subrecord_index: s.index,
                offset: s.header_offset,
            });
        }
        if &s.tag == b"EDID" {
            if !matches!(s.data.split_last(), Some((&0, text)) if !text.contains(&0)) {
                return RawSndrClassification::Outlier(
                    TypedRecordErrorKind::UnsupportedSndrLayout {
                        tag,
                        subrecord_index: Some(s.index),
                        offset: Some(s.header_offset),
                        reason: "invalid_edid_termination",
                    },
                );
            }
        } else if s.data.len() != 4 {
            return RawSndrClassification::Outlier(TypedRecordErrorKind::WrongFieldWidth {
                tag,
                subrecord_index: s.index,
                expected: 4,
                actual: s.data.len() as u64,
                offset: s.data_offset,
            });
        }
        selected.push(s.clone());
    }
    if !selected.iter().any(|s| &s.tag == b"EDID")
        && !(version == 130 && selected.len() == 1 && selected[0].tag == *b"CNAM")
    {
        return RawSndrClassification::Outlier(TypedRecordErrorKind::UnsupportedSndrLayout {
            tag: FOURCC_EDID,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        });
    }
    if !selected.iter().any(|s| &s.tag == b"CNAM") {
        return RawSndrClassification::Outlier(TypedRecordErrorKind::UnsupportedSndrLayout {
            tag: FOURCC_CNAM,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        });
    }
    RawSndrClassification::Supported {
        selected,
        opaque,
        total_subrecords: subs.len(),
    }
}

#[test]
fn sndr_oracle_accepts_opaque_extended_with_nonzero_short_len() {
    let mut body = [sub(b"EDID", b"Synth\0"), sub(b"CNAM", &[1, 2, 3, 4])].concat();
    body.extend_from_slice(b"XXXX");
    body.extend_from_slice(&4u16.to_le_bytes());
    body.extend_from_slice(&2u32.to_le_bytes());
    body.extend_from_slice(b"ANAM");
    body.extend_from_slice(&0x1234u16.to_le_bytes());
    body.extend_from_slice(&[8, 9]);
    let subs = parse_raw_subrecords(&body, 0);
    assert_eq!(subs.len(), 3);
    assert_eq!(
        (subs[2].tag, subs[2].index, subs[2].extended),
        (*b"ANAM", 2, true)
    );
    assert_eq!(subs[2].data, [8, 9]);
    assert!(matches!(classify_raw_sndr(131,&subs),
        RawSndrClassification::Supported {selected, opaque, total_subrecords: 3}
        if selected.len() == 2 && opaque.len() == 1));
}

#[test]
fn sndr_scan_and_independent_framing_synthetic() {
    let raw = [
        tes4(1, 2, &[]),
        group(
            b"SNDR",
            &[
                record_ver(b"SNDR", 0x810, 0, 131, &body_with_mask(0b111, 99, 0)),
                record_ver(b"SNDR", 0x811, 0, 131, &sub(b"EDID", b"OnlyEdid\0")),
            ],
        ),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory(
        "Base.esm",
        raw.clone(),
        false,
    )]);
    assert_eq!(raw_masters(&raw), Vec::<String>::new());
    let ids = physical_sndr_identities(&raw);
    assert_eq!(ids.len(), 2);

    let first_h = tes4(1, 2, &[]).len() + 24;
    let first_len = u32::from_le_bytes(raw[first_h + 4..first_h + 8].try_into().unwrap()) as usize;
    let subs = parse_raw_subrecords(&raw[first_h + 24..first_h + 24 + first_len], first_h as u64);
    assert!(matches!(
        classify_raw_sndr(131,&subs),
        RawSndrClassification::Supported {
            selected,
            opaque,
            total_subrecords: 10
        } if selected.len() == 5 && opaque.len() == 5
    ));

    let second_h = first_h + 24 + first_len;
    let second_len =
        u32::from_le_bytes(raw[second_h + 4..second_h + 8].try_into().unwrap()) as usize;
    let subs2 = parse_raw_subrecords(
        &raw[second_h + 24..second_h + 24 + second_len],
        second_h as u64,
    );
    assert!(matches!(
        classify_raw_sndr(131, &subs2),
        RawSndrClassification::Outlier(TypedRecordErrorKind::UnsupportedSndrLayout {
            tag: FOURCC_CNAM,
            reason: "missing_required_field",
            ..
        })
    ));

    let win = doc
        .inspect_typed_by_key(&doc.revision(), "Base.esm", 0x810)
        .unwrap();
    assert_eq!(win.winner_record_seq, Some(1));
    assert_eq!(win.winner_header_offset, Some(first_h as u64));
}

#[test]
fn sndr_mixed_physical_versions_preserve_unobserved_unavailable() {
    let body = body_with_mask(0, 99, 0);
    let raw = [
        tes4(1, 2, &[]),
        group(
            b"SNDR",
            &[
                record_ver(b"SNDR", 0x810, 0, 117, &body),
                record_ver(b"SNDR", 0x811, 0, 131, &body),
            ],
        ),
    ]
    .concat();
    let ids = physical_sndr_identities(&raw);
    assert_eq!(ids.len(), 2);
    let versions: HashSet<_> = ids
        .iter()
        .map(|&(_, h)| {
            u16::from_le_bytes(raw[h as usize + 20..h as usize + 22].try_into().unwrap())
        })
        .collect();
    assert_eq!(versions, HashSet::from([117, 131]));
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", raw, false)]);
    let rev = doc.revision();
    let old = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    let current = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x811)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &old, VersionSelector::Index(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type: FOURCC_SNDR,
            internal_version: 117,
            supported_version: 131,
            supported_versions,
            ..
        }) if supported_versions == ck_fields::supported_internal_versions(FOURCC_SNDR)
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev, &current, VersionSelector::Index(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::SndrV131 { .. }
    ));
    assert!(!doc.is_dirty());
}

#[test]
fn sparse_sndr_between_empty_catalog_pages() {
    let raw = [
        tes4(1, 3, &[]),
        group(b"STAT", &[record_ver(b"STAT", 0x80f, 0, 131, &[])]),
        group(
            b"SNDR",
            &[record_ver(
                b"SNDR",
                0x810,
                0,
                131,
                &body_with_mask(0b101, 99, 0),
            )],
        ),
        group(b"WEAP", &[record_ver(b"WEAP", 0x5000, 0, 131, &[])]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", raw, false)]);
    let rev = doc.revision();
    let query = CatalogQuery::new()
        .with_record_type(FOURCC_SNDR)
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
    let row = &middle.rows[0];
    let winner = doc
        .inspect_typed_by_key(&rev, &row.namespace, row.local_id)
        .unwrap();
    assert!(matches!(
        winner.payload,
        TypedInspectionPayload::SndrV131 { .. }
    ));
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight verified single-link ESM copies"]
fn installed_sndr_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut union = HashSet::new();
    let mut legacy_union = HashSet::new();
    let mut legacy_counts = BTreeMap::new();
    let mut legacy_edid = (usize::MAX, 0usize);
    let mut supported_union = HashSet::new();
    let mut outlier_union = HashSet::new();
    let mut cnam4_union = 0usize;
    let mut gnam4_union = 0usize;
    let mut onam4_union = 0usize;
    let mut lnam4_union = 0usize;
    let mut edid_min = usize::MAX;
    let mut edid_max = 0usize;
    let mut outlier_kinds: BTreeMap<String, usize> = BTreeMap::new();

    for (slots, expected_physical) in [
        (&[0usize][..], 2311usize),
        (&[0, 1, 2, 3, 4, 5, 6], 4263),
        (&[0, 7], 2488),
    ] {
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
            let ids = physical_sndr_identities(raw);
            let legacy_count = if slot == 0 { 3164 } else { 0 };
            assert_eq!(ids.len(), EXPECTED_V131[slot] + legacy_count);
            assert_eq!(
                ids.iter()
                    .filter(|&&(_, h)| {
                        u16::from_le_bytes(
                            raw[h as usize + 20..h as usize + 22].try_into().unwrap(),
                        ) == 131
                    })
                    .count(),
                EXPECTED_V131[slot]
            );
            for &(_, h) in &ids {
                let h = h as usize;
                assert_eq!(&raw[h + 8..h + 12], &[0u8; 4]);
            }
            identities.push(ids);
        }

        let query = CatalogQuery::new()
            .with_record_type(FOURCC_SNDR)
            .with_page_size(64);
        let (rows, pages, _) = crate::catalog_tests::collect_all_pages(&doc, &query);
        assert!(pages > 1);

        let mut seen_physical_in_profile = 0usize;
        for row in rows {
            assert_ne!(row.scope, Scope::Blocked);
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            let mut first_supported: Option<(usize, u16, Vec<RawSub>)> = None;
            let mut first_v131: Option<(usize, u16, Vec<RawSub>)> = None;

            for version_index in 0..row.version_count {
                let v = VersionSelector::Index(version_index);
                let res = doc.inspect_typed_version(&rev, &sel, v);
                let (plugin_idx, record_seq, header_offset, payload_len, raw_form_id, is_winner) =
                    match &res {
                        Ok(info) => {
                            let p = &info.version.provenance;
                            assert!(info.read_only);
                            assert_eq!(p.record_type, FOURCC_SNDR);
                            assert_eq!(p.flags.raw, 0);
                            assert!(!p.is_compressed);
                            assert_eq!(p.version_index, version_index);
                            (
                                p.plugin_index,
                                p.record_seq,
                                p.header_offset,
                                p.payload_len,
                                p.raw_form_id,
                                p.is_winner,
                            )
                        }
                        Err(Error::MalformedRecord(err)) => {
                            let form_info = doc
                                .inspect_form(&rev, sel.handle(), SlotRange::default())
                                .unwrap();
                            let ver_info = &form_info.versions[version_index];
                            assert_eq!(err.record_type, FOURCC_SNDR);
                            assert_eq!(err.internal_version, 131);
                            assert_eq!(err.record_seq, ver_info.record_seq);
                            assert_eq!(err.header_offset, ver_info.header_offset);
                            let plugin_idx = pinned
                                .iter()
                                .position(|p| {
                                    p.name.eq_ignore_ascii_case(ver_info.plugin_name.as_str())
                                })
                                .unwrap();
                            (
                                plugin_idx,
                                ver_info.record_seq,
                                ver_info.header_offset,
                                ver_info.payload_len,
                                ver_info.raw_form_id,
                                ver_info.is_winner,
                            )
                        }
                        Err(other) => panic!("unexpected SNDR error: {other:?}"),
                    };

                assert!(identities[plugin_idx].remove(&(record_seq, header_offset)));
                assert_eq!(row.local_id, raw_form_id & 0xffffff);
                assert!(row
                    .namespace
                    .as_str()
                    .eq_ignore_ascii_case(&namespaces[plugin_idx][(raw_form_id >> 24) as usize]));

                let h = header_offset as usize;
                let raw = pinned[plugin_idx].source.as_slice();
                assert_eq!(&raw[h..h + 4], b"SNDR");
                assert_eq!(&raw[h + 4..h + 8], &(payload_len as u32).to_le_bytes());
                assert_eq!(&raw[h + 8..h + 12], &[0u8; 4]);
                assert_eq!(&raw[h + 12..h + 16], &raw_form_id.to_le_bytes());
                let version = u16::from_le_bytes(raw[h + 20..h + 22].try_into().unwrap());
                if version == 131 {
                    seen_physical_in_profile += 1;
                }
                if let Ok(info) = &res {
                    assert_eq!(info.version.provenance.internal_version, version);
                }
                let subs = parse_raw_subrecords(
                    &raw[h + 24..h + 24 + payload_len as usize],
                    header_offset,
                );
                let identity = (slots[plugin_idx], record_seq, header_offset);
                let first_seen = if version == 131 {
                    union.insert(identity)
                } else {
                    legacy_union.insert(identity)
                };
                if first_seen && version == 131 {
                    for s in &subs {
                        match (&s.tag, s.data.len()) {
                            (b"CNAM", 4) => cnam4_union += 1,
                            (b"GNAM", 4) => gnam4_union += 1,
                            (b"ONAM", 4) => onam4_union += 1,
                            (b"LNAM", 4) => lnam4_union += 1,
                            (b"EDID", len) => {
                                edid_min = edid_min.min(len);
                                edid_max = edid_max.max(len);
                            }
                            _ => {}
                        }
                    }
                }

                match classify_raw_sndr(version, &subs) {
                    RawSndrClassification::Supported {
                        selected,
                        opaque,
                        total_subrecords,
                    } => {
                        if first_seen && version != 131 {
                            assert_eq!(slots[plugin_idx], 0);
                            let order = legacy_shape(&selected);
                            *legacy_counts.entry((version, order)).or_insert(0usize) += 1;
                            if let Some(edid) = selected.iter().find(|s| &s.tag == b"EDID") {
                                legacy_edid.0 = legacy_edid.0.min(edid.data.len());
                                legacy_edid.1 = legacy_edid.1.max(edid.data.len());
                            }
                        }
                        if first_seen && version == 131 {
                            supported_union.insert(identity);
                        }
                        let info = res.unwrap();
                        assert_eq!(
                            matches!(&info.version.payload, TypedVersionPayload::SndrV131 { .. }),
                            version == 131
                        );
                        let (TypedVersionPayload::SndrV131 {
                            decoded_body_bytes,
                            total_subrecords: got_subrecords,
                            fields,
                            opaque_fields,
                            total_opaque_fields,
                            opaque_fields_truncated,
                        }
                        | TypedVersionPayload::SndrLegacy {
                            decoded_body_bytes,
                            total_subrecords: got_subrecords,
                            fields,
                            opaque_fields,
                            total_opaque_fields,
                            opaque_fields_truncated,
                        }) = &info.version.payload
                        else {
                            panic!()
                        };
                        assert_eq!(*decoded_body_bytes, payload_len);
                        assert_eq!(*got_subrecords, total_subrecords);
                        assert_eq!(*total_opaque_fields, opaque.len());
                        assert_eq!(
                            *opaque_fields_truncated,
                            opaque.len() > MAX_TYPED_OPAQUE_FIELDS
                        );
                        assert_eq!(
                            opaque_fields.len(),
                            opaque.len().min(MAX_TYPED_OPAQUE_FIELDS)
                        );
                        assert_eq!(fields.raw_fields().len(), selected.len());
                        for ((f, b), s) in fields.raw_fields().zip(selected.iter()) {
                            assert_eq!(f.tag.0, s.tag);
                            assert_eq!(f.subrecord_index, s.index);
                            assert_eq!(f.offset, TypedFieldOffset::SourceFile(s.data_offset));
                            assert_eq!(f.data_len, s.data.len() as u64);
                            assert!(!f.extended_size);
                            assert_eq!(b, s.data.as_slice());
                        }
                        for (o, s) in opaque_fields.iter().zip(opaque.iter()) {
                            assert_eq!(o.framing.tag.0, s.tag);
                            assert_eq!(o.framing.subrecord_index, s.index);
                            assert_eq!(
                                o.framing.offset,
                                TypedFieldOffset::SourceFile(s.data_offset)
                            );
                            assert_eq!(o.framing.data_len, s.data.len() as u64);
                            assert_eq!(o.framing.extended_size, s.extended);
                        }
                        if is_winner {
                            let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
                            assert!(win.read_only);
                            assert_eq!(win.winner_version, Some(info.version.provenance.handle));
                            assert_eq!(
                                matches!(&win.payload, TypedInspectionPayload::SndrV131 { .. }),
                                version == 131
                            );
                            let (TypedInspectionPayload::SndrV131 {
                                fields: wf,
                                opaque_fields: wo,
                                total_opaque_fields: wto,
                                opaque_fields_truncated: wt,
                                ..
                            }
                            | TypedInspectionPayload::SndrLegacy {
                                fields: wf,
                                opaque_fields: wo,
                                total_opaque_fields: wto,
                                opaque_fields_truncated: wt,
                                ..
                            }) = &win.payload
                            else {
                                panic!()
                            };
                            assert_eq!(wf, fields);
                            assert_eq!(
                                (wo, *wto, *wt),
                                (
                                    opaque_fields,
                                    *total_opaque_fields,
                                    *opaque_fields_truncated
                                )
                            );
                        }
                        let cmp = doc.compare_typed_versions(&rev, &sel, [v, v]).unwrap();
                        assert!(cmp.read_only && !cmp.full_record_equality_claimed);
                        let diff = expected_diff_variant(cmp.outcome, version == 131);
                        assert!(!diff.any_known_field_different);
                        assert!(!diff.opaque_fields_compared);
                        assert_eq!(
                            (diff.left_opaque_fields, diff.right_opaque_fields),
                            (opaque.len(), opaque.len())
                        );
                        let distinct_first_v131 = first_v131.as_ref().filter(|p| {
                            version == 131
                                && first_supported.as_ref().is_some_and(|first| first.0 != p.0)
                        });
                        for (prev_idx, prev_version, prev_sel) in
                            first_supported.iter().chain(distinct_first_v131)
                        {
                            let cross = doc
                                .compare_typed_versions(
                                    &rev,
                                    &sel,
                                    [VersionSelector::Index(*prev_idx), v],
                                )
                                .unwrap();
                            let cdiff = expected_diff_variant(
                                cross.outcome,
                                *prev_version == 131 && version == 131,
                            );
                            assert!(!cdiff.opaque_fields_compared);
                            for (tag, status) in TAGS.into_iter().zip(statuses(cdiff.fields)) {
                                let l = prev_sel
                                    .iter()
                                    .find(|s| &s.tag == tag)
                                    .map(|s| s.data.as_slice());
                                let r = selected
                                    .iter()
                                    .find(|s| &s.tag == tag)
                                    .map(|s| s.data.as_slice());
                                let expected_diff = match (l, r) {
                                    (None, None) => TypedFieldDifference::BothAbsent,
                                    (None, Some(_)) => TypedFieldDifference::AddedOnRight,
                                    (Some(_), None) => TypedFieldDifference::RemovedOnRight,
                                    (Some(a), Some(b)) if a == b => TypedFieldDifference::Same,
                                    (Some(_), Some(_)) => TypedFieldDifference::DifferentValue,
                                };
                                assert_eq!(status, expected_diff);
                            }
                        }
                        if version == 131 && first_v131.is_none() {
                            first_v131 = Some((version_index, version, selected.clone()));
                        }
                        if first_supported.is_none() {
                            first_supported = Some((version_index, version, selected));
                        }
                    }
                    RawSndrClassification::Outlier(expected_kind) => {
                        if first_seen {
                            outlier_union.insert(identity);
                            *outlier_kinds
                                .entry(format!("{expected_kind:?}"))
                                .or_insert(0) += 1;
                        }
                        let Error::MalformedRecord(err) = res.unwrap_err() else {
                            panic!()
                        };
                        assert_eq!(err.kind, expected_kind);
                        if is_winner {
                            let Error::MalformedRecord(werr) =
                                doc.inspect_typed_form(&rev, sel.handle()).unwrap_err()
                            else {
                                panic!()
                            };
                            assert_eq!(werr.kind, expected_kind);
                        }
                    }
                }
            }
        }

        assert_eq!(seen_physical_in_profile, expected_physical);
        assert!(identities.iter().all(HashSet::is_empty));
        assert!(!doc.is_dirty());
        doc.check_revision(&rev).unwrap();
    }

    assert_eq!(union.len(), 4440);
    assert_eq!(legacy_union.len(), 3164);
    assert_eq!(legacy_counts, expected_legacy_counts());
    assert_eq!(legacy_edid, (7, 53));
    assert_eq!(supported_union.len() + outlier_union.len(), 4440);
    assert_eq!(cnam4_union, 4440);
    assert_eq!(gnam4_union, 4095);
    assert_eq!(onam4_union, 4098);
    assert_eq!(lnam4_union, 4098);
    assert_eq!((edid_min, edid_max), (8, 66));
    assert!(
        outlier_union.is_empty(),
        "unsupported SNDR v131 outliers observed: count={} kinds={outlier_kinds:?}",
        outlier_union.len()
    );
}
