use super::*;
use ck_format::RECORD_HEADER_SIZE;
use std::collections::HashSet;
use std::path::Path;

#[derive(Default)]
struct ScanTotals {
    v131_total: usize,
    per_plugin: [usize; 8],
    legacy: [usize; 10],
    seen_physical: [HashSet<u64>; 8],
    seen_v131: [HashSet<u64>; 8],
    seen_legacy: [HashSet<u64>; 10],
    saw_24a06c: bool,
    saw_1eed33: bool,
    saw_0105a6: bool,
}

fn plugin_slot(name: &str) -> usize {
    match name {
        "fallout4.esm" => 0,
        "dlcrobot.esm" => 1,
        "dlcworkshop01.esm" => 2,
        "dlccoast.esm" => 3,
        "dlcworkshop02.esm" => 4,
        "dlcworkshop03.esm" => 5,
        "dlcnukaworld.esm" => 6,
        "simsettlements.esm" => 7,
        other => panic!("unexpected plugin {other}"),
    }
}

fn legacy_slot(ver: u16) -> usize {
    match ver {
        86 => 0,
        111 => 1,
        112 => 2,
        119 => 3,
        120 => 4,
        126 => 5,
        127 => 6,
        128 => 7,
        129 => 8,
        130 => 9,
        other => panic!("unexpected legacy MISC version {other}"),
    }
}

fn file_offset(offset: TypedFieldOffset) -> u64 {
    match offset {
        TypedFieldOffset::SourceFile(off) => off,
        TypedFieldOffset::DecodedBody(off) => panic!("unexpected decoded offset {off}"),
    }
}

fn assert_selected_misc_fields(fields: &MiscFields) {
    assert!(fields.edid().framing.subrecord_index == 0 && !fields.edid().framing.extended_size);
    assert!(
        (4..=84).contains(&fields.edid().raw_bytes().len())
            && fields.edid().nul_terminated()
            && !fields.edid().has_interior_nul()
    );
    let idxs = [
        fields.edid().framing.subrecord_index,
        fields.obnd().framing.subrecord_index,
        fields.data().framing.subrecord_index,
    ];
    assert!(idxs[0] < idxs[1] && idxs[1] < idxs[2]);
    assert_eq!(
        (
            fields.obnd().framing.data_len,
            fields.data().framing.data_len
        ),
        (12, 8)
    );
    assert!(!fields.obnd().framing.extended_size && !fields.data().framing.extended_size);
}

