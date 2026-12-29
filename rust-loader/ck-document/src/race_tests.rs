use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_regression_tests::{
    zlib_fixed_deflate_prefix_and_zeros, zlib_stored_payload,
};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

fn race_data(seed: u8) -> [u8; RACE_DATA_BYTES] {
    let mut bytes = [0u8; RACE_DATA_BYTES];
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

fn zlib_stored_large(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 64);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01]);
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    let mut offset = 0usize;
    loop {
        let remaining = body.len() - offset;
        let chunk_len = remaining.min(u16::MAX as usize);
        let is_final = offset + chunk_len == body.len();
        out.push(u8::from(is_final));
        let len16 = chunk_len as u16;
        out.extend_from_slice(&len16.to_le_bytes());
        out.extend_from_slice(&(!len16).to_le_bytes());
        let chunk = &body[offset..offset + chunk_len];
        out.extend_from_slice(chunk);
        for &b in chunk {
            s1 = (s1 + u32::from(b)) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        offset += chunk_len;
        if is_final {
            break;
        }
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

#[test]
fn race_same_key_override_diff_and_shared_budget() {
    let data_base = race_data(1);
    let data_patch = race_data(2);
    let base_body = [
        sub(b"EDID", b"HumanRace\0"),
        sub(b"FULL", &[1; 4]),
        sub(b"DATA", &data_base),
        sub(b"BOD2", &[0x11, 0x22, 0x33, 0x44]),
        sub(b"PNAM", &[0; 4]),
        sub(b"ATKD", &[0xAA; 44]),
    ]
    .concat();
    let patch_body = [
        sub(b"ATKD", &[0xBB; 44]),
        sub(b"UNAM", &[0x55, 0x66, 0x77, 0x88]),
        sub(b"BOD2", &[0x11, 0x22, 0x33, 0x44]),
        sub(b"DATA", &data_patch),
        sub(b"EDID", b"HumanRace"),
    ]
    .concat();
    let same_base = [
        sub(b"EDID", b"Same\0"),
        sub(b"DATA", &data_base),
        sub(b"BOD2", &[0; 4]),
        sub(b"PNAM", &[1; 4]),
        sub(b"UNAM", &[2; 4]),
        sub(b"FULL", &[1; 4]),
    ]
    .concat();
    let same_patch = [
        sub(b"UNAM", &[2; 4]),
        sub(b"PNAM", &[1; 4]),
        sub(b"BOD2", &[0; 4]),
        sub(b"DATA", &data_base),
        sub(b"EDID", b"Same\0"),
        sub(b"DESC", &[9; 4]),
    ]
    .concat();
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(
                    ck_format::FILE_FLAG_ESM | ck_format::FILE_FLAG_LOCALIZED,
                    2,
                    &[],
                ),
                group(
                    b"RACE",
                    &[
                        record(b"RACE", 0x800, 0, &base_body),
                        record(b"RACE", 0x801, 0, &same_base),
                    ],
                ),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 2, &[b"Base.esm\0"]),
                group(
                    b"RACE",
                    &[
                        record(b"RACE", 0x800, 0, &patch_body),
                        record(b"RACE", 0x801, 0, &same_patch),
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
    let TypedInspectionPayload::RaceV131 {
        fields,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    } = winner.payload
    else {
        panic!()
    };
    assert_eq!(fields.edid.as_ref().unwrap().raw_bytes(), b"HumanRace");
    assert_eq!(fields.data.as_ref().unwrap().raw_bytes(), &data_patch);
    assert_eq!(fields.bod2.unwrap().raw_u32(), 0x44332211);
    assert!(fields.pnam.is_none());
    assert_eq!(fields.unam.unwrap().raw_u32(), 0x88776655);
    assert_eq!(total_opaque_fields, 1);
    assert!(!opaque_fields_truncated);
    assert_eq!(opaque_fields.len(), 1);

    let base = doc
        .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
        .unwrap();
    assert!(base.version.provenance.plugin_localized);
    assert!(!base.version.provenance.is_winner);
    let pair = [
        VersionSelector::Handle(base.version.provenance.handle),
        VersionSelector::Index(1),
    ];
    let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
    assert!(!cmp.full_record_equality_claimed);
    assert!(cmp.sides[1].provenance.is_winner);
    use TypedFieldDifference::*;
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::RaceV131 {
            fields: RaceV131FieldDiffs {
                edid: DifferentValue,
                data: DifferentValue,
                bod2: Same,
                pnam: RemovedOnRight,
                unam: AddedOnRight,
            },
            any_known_field_different: true,
            left_opaque_fields: 2,
            right_opaque_fields: 1,
            opaque_fields_compared: false,
        }
    ));
    let exact = size_of::<TypedVersionComparison>()
        + 10
        + 9
        + 2 * RACE_DATA_BYTES
        + 3 * size_of::<TypedOpaqueField>();
    assert_eq!(cmp.result_bytes, exact);
    doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
        .unwrap();
    assert!(matches!(
        doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact
    ));

    let same_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let same_cmp = doc
        .compare_typed_versions(
            &rev,
            &same_sel,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!same_cmp.full_record_equality_claimed);
    assert!(matches!(
        same_cmp.outcome,
        TypedVersionCompareOutcome::RaceV131 {
            fields: RaceV131FieldDiffs {
                edid: Same,
                data: Same,
                bod2: Same,
                pnam: Same,
                unam: Same,
            },
            any_known_field_different: false,
            left_opaque_fields: 1,
            right_opaque_fields: 1,
            opaque_fields_compared: false,
        }
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
    assert!(doc.current_selection().unwrap().is_none());
}

#[test]
fn race_unproven_versions_malformed_incompatible_and_streaming_cap() {
    let data = race_data(9);
    let comp_body = [
        sub(b"EDID", b"CompRace\0"),
        xxxx_sub(b"DATA", &data),
        sub(b"BOD2", &[1; 4]),
        sub(b"PNAM", &[2; 4]),
        sub(b"UNAM", &[3; 4]),
    ]
    .concat();
    let comp_payload = zlib_stored_payload(&comp_body);

    let mut big_body = [
        sub(b"EDID", b"BigRace\0"),
        sub(b"DATA", &data),
        sub(b"BOD2", &[0; 4]),
        sub(b"PNAM", &[0; 4]),
        sub(b"UNAM", &[0; 4]),
    ]
    .concat();
    big_body.extend(sub(b"MNAM", &[]).repeat(31_239 - 5));
    let over_cap_body = sub(b"MNAM", &[]).repeat(MAX_TYPED_RACE_SUBRECORDS + 1);

    let base_bytes = [
        tes4(ck_format::FILE_FLAG_ESM, 8, &[]),
        group(
            b"RACE",
            &[
                record_ver(b"RACE", 0x800, 0, 130, &sub(b"DATA", &[0; 3])),
                record(
                    b"RACE",
                    0x801,
                    0,
                    &[sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat(),
                ),
                record(b"RACE", 0x802, 0, &sub(b"DATA", &[0; 199])),
                record(b"RACE", 0x803, 0, &sub(b"BOD2", &[0; 3])),
                record(
                    b"RACE",
                    0x804,
                    ck_format::RECORD_FLAG_COMPRESSED,
                    &comp_payload,
                ),
                record(b"RACE", 0x805, 0, &big_body),
                record(b"RACE", 0x806, 0, &over_cap_body),
                record(b"RACE", 0x807, 0, &sub(b"EDID", b"Cross\0")),
            ],
        ),
    ]
    .concat();
    let patch_bytes = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(
            b"RACE",
            &[record(b"RACE", 0x800, 0, &sub(b"EDID", b"Ok\0"))],
        ),
        group(
            b"FACT",
            &[record(
                b"FACT",
                0x807,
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
        }) if record_type.0 == *b"RACE"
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

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x801),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::DuplicateField { tag, subrecord_index: 1, .. },
            ..
        })) if tag.0 == *b"EDID"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x802),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected: 200, actual: 199, .. },
            ..
        })) if tag.0 == *b"DATA"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x803),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected: 4, actual: 3, .. },
            ..
        })) if tag.0 == *b"BOD2"
    ));

    let comp = doc.inspect_typed_by_key(&rev, "Base.esm", 0x804).unwrap();
    assert_eq!(comp.winner_is_compressed, Some(true));
    let TypedInspectionPayload::RaceV131 { fields, .. } = comp.payload else {
        panic!()
    };
    assert_eq!(
        fields.edid.unwrap().framing.offset,
        TypedFieldOffset::DecodedBody(6)
    );
    let comp_data = fields.data.unwrap();
    assert!(comp_data.framing.extended_size);
    assert_eq!(comp_data.raw_bytes(), &data);

    let big = doc.inspect_typed_by_key(&rev, "Base.esm", 0x805).unwrap();
    let TypedInspectionPayload::RaceV131 {
        total_subrecords,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    } = big.payload
    else {
        panic!()
    };
    assert_eq!(total_subrecords, 31_239);
    assert_eq!(opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert_eq!(total_opaque_fields, 31_239 - 5);
    assert!(opaque_fields_truncated);

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x806),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::SubrecordCountLimitExceeded { limit },
            ..
        })) if limit == MAX_TYPED_RACE_SUBRECORDS
    ));

    let cross_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x807)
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
        ) if left_type.0 == *b"RACE" && right_type.0 == *b"FACT"
    ));

    let race_handle = doc.find_form("Base.esm", 0x805).unwrap();
    assert!(matches!(
        doc.set_fact_data(&rev, race_handle, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn race_body_cap_regression_non_race_unchanged_and_document_malformed() {
    let data = race_data(5);
    let mut observed = [
        sub(b"EDID", b"HumanRaceSubGraphData\0"),
        sub(b"DATA", &data),
        sub(b"BOD2", &[1; 4]),
        sub(b"PNAM", &[2; 4]),
        sub(b"UNAM", &[3; 4]),
    ]
    .concat();
    let pad = sub(b"MNAM", &[0u8; 29]);
    observed.reserve(1_104_177 - observed.len());
    for _ in 0..31_233 {
        observed.extend_from_slice(&pad);
    }
    observed.extend_from_slice(&sub(b"ATKD", &vec![0u8; 10_752]));
    assert_eq!(observed.len(), 1_104_177);

    let exact_2m = xxxx_sub(b"ATKD", &vec![0u8; MAX_TYPED_RACE_BODY_BYTES as usize - 16]);
    assert_eq!(exact_2m.len() as u64, MAX_TYPED_RACE_BODY_BYTES);
    let over_2m = xxxx_sub(b"ATKD", &vec![0u8; MAX_TYPED_RACE_BODY_BYTES as usize - 15]);
    assert_eq!(over_2m.len() as u64, MAX_TYPED_RACE_BODY_BYTES + 1);
    let over_2m_comp = zlib_stored_large(&over_2m);
    let short_comp_declared_over_2m =
        zlib_fixed_deflate_prefix_and_zeros(&over_2m[..16], over_2m.len() - 16);
    assert!(((short_comp_declared_over_2m.len() - 4) as u64) < MAX_TYPED_RACE_BODY_BYTES);
    let non_race_over_1m = xxxx_sub(b"XNAM", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(non_race_over_1m.len() as u64, MAX_TYPED_BODY_BYTES + 1);

    let dup_data = [sub(b"DATA", &data), sub(b"DATA", &data)].concat();
    let dup_bod2 = [sub(b"BOD2", &[0; 4]), sub(b"BOD2", &[1; 4])].concat();
    let dup_pnam = [sub(b"PNAM", &[0; 4]), sub(b"PNAM", &[1; 4])].concat();
    let dup_unam = [sub(b"UNAM", &[0; 4]), sub(b"UNAM", &[1; 4])].concat();
    let bad_data_201 = sub(b"DATA", &[0; 201]);
    let bad_bod2_5 = sub(b"BOD2", &[0; 5]);
    let bad_pnam_3 = sub(b"PNAM", &[0; 3]);
    let bad_pnam_5 = sub(b"PNAM", &[0; 5]);
    let bad_unam_3 = sub(b"UNAM", &[0; 3]);
    let bad_unam_5 = sub(b"UNAM", &[0; 5]);

    let bytes = [
        tes4(ck_format::FILE_FLAG_ESM, 16, &[]),
        group(
            b"RACE",
            &[
                record(b"RACE", 0x900, 0, &observed),
                record(b"RACE", 0x901, 0, &exact_2m),
                record(b"RACE", 0x902, 0, &over_2m),
                record(
                    b"RACE",
                    0x903,
                    ck_format::RECORD_FLAG_COMPRESSED,
                    &over_2m_comp,
                ),
                record(
                    b"RACE",
                    0x904,
                    ck_format::RECORD_FLAG_COMPRESSED,
                    &short_comp_declared_over_2m,
                ),
                record(b"RACE", 0x910, 0, &dup_data),
                record(b"RACE", 0x911, 0, &dup_bod2),
                record(b"RACE", 0x912, 0, &dup_pnam),
                record(b"RACE", 0x913, 0, &dup_unam),
                record(b"RACE", 0x914, 0, &bad_data_201),
                record(b"RACE", 0x915, 0, &bad_bod2_5),
                record(b"RACE", 0x916, 0, &bad_pnam_3),
                record(b"RACE", 0x917, 0, &bad_pnam_5),
                record(b"RACE", 0x918, 0, &bad_unam_3),
                record(b"RACE", 0x919, 0, &bad_unam_5),
            ],
        ),
        group(b"FACT", &[record(b"FACT", 0x920, 0, &non_race_over_1m)]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Cap.esm", bytes, false)]);
    let rev = doc.revision();

    let sel_obs = doc
        .resolve_selection_by_key(&rev, "Cap.esm", 0x900)
        .unwrap();
    let w_obs = doc.inspect_typed_selection(&rev, &sel_obs).unwrap();
    assert!(w_obs.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    assert!(matches!(
        w_obs.payload,
        TypedInspectionPayload::RaceV131 {
            decoded_body_bytes: 1_104_177,
            total_subrecords: 31_239,
            opaque_fields_truncated: true,
            ..
        }
    ));
    let v_obs = doc
        .inspect_typed_version(&rev, &sel_obs, VersionSelector::Index(0))
        .unwrap();
    assert!(v_obs.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    assert!(matches!(
        v_obs.version.payload,
        TypedVersionPayload::RaceV131 {
            decoded_body_bytes: 1_104_177,
            total_subrecords: 31_239,
            opaque_fields_truncated: true,
            ..
        }
    ));
    let c_obs = doc
        .compare_typed_versions(
            &rev,
            &sel_obs,
            [VersionSelector::Index(0), VersionSelector::Index(0)],
        )
        .unwrap();
    assert!(c_obs.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    assert!(matches!(
        c_obs.outcome,
        TypedVersionCompareOutcome::RaceV131 {
            any_known_field_different: false,
            opaque_fields_compared: false,
            ..
        }
    ));

    let sel_2m = doc
        .resolve_selection_by_key(&rev, "Cap.esm", 0x901)
        .unwrap();
    let w_2m = doc.inspect_typed_selection(&rev, &sel_2m).unwrap();
    assert!(w_2m.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    assert!(matches!(
        w_2m.payload,
        TypedInspectionPayload::RaceV131 {
            decoded_body_bytes,
            ..
        } if decoded_body_bytes == MAX_TYPED_RACE_BODY_BYTES
    ));
    doc.compare_typed_versions(
        &rev,
        &sel_2m,
        [VersionSelector::Index(0), VersionSelector::Index(0)],
    )
    .unwrap();

    for (id, expected_req) in [
        (0x902u32, MAX_TYPED_RACE_BODY_BYTES + 1),
        (0x903, (over_2m_comp.len() - 4) as u64),
        (0x904, MAX_TYPED_RACE_BODY_BYTES + 1),
    ] {
        let sel = doc.resolve_selection_by_key(&rev, "Cap.esm", id).unwrap();
        fn expected_err<T>(res: Result<T, Error>, expected_req: u64) -> bool {
            matches!(
                res,
                Err(Error::ResultBudgetExceeded {
                    requested_bytes,
                    budget_bytes,
                }) if requested_bytes as u64 == expected_req
                    && budget_bytes as u64 == MAX_TYPED_RACE_BODY_BYTES
            )
        }
        assert!(expected_err(
            doc.inspect_typed_selection(&rev, &sel),
            expected_req
        ));
        assert!(expected_err(
            doc.inspect_typed_version(&rev, &sel, VersionSelector::Index(0)),
            expected_req
        ));
        assert!(expected_err(
            doc.compare_typed_versions(
                &rev,
                &sel,
                [VersionSelector::Index(0), VersionSelector::Index(0)]
            ),
            expected_req
        ));
    }

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Cap.esm", 0x920),
        Err(Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes as u64 == MAX_TYPED_BODY_BYTES + 1
            && budget_bytes as u64 == MAX_TYPED_BODY_BYTES
    ));

    for (id, expected_tag) in [
        (0x910u32, *b"DATA"),
        (0x911, *b"BOD2"),
        (0x912, *b"PNAM"),
        (0x913, *b"UNAM"),
    ] {
        let sel = doc.resolve_selection_by_key(&rev, "Cap.esm", id).unwrap();
        assert!(matches!(
            doc.inspect_typed_selection(&rev, &sel),
            Err(Error::MalformedRecord(TypedRecordError {
                kind: TypedRecordErrorKind::DuplicateField { tag, subrecord_index: 1, .. },
                ..
            })) if tag.0 == expected_tag
        ));
        assert!(matches!(
            doc.compare_typed_versions(
                &rev,
                &sel,
                [VersionSelector::Index(0), VersionSelector::Index(0)]
            ),
            Err(Error::MalformedRecord(TypedRecordError {
                kind: TypedRecordErrorKind::DuplicateField { tag, subrecord_index: 1, .. },
                ..
            })) if tag.0 == expected_tag
        ));
    }

    for (id, expected_tag, expected_w, actual_w) in [
        (0x914u32, *b"DATA", 200u64, 201u64),
        (0x915, *b"BOD2", 4, 5),
        (0x916, *b"PNAM", 4, 3),
        (0x917, *b"PNAM", 4, 5),
        (0x918, *b"UNAM", 4, 3),
        (0x919, *b"UNAM", 4, 5),
    ] {
        let sel = doc.resolve_selection_by_key(&rev, "Cap.esm", id).unwrap();
        assert!(matches!(
            doc.inspect_typed_version(&rev, &sel, VersionSelector::Index(0)),
            Err(Error::MalformedRecord(TypedRecordError {
                kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected, actual, .. },
                ..
            })) if tag.0 == expected_tag && expected == expected_w && actual == actual_w
        ));
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and six DLC masters"]
fn installed_race_catalog_read_only() {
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
        record_type: Some(FourCc(*b"RACE")),
        ..Default::default()
    };
    let mut cursor = None;
    let mut physical_versions = 0usize;
    let mut max_subrecords = 0usize;
    let mut max_body_bytes = 0u64;
    let mut saw_subgraph_data = false;
    let mut truncated_any = false;
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
            assert!(winner.read_only);
            assert_eq!(winner.winner_internal_version, Some(131));
            assert!(winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
            let TypedInspectionPayload::RaceV131 {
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
                let TypedVersionPayload::RaceV131 {
                    decoded_body_bytes,
                    total_subrecords,
                    fields,
                    opaque_fields,
                    opaque_fields_truncated,
                    ..
                } = side.payload
                else {
                    panic!("{row:?} idx={idx}")
                };
                max_subrecords = max_subrecords.max(total_subrecords);
                max_body_bytes = max_body_bytes.max(decoded_body_bytes);
                truncated_any |= opaque_fields_truncated;
                assert!(opaque_fields.len() <= MAX_TYPED_OPAQUE_FIELDS);
                let edid = fields.edid.as_ref().unwrap();
                assert_eq!(edid.framing.subrecord_index, 0);
                assert!(edid.nul_terminated() && !edid.has_interior_nul());
                assert_eq!(
                    fields.data.as_ref().unwrap().framing.data_len,
                    RACE_DATA_BYTES as u64
                );
                assert!(fields.bod2.is_some() && fields.pnam.is_some() && fields.unam.is_some());
                if row.namespace.as_str() == "fallout4.esm" && row.local_id == 0x0016_6729 {
                    assert_eq!(edid.text_utf8(), Some("HumanRaceSubGraphData"));
                    assert_eq!(decoded_body_bytes, 1_104_177);
                    assert_eq!(total_subrecords, 31_239);
                    assert!(opaque_fields_truncated);
                    saw_subgraph_data = true;
                }
                if side.provenance.is_winner {
                    assert_eq!(winner_fields, fields);
                }
                let cmp = doc.compare_typed_versions(&rev, &sel, [v, v]).unwrap();
                assert!(cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                assert!(!cmp.full_record_equality_claimed);
                assert!(matches!(
                    cmp.outcome,
                    TypedVersionCompareOutcome::RaceV131 {
                        any_known_field_different: false,
                        opaque_fields_compared: false,
                        ..
                    }
                ));
                physical_versions += 1;
            }
            if row.version_count > 1 {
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
                assert!(cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                assert!(!cmp.full_record_equality_claimed);
                assert!(matches!(
                    cmp.outcome,
                    TypedVersionCompareOutcome::RaceV131 {
                        opaque_fields_compared: false,
                        ..
                    }
                ));
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(physical_versions, 110);
    assert_eq!(max_subrecords, 31_239);
    assert_eq!(max_body_bytes, 1_104_177);
    assert!(saw_subgraph_data);
    assert!(truncated_any);
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
