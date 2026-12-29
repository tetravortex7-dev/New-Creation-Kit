use super::*;
use std::collections::HashSet;
use std::path::Path;

#[derive(Default)]
struct ScanTotals {
    v131_total: usize,
    per_plugin: [usize; 8],
    legacy: [usize; 4],
    seen_physical: [HashSet<u64>; 8],
    seen_v131: [HashSet<u64>; 8],
    seen_legacy: [HashSet<u64>; 3],
    saw_24a381: bool,
    saw_19a7f2: bool,
    saw_legacy: [bool; 3],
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

fn assert_selected_npc_fields(fields: &NpcFields, edid_range: std::ops::RangeInclusive<usize>) {
    assert!(fields.edid().framing.subrecord_index == 0 && !fields.edid().framing.extended_size);
    assert!(
        edid_range.contains(&fields.edid().raw_bytes().len())
            && fields.edid().nul_terminated()
            && !fields.edid().has_interior_nul()
    );
    let idxs = [
        fields.edid().framing.subrecord_index,
        fields.obnd().framing.subrecord_index,
        fields.acbs().framing.subrecord_index,
        fields.aidt().framing.subrecord_index,
        fields.data().framing.subrecord_index,
        fields.dnam().framing.subrecord_index,
    ];
    assert!(idxs.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(
        (
            fields.obnd().framing.data_len,
            fields.acbs().framing.data_len,
            fields.aidt().framing.data_len,
            fields.data().framing.data_len,
            fields.dnam().framing.data_len
        ),
        (12, 20, 24, 0, 8)
    );
    assert!(
        !fields.obnd().framing.extended_size
            && !fields.acbs().framing.extended_size
            && !fields.aidt().framing.extended_size
            && !fields.data().framing.extended_size
            && !fields.dnam().framing.extended_size
    );
}

fn scan_session(
    root: &Path,
    load_plugins: &[&str],
    target_plugins: &[&str],
    check_19a7f2: bool,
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
        record_type: Some(FourCc(*b"NPC_")),
        ..Default::default()
    };
    let mut cursor = None;
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            if row.version_count == 1 && !target_plugins.contains(&row.namespace.as_str()) {
                continue;
            }
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            let mut winner_cache: Option<TypedFormInspector> = None;
            let mut touched_target = false;
            for idx in 0..row.version_count {
                let side = doc
                    .inspect_typed_version(&rev, &sel, VersionSelector::Index(idx))
                    .unwrap()
                    .version;
                let plugin_name = side.provenance.plugin_name.as_str();
                if !target_plugins.contains(&plugin_name) {
                    continue;
                }
                touched_target = true;
                let slot = plugin_slot(plugin_name);
                assert!(
                    totals.seen_physical[slot].insert(side.provenance.header_offset),
                    "duplicate physical NPC_ in {plugin_name} at offset {}",
                    side.provenance.header_offset
                );
                let winner = winner_cache.get_or_insert_with(|| {
                    let w = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(w.read_only && w.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    w
                });
                let ver = side.provenance.internal_version;
                if ver == 131 {
                    assert!(
                        side.provenance.is_compressed
                            && (210..=2_481).contains(&side.provenance.payload_len)
                    );
                    let TypedVersionPayload::NpcV131 {
                        decoded_body_bytes,
                        total_subrecords,
                        fields,
                        opaque_fields,
                        ..
                    } = side.payload
                    else {
                        panic!("{row:?} idx={idx}")
                    };
                    assert!(
                        (285..=7_467).contains(&decoded_body_bytes)
                            && (16..=189).contains(&total_subrecords)
                    );
                    assert!(opaque_fields.len() <= MAX_TYPED_OPAQUE_FIELDS);
                    assert_selected_npc_fields(&fields, 4..=63);
                    assert!(totals.seen_v131[slot].insert(side.provenance.header_offset));
                    totals.per_plugin[slot] += 1;
                    if row.namespace.as_str() == "fallout4.esm" && row.local_id == 0x0024_A381 {
                        assert_eq!(
                            (
                                fields.edid().text_utf8(),
                                decoded_body_bytes,
                                side.provenance.payload_len
                            ),
                            (Some("VRWorkshopShared_WorkshopNPC"), 1_009, 583)
                        );
                        assert_eq!(
                            fields.dnam().raw_bytes(),
                            &[0x64, 0x00, 0x32, 0x00, 0x00, 0x00, 0x01, 0x00]
                        );
                        assert_eq!(
                            fields.dnam().framing.offset,
                            TypedFieldOffset::DecodedBody(913)
                        );
                        assert_eq!(fields.dnam().framing.subrecord_index, 42);
                        totals.saw_24a381 = true;
                    }
                    if side.provenance.is_winner {
                        let TypedInspectionPayload::NpcV131 { fields: wf, .. } = &winner.payload
                        else {
                            panic!("{row:?}")
                        };
                        assert_eq!(wf, &fields);
                    }
                    totals.v131_total += 1;
                } else {
                    assert_eq!(plugin_name, "fallout4.esm");
                    let (legacy_slot, stored_range, decoded_range, sub_range, edid_range) =
                        match ver {
                            127 => (0, 1_042..=1_042, 2_173..=2_173, 103..=103, 25..=25),
                            129 => (1, 201..=1_405, 312..=3_098, 16..=158, 10..=60),
                            130 => (2, 262..=1_243, 446..=2_639, 23..=139, 10..=53),
                            other => panic!("unexpected legacy NPC_ version {other} in {row:?}"),
                        };
                    assert!(
                        side.provenance.is_compressed
                            && stored_range.contains(&side.provenance.payload_len)
                    );
                    let TypedVersionPayload::NpcLegacy {
                        decoded_body_bytes,
                        total_subrecords,
                        fields,
                        opaque_fields,
                        ..
                    } = side.payload
                    else {
                        panic!("{row:?} idx={idx} v{ver}")
                    };
                    assert!(
                        decoded_range.contains(&decoded_body_bytes)
                            && sub_range.contains(&total_subrecords)
                    );
                    assert!(opaque_fields.len() <= MAX_TYPED_OPAQUE_FIELDS);
                    assert_selected_npc_fields(&fields, edid_range);
                    assert!(totals.seen_legacy[legacy_slot].insert(side.provenance.header_offset));
                    totals.legacy[legacy_slot] += 1;
                    if side.provenance.is_winner {
                        let TypedInspectionPayload::NpcLegacy { fields: wf, .. } = &winner.payload
                        else {
                            panic!("{row:?}")
                        };
                        assert_eq!(wf, &fields);
                    }
                    if row.namespace.as_str() == "fallout4.esm" {
                        let oracle = match (row.local_id, ver) {
                            (0x0002_FB86, 127) => Some((
                                0,
                                "EncChildrenOfAtomFaceF01",
                                1_042u64,
                                2_173u64,
                                14usize,
                                304u64,
                                [0x32u8, 0x00, 0x32, 0x00, 0x00, 0x00, 0x01, 0x00],
                            )),
                            (0x0023_9FB0, 129) => Some((
                                1,
                                "LvlDeathclaw_LevelGated",
                                553,
                                929,
                                24,
                                803,
                                [0x67, 0x02, 0x64, 0x00, 0x00, 0x00, 0x01, 0x00],
                            )),
                            (0x0024_0108, 130) => Some((
                                2,
                                "RECheckpoint_LvlBoSScribeField_Defender",
                                383,
                                622,
                                20,
                                516,
                                [0x50, 0x00, 0x32, 0x00, 0x00, 0x00, 0x01, 0x00],
                            )),
                            _ => None,
                        };
                        if let Some((slot_i, edid_txt, stored, decoded, dnam_idx, dnam_off, dnam)) =
                            oracle
                        {
                            assert_eq!(
                                (
                                    fields.edid().text_utf8(),
                                    side.provenance.payload_len,
                                    decoded_body_bytes
                                ),
                                (Some(edid_txt), stored, decoded)
                            );
                            assert_eq!(fields.dnam().framing.subrecord_index, dnam_idx);
                            assert_eq!(
                                fields.dnam().framing.offset,
                                TypedFieldOffset::DecodedBody(dnam_off)
                            );
                            assert_eq!(fields.dnam().raw_bytes(), &dnam);
                            let self_cmp = doc
                                .compare_typed_versions(
                                    &rev,
                                    &sel,
                                    [VersionSelector::Index(idx), VersionSelector::Index(idx)],
                                )
                                .unwrap();
                            assert!(
                                !self_cmp.full_record_equality_claimed
                                    && self_cmp.metadata_differences.same_version_handle
                                    && !self_cmp.metadata_differences.internal_version
                            );
                            assert!(matches!(
                                self_cmp.outcome,
                                TypedVersionCompareOutcome::NpcLegacy {
                                    any_known_field_different: false,
                                    opaque_fields_compared: false,
                                    ..
                                }
                            ));
                            totals.saw_legacy[slot_i] = true;
                        }
                    }
                }
            }
            if touched_target && row.version_count > 1 {
                let cmp = doc
                    .compare_typed_versions(
                        &rev,
                        &sel,
                        [
                            VersionSelector::Index(0),
                            VersionSelector::Index(row.version_count - 1),
                        ],
                    )
                    .unwrap();
                assert!(
                    cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES
                        && !cmp.full_record_equality_claimed
                );
                let lv = cmp.sides[0].provenance.internal_version;
                let rv = cmp.sides[1].provenance.internal_version;
                assert_eq!(cmp.metadata_differences.internal_version, lv != rv);
                if lv == 131 && rv == 131 {
                    assert!(matches!(
                        cmp.outcome,
                        TypedVersionCompareOutcome::NpcV131 {
                            opaque_fields_compared: false,
                            ..
                        }
                    ));
                } else {
                    assert!(matches!(
                        cmp.outcome,
                        TypedVersionCompareOutcome::NpcLegacy {
                            opaque_fields_compared: false,
                            ..
                        }
                    ));
                }
                if check_19a7f2
                    && row.namespace.as_str() == "fallout4.esm"
                    && row.local_id == 0x0019_A7F2
                {
                    assert_eq!(
                        (
                            cmp.sides[0].provenance.plugin_name.as_str(),
                            cmp.sides[1].provenance.plugin_name.as_str()
                        ),
                        ("fallout4.esm", "simsettlements.esm")
                    );
                    use TypedFieldDifference::Same;
                    let TypedVersionCompareOutcome::NpcV131 {
                        fields: df,
                        any_known_field_different: false,
                        opaque_fields_compared: false,
                        ..
                    } = cmp.outcome
                    else {
                        panic!()
                    };
                    assert_eq!(
                        df,
                        NpcV131FieldDiffs {
                            edid: Same,
                            obnd: Same,
                            acbs: Same,
                            aidt: Same,
                            data: Same,
                            dnam: Same
                        }
                    );
                    let (
                        TypedVersionPayload::NpcV131 {
                            decoded_body_bytes: 808,
                            fields: lf,
                            ..
                        },
                        TypedVersionPayload::NpcV131 {
                            decoded_body_bytes: 843,
                            ..
                        },
                    ) = (&cmp.sides[0].payload, &cmp.sides[1].payload)
                    else {
                        panic!()
                    };
                    assert_eq!(lf.edid().text_utf8(), Some("WorkshopTurretLaser"));
                    totals.saw_19a7f2 = true;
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

pub(super) fn run_installed_npc_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut totals = ScanTotals::default();
    scan_session(
        &root,
        &["Fallout4.esm"],
        &["fallout4.esm"],
        false,
        &mut totals,
    );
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
        false,
        &mut totals,
    );
    scan_session(
        &root,
        &["Fallout4.esm", "SimSettlements.esm"],
        &["simsettlements.esm"],
        true,
        &mut totals,
    );
    assert_eq!(
        (totals.v131_total, totals.per_plugin, totals.legacy),
        (
            3_547,
            [2_023, 235, 38, 378, 2, 10, 691, 170],
            [1, 929, 62, 0]
        )
    );
    assert_eq!(
        totals
            .seen_v131
            .iter()
            .map(HashSet::len)
            .collect::<Vec<_>>(),
        vec![2_023, 235, 38, 378, 2, 10, 691, 170]
    );
    assert_eq!(
        totals
            .seen_legacy
            .iter()
            .map(HashSet::len)
            .collect::<Vec<_>>(),
        vec![1, 929, 62]
    );
    assert_eq!(
        totals
            .seen_physical
            .iter()
            .map(HashSet::len)
            .collect::<Vec<_>>(),
        vec![3_015, 235, 38, 378, 2, 10, 691, 170]
    );
    assert!(totals.saw_24a381 && totals.saw_19a7f2 && totals.saw_legacy == [true, true, true]);
}