fn scan_session(
    root: &Path,
    load_plugins: &[&str],
    target_plugins: &[&str],
    totals: &mut ScanTotals,
) {
    let inputs = load_plugins
        .iter()
        .map(|n| PluginInput::from_file(root.join(n), false).unwrap())
        .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let query = CatalogQuery {
        record_type: Some(FourCc(*b"MISC")),
        ..Default::default()
    };
    let mut cursor = None;
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            assert_eq!(row.version_count, 1, "unexpected MISC override in {row:?}");
            if !target_plugins.contains(&row.namespace.as_str()) {
                continue;
            }
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            let side = doc
                .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
                .unwrap()
                .version;
            let plugin_name = side.provenance.plugin_name.as_str();
            assert!(target_plugins.contains(&plugin_name));
            let slot = plugin_slot(plugin_name);
            assert!(
                totals.seen_physical[slot].insert(side.provenance.header_offset),
                "duplicate physical MISC in {plugin_name} at offset {}",
                side.provenance.header_offset
            );
            assert!(!side.provenance.is_compressed);
            assert!((69..=303_274).contains(&side.provenance.payload_len));
            let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
            assert!(winner.read_only && winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
            let body_start = side.provenance.header_offset + RECORD_HEADER_SIZE;
            let ver = side.provenance.internal_version;
            if ver == 131 {
                let TypedVersionPayload::MiscV131 {
                    decoded_body_bytes,
                    total_subrecords,
                    fields,
                    opaque_fields,
                    ..
                } = side.payload
                else {
                    panic!("{row:?}")
                };
                assert_eq!(decoded_body_bytes, side.provenance.payload_len);
                assert!((4..=19).contains(&total_subrecords));
                assert!(opaque_fields.len() <= MAX_TYPED_OPAQUE_FIELDS);
                assert_selected_misc_fields(&fields);
                assert!(totals.seen_v131[slot].insert(side.provenance.header_offset));
                totals.per_plugin[slot] += 1;
                totals.v131_total += 1;
                let TypedInspectionPayload::MiscV131 { fields: wf, .. } = &winner.payload else {
                    panic!("{row:?}")
                };
                assert_eq!(wf, &fields);

                if row.namespace.as_str() == "fallout4.esm" && row.local_id == 0x0024_A06C {
                    assert_eq!(
                        (
                            fields.edid().text_utf8(),
                            decoded_body_bytes,
                            fields.edid().framing.subrecord_index,
                            file_offset(fields.edid().framing.offset) - body_start,
                            fields.edid().framing.data_len,
                        ),
                        (Some("shipment_Copper_large"), 267, 0, 6, 22)
                    );
                    assert_eq!(
                        (
                            fields.obnd().framing.subrecord_index,
                            file_offset(fields.obnd().framing.offset) - body_start,
                            fields.obnd().raw_bytes(),
                        ),
                        (
                            2,
                            152,
                            &[
                                0xFA, 0xFF, 0xF9, 0xFF, 0x00, 0x00, 0x06, 0x00, 0x07, 0x00, 0x01,
                                0x00
                            ]
                        )
                    );
                    assert_eq!(
                        (
                            fields.data().framing.subrecord_index,
                            file_offset(fields.data().framing.offset) - body_start,
                            fields.data().raw_bytes(),
                        ),
                        (7, 245, &[0xE8, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00])
                    );
                    let self_cmp = doc
                        .compare_typed_versions(
                            &rev,
                            &sel,
                            [VersionSelector::Index(0), VersionSelector::Index(0)],
                        )
                        .unwrap();
                    assert!(
                        !self_cmp.full_record_equality_claimed
                            && self_cmp.metadata_differences.same_version_handle
                            && !self_cmp.metadata_differences.internal_version
                    );
                    assert!(matches!(
                        self_cmp.outcome,
                        TypedVersionCompareOutcome::MiscV131 {
                            any_known_field_different: false,
                            opaque_fields_compared: false,
                            ..
                        }
                    ));
                    totals.saw_24a06c = true;
                } else if row.namespace.as_str() == "simsettlements.esm"
                    && row.local_id == 0x0001_05A6
                {
                    assert_eq!(
                        (
                            decoded_body_bytes,
                            fields.edid().framing.subrecord_index,
                            fields.edid().framing.data_len,
                        ),
                        (303_274, 0, 40)
                    );
                    assert_eq!(
                        (
                            fields.obnd().framing.subrecord_index,
                            file_offset(fields.obnd().framing.offset) - body_start,
                            fields.obnd().raw_bytes(),
                        ),
                        (
                            2,
                            303_179,
                            &[
                                0xFA, 0xFF, 0xF9, 0xFF, 0x00, 0x00, 0x06, 0x00, 0x07, 0x00, 0x01,
                                0x00
                            ]
                        )
                    );
                    assert_eq!(
                        (
                            fields.data().framing.subrecord_index,
                            file_offset(fields.data().framing.offset) - body_start,
                            fields.data().raw_bytes(),
                        ),
                        (6, 303_266, &[0x00; 8])
                    );
                    let self_cmp = doc
                        .compare_typed_versions(
                            &rev,
                            &sel,
                            [VersionSelector::Index(0), VersionSelector::Index(0)],
                        )
                        .unwrap();
                    assert!(matches!(
                        self_cmp.outcome,
                        TypedVersionCompareOutcome::MiscV131 {
                            any_known_field_different: false,
                            opaque_fields_compared: false,
                            ..
                        }
                    ));
                    totals.saw_0105a6 = true;
                }
            } else {
                assert_eq!(plugin_name, "fallout4.esm");
                let lslot = legacy_slot(ver);
                let TypedVersionPayload::MiscLegacy {
                    decoded_body_bytes,
                    total_subrecords,
                    fields,
                    opaque_fields,
                    ..
                } = side.payload
                else {
                    panic!("{row:?} v{ver}")
                };
                assert_eq!(decoded_body_bytes, side.provenance.payload_len);
                assert!((4..=19).contains(&total_subrecords));
                assert!(opaque_fields.len() <= MAX_TYPED_OPAQUE_FIELDS);
                assert_selected_misc_fields(&fields);
                assert!(totals.seen_legacy[lslot].insert(side.provenance.header_offset));
                totals.legacy[lslot] += 1;
                let TypedInspectionPayload::MiscLegacy { fields: wf, .. } = &winner.payload else {
                    panic!("{row:?}")
                };
                assert_eq!(wf, &fields);

                if row.namespace.as_str() == "fallout4.esm" && row.local_id == 0x001E_ED33 {
                    assert_eq!(
                        (
                            ver,
                            fields.edid().text_utf8(),
                            decoded_body_bytes,
                            file_offset(fields.data().framing.offset) - body_start,
                            fields.data().raw_bytes(),
                        ),
                        (
                            130,
                            Some("CharGen_BaseballGlove_PreWar_NoActivate"),
                            220,
                            198,
                            &[0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3F]
                        )
                    );
                    let self_cmp = doc
                        .compare_typed_versions(
                            &rev,
                            &sel,
                            [VersionSelector::Index(0), VersionSelector::Index(0)],
                        )
                        .unwrap();
                    assert!(
                        !self_cmp.full_record_equality_claimed
                            && self_cmp.metadata_differences.same_version_handle
                            && !self_cmp.metadata_differences.internal_version
                    );
                    assert!(matches!(
                        self_cmp.outcome,
                        TypedVersionCompareOutcome::MiscLegacy {
                            any_known_field_different: false,
                            opaque_fields_compared: false,
                            ..
                        }
                    ));
                    totals.saw_1eed33 = true;
                }
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

pub(super) fn run_installed_misc_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut totals = ScanTotals::default();
    scan_session(&root, &["Fallout4.esm"], &["fallout4.esm"], &mut totals);
    scan_session(
        &root,
        &[
            "Fallout4.esm",
            "DLCRobot.esm",
            "DLCworkshop01.esm",
            "DLCCoast.esm",
            "DLCworkshop02.esm",
            "DLCworkshop03.esm",
            "DLCNukaWorld.esm",
        ],
        &[
            "dlcrobot.esm",
            "dlcworkshop01.esm",
            "dlccoast.esm",
            "dlcworkshop02.esm",
            "dlcworkshop03.esm",
            "dlcnukaworld.esm",
        ],
        &mut totals,
    );
    scan_session(
        &root,
        &["Fallout4.esm", "SimSettlements.esm"],
        &["simsettlements.esm"],
        &mut totals,
    );
    assert_eq!(
        (totals.v131_total, totals.per_plugin, totals.legacy),
        (
            3_990,
            [2_066, 563, 2, 202, 13, 7, 295, 842],
            [1, 73, 1, 1, 2, 10, 3, 17, 1, 1]
        )
    );
    assert_eq!(
        totals
            .seen_v131
            .iter()
            .map(HashSet::len)
            .collect::<Vec<_>>(),
        vec![2_066, 563, 2, 202, 13, 7, 295, 842]
    );
    assert_eq!(
        totals
            .seen_legacy
            .iter()
            .map(HashSet::len)
            .collect::<Vec<_>>(),
        vec![1, 73, 1, 1, 2, 10, 3, 17, 1, 1]
    );
    assert_eq!(
        totals
            .seen_physical
            .iter()
            .map(HashSet::len)
            .collect::<Vec<_>>(),
        vec![2_176, 563, 2, 202, 13, 7, 295, 842]
    );
    assert_eq!(
        totals.seen_physical.iter().map(HashSet::len).sum::<usize>(),
        4_100
    );
    assert!(totals.saw_24a06c && totals.saw_1eed33 && totals.saw_0105a6);
}
