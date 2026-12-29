use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_regression_tests::zlib_stored_payload;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

fn clas_prps(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add((i as u8).wrapping_mul(5)))
        .collect()
}

fn clas_data(seed: u8) -> [u8; CLAS_DATA_BYTES] {
    let mut bytes = [0u8; CLAS_DATA_BYTES];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = seed.wrapping_add(i as u8);
    }
    bytes
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        sub(b"XXXX", &(data.len() as u32).to_le_bytes()),
        tag.as_slice().to_vec(),
        0u16.to_le_bytes().to_vec(),
        data.to_vec(),
    ]
    .concat()
}

#[test]
fn clas_same_key_override_diff_and_shared_budget() {
    let prps56 = clas_prps(CLAS_PRPS_LEN_56, 1);
    let prps64 = clas_prps(CLAS_PRPS_LEN_64, 2);
    let data_base = clas_data(0x10);
    let data_patch = clas_data(0x20);

    let base_800 = [
        sub(b"EDID", b"Combatant\0"),
        sub(b"FULL", &[0x11, 0x22, 0x33, 0x44]),
        sub(b"DESC", &[0x55, 0x66, 0x77, 0x88]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data_base),
    ]
    .concat();
    let patch_800 = [
        sub(b"EDID", b"Combatant"),
        sub(b"DESC", &[0x55, 0x66, 0x77, 0x88]),
        sub(b"PRPS", &prps64),
        sub(b"DATA", &data_patch),
    ]
    .concat();

    let base_801 = [
        sub(b"EDID", b"NoFull\0"),
        sub(b"DESC", &[0; 4]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data_base),
    ]
    .concat();
    let patch_801 = [
        sub(b"EDID", b"NoFull\0"),
        sub(b"FULL", &[0x01, 0x00, 0x00, 0x00]),
        sub(b"DESC", &[0; 4]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data_base),
    ]
    .concat();

    let both_absent = [
        sub(b"EDID", b"SameClass\0"),
        sub(b"DESC", &[0xAA, 0xBB, 0xCC, 0xDD]),
        sub(b"PRPS", &prps64),
        sub(b"DATA", &data_base),
    ]
    .concat();

    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(
                    ck_format::FILE_FLAG_ESM | ck_format::FILE_FLAG_LOCALIZED,
                    3,
                    &[],
                ),
                group(
                    b"CLAS",
                    &[
                        record(b"CLAS", 0x800, 0, &base_800),
                        record(b"CLAS", 0x801, 0, &base_801),
                        record(b"CLAS", 0x802, 0, &both_absent),
                    ],
                ),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 3, &[b"Base.esm\0"]),
                group(
                    b"CLAS",
                    &[
                        record(b"CLAS", 0x800, 0, &patch_800),
                        record(b"CLAS", 0x801, 0, &patch_801),
                        record(b"CLAS", 0x802, 0, &both_absent),
                    ],
                ),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();

    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x800)
        .unwrap();
    let winner = doc.inspect_typed_selection(&rev, &sel).unwrap();
    assert!(winner.read_only);
    assert_eq!(
        winner.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    assert_eq!(winner.winner_internal_version, Some(131));
    assert_eq!(winner.winner_plugin_localized, Some(false));
    let TypedInspectionPayload::ClasV131 {
        fields,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        total_subrecords,
        ..
    } = winner.payload
    else {
        panic!()
    };
    assert_eq!(total_subrecords, 4);
    assert_eq!(total_opaque_fields, 0);
    assert!(!opaque_fields_truncated);
    assert!(opaque_fields.is_empty());
    assert_eq!(fields.edid.raw_bytes(), b"Combatant");
    assert!(fields.full.is_none());
    assert_eq!(fields.desc.raw_u32(), 0x8877_6655);
    assert_eq!(fields.prps.raw_bytes(), prps64.as_slice());
    assert_eq!(fields.data.raw_bytes(), &data_patch);

    let base = doc
        .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
        .unwrap();
    assert!(base.version.provenance.plugin_localized);
    assert!(!base.version.provenance.is_winner);
    let TypedVersionPayload::ClasV131 {
        fields: base_fields,
        ..
    } = &base.version.payload
    else {
        panic!()
    };
    assert_eq!(base_fields.full.unwrap().raw_u32(), 0x4433_2211);
    assert_eq!(base_fields.prps.raw_bytes(), prps56.as_slice());

    let pair = [
        VersionSelector::Handle(base.version.provenance.handle),
        VersionSelector::Index(1),
    ];
    let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
    assert!(!cmp.full_record_equality_claimed);
    assert!(cmp.sides[0].provenance.plugin_localized);
    assert!(!cmp.sides[1].provenance.plugin_localized);
    assert!(cmp.sides[1].provenance.is_winner);
    use TypedFieldDifference::*;
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::ClasV131 {
            fields: ClasV131FieldDiffs {
                edid: DifferentValue,
                full: RemovedOnRight,
                desc: Same,
                prps: DifferentValue,
                data: DifferentValue,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    ));
    let exact = size_of::<TypedVersionComparison>()
        + 10
        + 9
        + base_fields.prps.allocated_bytes()
        + fields.prps.allocated_bytes();
    assert_eq!(cmp.result_bytes, exact);
    doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
        .unwrap();
    assert!(matches!(
        doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact
    ));

    let sel_801 = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let cmp_801 = doc
        .compare_typed_versions(
            &rev,
            &sel_801,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cmp_801.outcome,
        TypedVersionCompareOutcome::ClasV131 {
            fields: ClasV131FieldDiffs {
                edid: Same,
                full: AddedOnRight,
                desc: Same,
                prps: Same,
                data: Same,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    ));

    let sel_802 = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x802)
        .unwrap();
    let cmp_802 = doc
        .compare_typed_versions(
            &rev,
            &sel_802,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!cmp_802.full_record_equality_claimed);
    assert!(matches!(
        cmp_802.outcome,
        TypedVersionCompareOutcome::ClasV131 {
            fields: ClasV131FieldDiffs {
                edid: Same,
                full: BothAbsent,
                desc: Same,
                prps: Same,
                data: Same,
            },
            any_known_field_different: false,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    ));

    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
    assert!(doc.current_selection().unwrap().is_none());
}

#[test]
fn clas_same_width_prps_last_byte_and_full_desc_both_present_diff() {
    let (p56a, mut p56b) = (clas_prps(56, 7), clas_prps(56, 7));
    let (p64a, mut p64b) = (clas_prps(64, 9), clas_prps(64, 9));
    p56b[55] ^= 1;
    p64b[63] ^= 0x80;
    let data = clas_data(0x30);
    let rec = |id, edid: &[u8], f, d, prps: &[u8]| {
        let body = [
            sub(b"EDID", edid),
            sub(b"FULL", &[f; 4]),
            sub(b"DESC", &[d; 4]),
            sub(b"PRPS", prps),
            sub(b"DATA", &data),
        ]
        .concat();
        record(b"CLAS", id, 0, &body)
    };
    let mk = |name, flags, m: &[&[u8]], act, recs: &[Vec<u8>]| {
        PluginInput::from_memory(
            name,
            [tes4(flags, 2, m), group(b"CLAS", recs)].concat(),
            act,
        )
    };
    let r0 = [
        rec(0x820, b"C56\0", 1, 2, &p56a),
        rec(0x821, b"C64\0", 3, 4, &p64a),
    ];
    let r1 = [
        rec(0x820, b"C56\0", 1, 2, &p56b),
        rec(0x821, b"C64\0", 9, 8, &p64b),
    ];
    let doc = open_doc(vec![
        mk("Base.esm", ck_format::FILE_FLAG_ESM, &[], false, &r0),
        mk("Patch.esp", 0, &[b"Base.esm\0"], true, &r1),
    ]);
    let rev = doc.revision();
    use TypedFieldDifference::*;
    let pair = [VersionSelector::Index(0), VersionSelector::Index(1)];
    for (id, full, desc) in [(0x820, Same, Same), (0x821, DifferentValue, DifferentValue)] {
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
        let exp = ClasV131FieldDiffs {
            edid: Same,
            full,
            desc,
            prps: DifferentValue,
            data: Same,
        };
        assert!(matches!(
            cmp.outcome,
            TypedVersionCompareOutcome::ClasV131 {
                fields,
                any_known_field_different: true,
                ..
            } if fields == exp
        ));
    }
}

#[test]
fn clas_unproven_versions_malformed_incompatible_and_body_cap() {
    let prps56 = clas_prps(CLAS_PRPS_LEN_56, 3);
    let data = clas_data(7);
    let valid = [
        sub(b"EDID", b"ClsOk\0"),
        sub(b"FULL", &[1, 2, 3, 4]),
        sub(b"DESC", &[5, 6, 7, 8]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data),
    ]
    .concat();
    let comp_payload = zlib_stored_payload(&valid);
    let over_1m = xxxx_sub(b"DATA", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(over_1m.len() as u64, MAX_TYPED_BODY_BYTES + 1);

    let base_bytes = [
        tes4(ck_format::FILE_FLAG_ESM, 15, &[]),
        group(
            b"CLAS",
            &[
                record_ver(b"CLAS", 0x800, 0, 130, &sub(b"DATA", &[0; 3])),
                record(
                    b"CLAS",
                    0x801,
                    ck_format::RECORD_FLAG_COMPRESSED,
                    &comp_payload,
                ),
                record(
                    b"CLAS",
                    0x802,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"EDID", b"B\0"),
                        sub(b"DESC", &[1; 4]),
                        sub(b"PRPS", &prps56),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x803,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"FULL", &[1; 3]),
                        sub(b"DESC", &[1; 4]),
                        sub(b"PRPS", &prps56),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x804,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DESC", &[1; 5]),
                        sub(b"PRPS", &prps56),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x805,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DESC", &[1; 4]),
                        sub(b"PRPS", &[0; 60]),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x806,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DESC", &[1; 4]),
                        sub(b"PRPS", &prps56),
                        sub(b"DATA", &[0; 7]),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x807,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DESC", &[1; 4]),
                        xxxx_sub(b"PRPS", &prps56),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x808,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DESC", &[1; 4]),
                        sub(b"PRPS", &prps56),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x809,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DESC", &[1; 4]),
                        sub(b"FULL", &[1; 4]),
                        sub(b"PRPS", &prps56),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(
                    b"CLAS",
                    0x80A,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"FULL", &[1; 4]),
                        sub(b"DESC", &[1; 4]),
                        sub(b"PRPS", &prps56),
                        sub(b"DATA", &data),
                        sub(b"ZZZZ", &[0; 4]),
                    ]
                    .concat(),
                ),
                record(b"CLAS", 0x80B, 0, &over_1m),
                record(b"CLAS", 0x80C, 0, &valid),
            ],
        ),
    ]
    .concat();
    let patch_bytes = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(b"CLAS", &[record(b"CLAS", 0x800, 0, &valid)]),
        group(
            b"FACT",
            &[record(
                b"FACT",
                0x80C,
                0,
                &[sub(b"EDID", b"Cross\0"), sub(b"DATA", &[0; 4])].concat(),
            )],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base_bytes, false),
        PluginInput::from_memory("Patch.esp", patch_bytes, true),
    ]);
    let rev = doc.revision();

    let sel_ver = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x800)
        .unwrap();
    let old_ver = doc
        .inspect_typed_version(&rev, &sel_ver, VersionSelector::Index(0))
        .unwrap();
    assert!(matches!(
        old_ver.version.payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type,
            internal_version: 130,
            supported_version: 131,
            ..
        }) if record_type.0 == *b"CLAS"
    ));
    let cmp_ver = doc
        .compare_typed_versions(
            &rev,
            &sel_ver,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cmp_ver.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));

    let comp = doc.inspect_typed_by_key(&rev, "Base.esm", 0x801).unwrap();
    assert_eq!(comp.winner_is_compressed, Some(true));
    let TypedInspectionPayload::ClasV131 { fields, .. } = comp.payload else {
        panic!()
    };
    assert_eq!(fields.edid.framing.offset, TypedFieldOffset::DecodedBody(6));
    assert_eq!(fields.prps.raw_bytes(), prps56.as_slice());

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x802),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::DuplicateField { tag, subrecord_index: 1, .. },
            ..
        })) if tag.0 == *b"EDID"
    ));
    for (id, expected_tag, expected_w, actual_w) in [
        (0x803u32, *b"FULL", 4u64, 3u64),
        (0x804, *b"DESC", 4, 5),
        (0x805, *b"PRPS", 56, 60),
        (0x806, *b"DATA", 8, 7),
    ] {
        assert!(matches!(
            doc.inspect_typed_by_key(&rev, "Base.esm", id),
            Err(Error::MalformedRecord(TypedRecordError {
                kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected, actual, .. },
                ..
            })) if tag.0 == expected_tag && expected == expected_w && actual == actual_w
        ));
    }

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x807),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::UnsupportedClasLayout {
                tag,
                subrecord_index: Some(2),
                offset: Some(_),
                reason: "extended_size_not_supported",
            },
            ..
        })) if tag.0 == *b"PRPS"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x808),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::UnsupportedClasLayout {
                tag,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            },
            ..
        })) if tag.0 == *b"DATA"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x809),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::UnsupportedClasLayout {
                tag,
                subrecord_index: Some(1),
                offset: Some(_),
                reason: "unexpected_subrecord_order",
            },
            ..
        })) if tag.0 == *b"DESC"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x80A),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::UnsupportedClasLayout {
                tag,
                subrecord_index: Some(5),
                offset: Some(_),
                reason: "unexpected_subrecord_tag",
            },
            ..
        })) if tag.0 == *b"ZZZZ"
    ));

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x80B),
        Err(Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes as u64 == MAX_TYPED_BODY_BYTES + 1
            && budget_bytes as u64 == MAX_TYPED_BODY_BYTES
    ));

    let cross_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x80C)
        .unwrap();
    let cross_cmp = doc
        .compare_typed_versions(
            &rev,
            &cross_sel,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cross_cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type,
                right_type,
                ..
            }
        ) if left_type.0 == *b"CLAS" && right_type.0 == *b"FACT"
    ));

    let clas_handle = doc.find_form("Base.esm", 0x801).unwrap();
    assert!(matches!(
        doc.set_fact_data(&rev, clas_handle, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and six DLC masters"]
fn installed_clas_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let plugins = [
        "Fallout4.esm",
        "DLCRobot.esm",
        "DLCworkshop01.esm",
        "DLCCoast.esm",
        "DLCworkshop02.esm",
        "DLCworkshop03.esm",
        "DLCNukaWorld.esm",
    ]
    .into_iter()
    .map(|name| PluginInput::from_file(root.join(name), false).unwrap())
    .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let query = CatalogQuery {
        record_type: Some(FourCc(*b"CLAS")),
        ..Default::default()
    };
    let mut cursor = None;
    let mut physical_versions = 0usize;
    let mut fallout4_count = 0usize;
    let mut nukaworld_count = 0usize;
    let mut other_count = 0usize;
    let mut with_full = 0usize;
    let mut without_full = 0usize;
    let mut prps_56 = 0usize;
    let mut prps_64 = 0usize;
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
            assert!(winner.read_only);
            assert_eq!(winner.winner_internal_version, Some(131));
            assert_eq!(winner.winner_is_compressed, Some(false));
            assert!(winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
            let TypedInspectionPayload::ClasV131 {
                fields: winner_fields,
                ..
            } = winner.payload
            else {
                panic!("{row:?}")
            };
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            for idx in 0..row.version_count {
                let v = VersionSelector::Index(idx);
                let side = doc.inspect_typed_version(&rev, &sel, v).unwrap().version;
                assert_eq!(side.provenance.internal_version, 131);
                assert!(!side.provenance.is_compressed);
                match side.provenance.plugin_name.as_str() {
                    "fallout4.esm" => fallout4_count += 1,
                    "dlcnukaworld.esm" => nukaworld_count += 1,
                    _ => other_count += 1,
                }
                let TypedVersionPayload::ClasV131 {
                    decoded_body_bytes,
                    total_subrecords,
                    fields,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated,
                } = side.payload
                else {
                    panic!("{row:?} idx={idx}")
                };
                assert!((103..=127).contains(&decoded_body_bytes));
                assert_eq!(total_opaque_fields, 0);
                assert!(opaque_fields.is_empty());
                assert!(!opaque_fields_truncated);
                assert_eq!(fields.edid.framing.subrecord_index, 0);
                assert!(!fields.edid.framing.extended_size);
                assert!((6..=19).contains(&fields.edid.raw_bytes().len()));
                assert!(fields.edid.nul_terminated() && !fields.edid.has_interior_nul());
                if let Some(full) = fields.full {
                    with_full += 1;
                    assert_eq!(total_subrecords, 5);
                    assert_eq!(full.framing.subrecord_index, 1);
                    assert_eq!(full.framing.data_len, 4);
                    assert!(!full.framing.extended_size);
                    assert_eq!(fields.desc.framing.subrecord_index, 2);
                    assert_eq!(fields.prps.framing.subrecord_index, 3);
                    assert_eq!(fields.data.framing.subrecord_index, 4);
                } else {
                    without_full += 1;
                    assert_eq!(total_subrecords, 4);
                    assert_eq!(fields.desc.framing.subrecord_index, 1);
                    assert_eq!(fields.prps.framing.subrecord_index, 2);
                    assert_eq!(fields.data.framing.subrecord_index, 3);
                }
                assert_eq!(fields.desc.framing.data_len, 4);
                assert!(!fields.desc.framing.extended_size);
                assert!(!fields.prps.framing.extended_size);
                match fields.prps.raw_bytes().len() {
                    CLAS_PRPS_LEN_56 => prps_56 += 1,
                    CLAS_PRPS_LEN_64 => prps_64 += 1,
                    other => panic!("unexpected PRPS width {other}"),
                }
                assert_eq!(fields.data.framing.data_len, CLAS_DATA_BYTES as u64);
                assert!(!fields.data.framing.extended_size);
                if side.provenance.is_winner {
                    assert_eq!(winner_fields, fields);
                }
                let expected_full_diff = if fields.full.is_some() {
                    TypedFieldDifference::Same
                } else {
                    TypedFieldDifference::BothAbsent
                };
                let cmp = doc.compare_typed_versions(&rev, &sel, [v, v]).unwrap();
                assert!(cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                assert!(!cmp.full_record_equality_claimed);
                assert!(matches!(
                    cmp.outcome,
                    TypedVersionCompareOutcome::ClasV131 {
                        fields: ClasV131FieldDiffs {
                            edid: TypedFieldDifference::Same,
                            full,
                            desc: TypedFieldDifference::Same,
                            prps: TypedFieldDifference::Same,
                            data: TypedFieldDifference::Same,
                        },
                        any_known_field_different: false,
                        left_opaque_fields: 0,
                        right_opaque_fields: 0,
                        opaque_fields_compared: false,
                    } if full == expected_full_diff
                ));
                physical_versions += 1;
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(physical_versions, 32);
    assert_eq!(fallout4_count, 31);
    assert_eq!(nukaworld_count, 1);
    assert_eq!(other_count, 0);
    assert_eq!(with_full, 31);
    assert_eq!(without_full, 1);
    assert_eq!(prps_56, 30);
    assert_eq!(prps_64, 2);
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
