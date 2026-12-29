use crate::catalog_tests::{group, record, sub, tes4};
use crate::npc_tests::{xxxx_sub, zlib_deflate_payload};
use crate::typed_inspector_regression_tests::zlib_fixed_deflate_prefix_and_zeros;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, RECORD_FLAG_COMPRESSED};
use std::mem::size_of;

fn sample_bytes<const N: usize>(seed: u8) -> [u8; N] {
    std::array::from_fn(|i| seed.wrapping_add((i as u8).wrapping_mul(5)))
}

fn misc_body(edid: &[u8], seed: u8, extra_opaque: usize) -> Vec<u8> {
    let mut body = [
        sub(b"EDID", edid),
        sub(b"VMAD", &[0u8; 16]),
        sub(b"OBND", &sample_bytes::<MISC_OBND_BYTES>(seed)),
        sub(b"FULL", &[1, 2, 3, 4]),
    ]
    .concat();
    for _ in 0..extra_opaque {
        body.extend(sub(b"CVPA", &[0u8; 8]));
    }
    body.extend(sub(
        b"DATA",
        &sample_bytes::<MISC_DATA_BYTES>(seed.wrapping_add(1)),
    ));
    body.extend(sub(b"KWDA", &[0u8; 4]));
    body
}

#[test]
fn misc_override_cross_version_raw_same_compressed_and_shared_budget() {
    let base_800 = misc_body(b"CopperShipment\0", 1, 2);
    let patch_800 = misc_body(b"CopperShipmentB\0", 2, 4);
    let (same_base, same_patch) = (
        misc_body(b"SameMisc\0", 5, 1),
        misc_body(b"SameMisc\0", 5, 5),
    );
    assert_ne!(same_base.len(), same_patch.len());
    let leg_111 = misc_body(b"LegacySame\0", 7, 1);
    let v131_same_as_leg = misc_body(b"LegacySame\0", 7, 6);
    let leg_86 = misc_body(b"Legacy86\0", 3, 1);
    let leg_130 = misc_body(b"Legacy130\0", 4, 2);
    let comp_804 = zlib_deflate_payload(&misc_body(b"CompMisc\0", 9, 2));

    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 5, &[]),
                group(
                    b"MISC",
                    &[
                        record(b"MISC", 0x800, 0, &base_800),
                        record(b"MISC", 0x801, 0, &same_base),
                        record_ver(b"MISC", 0x802, 0, 111, &leg_111),
                        record_ver(b"MISC", 0x803, 0, 86, &leg_86),
                        record(b"MISC", 0x804, RECORD_FLAG_COMPRESSED, &comp_804),
                    ],
                ),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 4, &[b"Base.esm\0"]),
                group(
                    b"MISC",
                    &[
                        record(b"MISC", 0x800, 0, &patch_800),
                        record(b"MISC", 0x801, 0, &same_patch),
                        record(b"MISC", 0x802, 0, &v131_same_as_leg),
                        record_ver(b"MISC", 0x803, 0, 130, &leg_130),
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
    assert!(
        winner.read_only
            && winner.winner_internal_version == Some(131)
            && winner.winner_is_compressed == Some(false)
    );
    assert_eq!(
        winner.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    let TypedInspectionPayload::MiscV131 {
        decoded_body_bytes,
        fields,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    } = winner.payload
    else {
        panic!()
    };
    assert_eq!(
        (
            decoded_body_bytes,
            total_opaque_fields,
            opaque_fields_truncated
        ),
        (patch_800.len() as u64, 7, false)
    );
    assert_eq!(fields.edid().raw_bytes(), b"CopperShipmentB\0");
    assert!(matches!(
        fields.edid().framing.offset,
        TypedFieldOffset::SourceFile(_)
    ));
    assert_eq!(
        fields.obnd().raw_bytes(),
        &sample_bytes::<MISC_OBND_BYTES>(2)
    );
    assert_eq!(
        fields.data().raw_bytes(),
        &sample_bytes::<MISC_DATA_BYTES>(3)
    );

    let base = doc
        .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
        .unwrap();
    assert!(base.version.provenance.plugin_localized && !base.version.provenance.is_winner);
    let TypedVersionPayload::MiscV131 {
        fields: base_fields,
        opaque_fields: base_opaque,
        ..
    } = &base.version.payload
    else {
        panic!()
    };
    let pair = [
        VersionSelector::Handle(base.version.provenance.handle),
        VersionSelector::Index(1),
    ];
    let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
    assert!(!cmp.full_record_equality_claimed);
    use TypedFieldDifference::*;
    let TypedVersionCompareOutcome::MiscV131 {
        fields: df,
        any_known_field_different: true,
        left_opaque_fields: 5,
        right_opaque_fields: 7,
        opaque_fields_compared: false,
    } = cmp.outcome
    else {
        panic!()
    };
    assert_eq!(
        df,
        MiscV131FieldDiffs {
            edid: DifferentValue,
            obnd: DifferentValue,
            data: DifferentValue,
        }
    );
    let exact = size_of::<TypedVersionComparison>()
        + base_fields.allocated_bytes()
        + fields.allocated_bytes()
        + (base_opaque.capacity() + opaque_fields.capacity()) * size_of::<TypedOpaqueField>();
    assert_eq!(cmp.result_bytes, exact);
    doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
        .unwrap();
    assert!(
        matches!(doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1), Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact)
    );

    let sel_same = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let cmp_same = doc
        .compare_typed_versions(
            &rev,
            &sel_same,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!cmp_same.full_record_equality_claimed);
    assert!(matches!(
        cmp_same.outcome,
        TypedVersionCompareOutcome::MiscV131 {
            fields: MiscV131FieldDiffs {
                edid: Same,
                obnd: Same,
                data: Same,
            },
            any_known_field_different: false,
            left_opaque_fields: 4,
            right_opaque_fields: 8,
            opaque_fields_compared: false,
        }
    ));
    let (
        TypedVersionPayload::MiscV131 {
            decoded_body_bytes: ld,
            ..
        },
        TypedVersionPayload::MiscV131 {
            decoded_body_bytes: rd,
            ..
        },
    ) = (&cmp_same.sides[0].payload, &cmp_same.sides[1].payload)
    else {
        panic!()
    };
    assert_ne!(ld, rd);

    let sel_cross = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x802)
        .unwrap();
    let cmp_cross = doc
        .compare_typed_versions(
            &rev,
            &sel_cross,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(
        !cmp_cross.full_record_equality_claimed
            && cmp_cross.metadata_differences.internal_version
            && !cmp_cross.metadata_differences.same_version_handle
    );
    assert_eq!(
        (
            cmp_cross.sides[0].provenance.internal_version,
            cmp_cross.sides[1].provenance.internal_version
        ),
        (111, 131)
    );
    assert!(matches!(
        (&cmp_cross.sides[0].payload, &cmp_cross.sides[1].payload),
        (
            TypedVersionPayload::MiscLegacy { .. },
            TypedVersionPayload::MiscV131 { .. }
        )
    ));
    assert!(matches!(
        cmp_cross.outcome,
        TypedVersionCompareOutcome::MiscLegacy {
            fields: MiscFieldDiffs {
                edid: Same,
                obnd: Same,
                data: Same,
            },
            any_known_field_different: false,
            left_opaque_fields: 4,
            right_opaque_fields: 9,
            opaque_fields_compared: false,
        }
    ));

    let sel_leg = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x803)
        .unwrap();
    let w_leg = doc.inspect_typed_selection(&rev, &sel_leg).unwrap();
    assert_eq!(w_leg.winner_internal_version, Some(130));
    assert!(matches!(
        w_leg.payload,
        TypedInspectionPayload::MiscLegacy { .. }
    ));
    let cmp_leg = doc
        .compare_typed_versions(
            &rev,
            &sel_leg,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(cmp_leg.metadata_differences.internal_version);
    assert!(matches!(
        cmp_leg.outcome,
        TypedVersionCompareOutcome::MiscLegacy {
            any_known_field_different: true,
            opaque_fields_compared: false,
            ..
        }
    ));

    let comp = doc.inspect_typed_by_key(&rev, "Base.esm", 0x804).unwrap();
    assert_eq!(comp.winner_is_compressed, Some(true));
    let TypedInspectionPayload::MiscV131 { fields: cf, .. } = comp.payload else {
        panic!()
    };
    assert_eq!(cf.edid().framing.offset, TypedFieldOffset::DecodedBody(6));

    assert!(!doc.is_dirty() && doc.current_selection().unwrap().is_none());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn misc_unsupported_gaps_malformed_incompatible_and_body_cap() {
    let obnd = sample_bytes::<MISC_OBND_BYTES>(1);
    let data = sample_bytes::<MISC_DATA_BYTES>(2);
    let valid = misc_body(b"MiscOk\0", 1, 2);
    let bad_dummy = sub(b"OBND", &[0; 3]);
    let over_1m_hdr = [
        sub(b"XXXX", &((MAX_TYPED_BODY_BYTES as u32) - 15).to_le_bytes()),
        b"VMAD".to_vec(),
        0u16.to_le_bytes().to_vec(),
    ]
    .concat();
    let over_1m_comp =
        zlib_fixed_deflate_prefix_and_zeros(&over_1m_hdr, MAX_TYPED_BODY_BYTES as usize - 15);
    assert!((over_1m_comp.len() as u64) < MAX_TYPED_BODY_BYTES);

    let base_bytes = [
        tes4(FILE_FLAG_ESM, 15, &[]),
        group(
            b"MISC",
            &[
                record_ver(b"MISC", 0x800, 0, 85, &bad_dummy),
                record_ver(b"MISC", 0x801, 0, 125, &bad_dummy),
                record_ver(b"MISC", 0x802, 0, 132, &bad_dummy),
                record(b"MISC", 0x803, 0, b"EDI"),
                record(
                    b"MISC",
                    0x804,
                    0,
                    &[sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat(),
                ),
                record(
                    b"MISC",
                    0x805,
                    0,
                    &[sub(b"EDID", b"A\0"), sub(b"OBND", &[0; 11])].concat(),
                ),
                record(
                    b"MISC",
                    0x806,
                    0,
                    &[sub(b"EDID", b"A\0"), sub(b"DATA", &[0; 4])].concat(),
                ),
                record(
                    b"MISC",
                    0x807,
                    0,
                    &[sub(b"EDID", b"A\0"), xxxx_sub(b"OBND", &obnd)].concat(),
                ),
                record(
                    b"MISC",
                    0x808,
                    0,
                    &[sub(b"EDID", b"A\0"), sub(b"OBND", &obnd)].concat(),
                ),
                record(
                    b"MISC",
                    0x809,
                    0,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"DATA", &data),
                        sub(b"OBND", &obnd),
                    ]
                    .concat(),
                ),
                record(
                    b"MISC",
                    0x80A,
                    0,
                    &[
                        sub(b"FULL", &[1; 4]),
                        sub(b"EDID", b"A\0"),
                        sub(b"OBND", &obnd),
                        sub(b"DATA", &data),
                    ]
                    .concat(),
                ),
                record(b"MISC", 0x80B, RECORD_FLAG_COMPRESSED, &over_1m_comp),
                record(b"MISC", 0x80C, 0, &valid),
                record(b"MISC", 0x80D, 0, &misc_body(b"Trunc\0", 3, 260)),
                record_ver(
                    b"MISC",
                    0x80E,
                    0,
                    128,
                    &[sub(b"EDID", b"X\0"), xxxx_sub(b"DATA", &data)].concat(),
                ),
            ],
        ),
    ]
    .concat();
    let patch_bytes = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(b"MISC", &[record(b"MISC", 0x801, 0, &valid)]),
        group(
            b"FACT",
            &[record(
                b"FACT",
                0x80C,
                0,
                &[sub(b"EDID", b"F\0"), sub(b"DATA", &[0; 4])].concat(),
            )],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base_bytes, false),
        PluginInput::from_memory("Patch.esp", patch_bytes, true),
    ]);
    let rev = doc.revision();

    for (id, ver) in [(0x800u32, 85u16), (0x802, 132)] {
        let info = doc.inspect_typed_by_key(&rev, "Base.esm", id).unwrap();
        assert!(
            matches!(info.payload, TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion { record_type, internal_version, supported_version: 131, supported_versions, reason }) if record_type.0 == *b"MISC" && internal_version == ver && supported_versions == MISC_SUPPORTED_INTERNAL_VERSIONS && reason == "typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131")
        );
    }
    let sel_125 = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let v0 = doc
        .inspect_typed_version(&rev, &sel_125, VersionSelector::Index(0))
        .unwrap();
    assert!(
        matches!(v0.version.payload, TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion { record_type, internal_version: 125, supported_version: 131, supported_versions, reason }) if record_type.0 == *b"MISC" && supported_versions == MISC_SUPPORTED_INTERNAL_VERSIONS && reason == "typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131")
    );
    let cmp_125 = doc
        .compare_typed_versions(
            &rev,
            &sel_125,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cmp_125.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x803),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::MalformedSubrecordFraming { .. },
            ..
        }))
    ));
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x804), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::DuplicateField { tag, subrecord_index: 1, .. }, .. })) if tag.0 == *b"EDID")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x805), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected: 12, actual: 11, .. }, .. })) if tag.0 == *b"OBND")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x806), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected: 8, actual: 4, .. }, .. })) if tag.0 == *b"DATA")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x807), Err(Error::MalformedRecord(TypedRecordError { internal_version: 131, kind: TypedRecordErrorKind::UnsupportedMiscLayout { tag, subrecord_index: Some(1), offset: Some(_), reason: "extended_size_not_supported" }, detail, .. })) if tag.0 == *b"OBND" && detail == "MISC v131 does not support XXXX extended size on selected OBND subrecord")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x808), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedMiscLayout { tag, subrecord_index: None, offset: None, reason: "missing_required_field" }, .. })) if tag.0 == *b"DATA")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x809), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedMiscLayout { tag, subrecord_index: Some(1), offset: Some(_), reason: "unexpected_subrecord_order" }, .. })) if tag.0 == *b"DATA")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x80A), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedMiscLayout { tag, subrecord_index: Some(1), offset: Some(_), reason: "unexpected_subrecord_order" }, .. })) if tag.0 == *b"EDID")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x80B), Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes }) if requested_bytes as u64 == MAX_TYPED_BODY_BYTES + 1 && budget_bytes as u64 == MAX_TYPED_BODY_BYTES)
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x80E), Err(Error::MalformedRecord(TypedRecordError { internal_version: 128, kind: TypedRecordErrorKind::UnsupportedMiscLayout { tag, reason: "extended_size_not_supported", .. }, detail, .. })) if tag.0 == *b"DATA" && detail == "MISC v128 does not support XXXX extended size on selected DATA subrecord")
    );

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
    assert!(
        matches!(cross_cmp.outcome, TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::IncompatibleRecordTypes { left_type, right_type, .. }) if left_type.0 == *b"MISC" && right_type.0 == *b"FACT")
    );

    let trunc = doc.inspect_typed_by_key(&rev, "Base.esm", 0x80D).unwrap();
    let TypedInspectionPayload::MiscV131 {
        opaque_fields,
        total_opaque_fields: 263,
        opaque_fields_truncated: true,
        ..
    } = trunc.payload
    else {
        panic!()
    };
    assert_eq!(opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);

    let handle = doc.find_form("Base.esm", 0x80C).unwrap();
    assert!(matches!(
        doc.set_fact_data(&rev, handle, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

mod installed;

#[test]
#[ignore = "requires CK_CLI_DATA with 8 single-link ESM copies (Fallout4, 6 DLCs, SimSettlements)"]
fn installed_misc_catalog_read_only() {
    installed::run_installed_misc_catalog_read_only();
}
