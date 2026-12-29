use super::*;
use crate::typed_version::{compare_sides, version_availability_unavailable};
use ck_format::RECORD_FLAG_COMPRESSED;

const RECORD_FLAG_DELETED: u32 = 0x0000_0020;
const RECORD_FLAG_IGNORED: u32 = 0x0000_1000;

fn legacy_parts(ver: u16) -> [&'static [u8]; 7] {
    let mut parts = RAW;
    parts[6] = if ver == 74 { &[0x00, 0xFF] } else { &[0x00] };
    parts
}

fn payload_allocated(payload: &TypedVersionPayload) -> usize {
    match payload {
        TypedVersionPayload::FurnV131 {
            fields,
            opaque_fields,
            ..
        } => fields.allocated_bytes() + opaque_fields.capacity() * size_of::<TypedOpaqueField>(),
        TypedVersionPayload::FurnLegacy {
            fields,
            opaque_fields,
            ..
        } => fields.allocated_bytes() + opaque_fields.capacity() * size_of::<TypedOpaqueField>(),
        _ => 0,
    }
}

#[test]
fn furn_legacy_all_versions_winners_flags_and_single_budgets() {
    let mut records = Vec::new();
    let mut legacy_versions = Vec::new();
    legacy_versions.extend_from_slice(&FURN_WBDT2_INTERNAL_VERSIONS);
    legacy_versions.extend_from_slice(&FURN_WBDT1_LEGACY_INTERNAL_VERSIONS);
    for (idx, &ver) in legacy_versions.iter().enumerate() {
        let flags = [0u32, 0x2010, 0x1000_2010, 0x2000_0000][idx % 4];
        records.push(record_ver(
            b"FURN",
            0x900 + idx as u32,
            flags,
            ver,
            &body(legacy_parts(ver), &[idx as u8; 8]),
        ));
    }
    let bytes = [tes4(1, records.len() as u32, &[]), group(b"FURN", &records)].concat();
    let doc = open_doc(vec![PluginInput::from_memory("Base.esm", bytes, false)]);
    let rev = doc.revision();
    for (idx, &ver) in legacy_versions.iter().enumerate() {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x900 + idx as u32)
            .unwrap();
        let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let ver_out = doc
            .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
            .unwrap();
        let expected_flags = [0u32, 0x2010, 0x1000_2010, 0x2000_0000][idx % 4];
        assert_eq!(win.winner_internal_version, Some(ver));
        assert_eq!(win.winner_flags.unwrap().raw, expected_flags);
        assert_eq!(ver_out.version.provenance.internal_version, ver);
        assert_eq!(ver_out.version.provenance.flags.raw, expected_flags);
        assert!(win.read_only && ver_out.read_only);
        let TypedInspectionPayload::FurnLegacy {
            fields: wf,
            opaque_fields: wo,
            ..
        } = &win.payload
        else {
            panic!("expected FurnLegacy winner for v{ver}")
        };
        let TypedVersionPayload::FurnLegacy {
            fields: vf,
            opaque_fields: vo,
            ..
        } = &ver_out.version.payload
        else {
            panic!("expected FurnLegacy version for v{ver}")
        };
        assert_eq!(wf, vf);
        if ver == 74 {
            assert!(matches!(wf.wbdt(), FurnLegacyWbdt::Bytes2(_)));
            assert_eq!(wf.wbdt().raw_bytes(), &[0x00, 0xFF]);
        } else {
            assert!(matches!(wf.wbdt(), FurnLegacyWbdt::Bytes1(_)));
            assert_eq!(wf.wbdt().raw_bytes(), &[0x00]);
        }
        let exact_win = size_of::<TypedFormInspector>()
            + wf.allocated_bytes()
            + wo.capacity() * size_of::<TypedOpaqueField>();
        assert_eq!(win.result_bytes, exact_win);
        doc.inspect_typed_form_with_budget(&rev, sel.handle(), exact_win)
            .unwrap();
        assert!(matches!(
            doc.inspect_typed_form_with_budget(&rev, sel.handle(), exact_win - 1),
            Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            }) if requested_bytes == exact_win && budget_bytes == exact_win - 1
        ));
        let exact_ver = size_of::<TypedVersionInspector>()
            + vf.allocated_bytes()
            + vo.capacity() * size_of::<TypedOpaqueField>();
        assert_eq!(ver_out.result_bytes, exact_ver);
        doc.inspect_typed_version_with_budget(&rev, &sel, VersionSelector::Index(0), exact_ver)
            .unwrap();
        assert!(matches!(
            doc.inspect_typed_version_with_budget(
                &rev,
                &sel,
                VersionSelector::Index(0),
                exact_ver - 1
            ),
            Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            }) if requested_bytes == exact_ver && budget_bytes == exact_ver - 1
        ));
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn furn_legacy_cross_version_compare_wbdt_widths_independent_fields_and_budgets() {
    let mut base = Vec::new();
    let mut patch = Vec::new();

    for i in 0..8 {
        let mut l = RAW;
        l[6] = &[0x00];
        let mut r = l;
        match i {
            0 => r[0] = b"R\0",
            1 => r[1] = &[1; 12],
            2 => r[2] = b"N\0",
            3 => r[3] = &[9; 4],
            4 => r[4] = &[9; 2],
            5 => r[5] = &[9; 4],
            6 => r[6] = &[8],
            _ => {}
        }
        let id = 0xA00 + i as u32;
        base.push(record_ver(b"FURN", id, 0x2010, 129, &body(l, &[1; 8])));
        patch.push(record_ver(b"FURN", id, 0x2000, 131, &body(r, &[2; 16])));
    }

    let mut v74_zero = RAW;
    v74_zero[6] = &[0x00, 0x00];
    let mut v131_zero = RAW;
    v131_zero[6] = &[0x00];
    base.push(record_ver(b"FURN", 0xA10, 0, 74, &body(v74_zero, &[1; 4])));
    patch.push(record_ver(
        b"FURN",
        0xA10,
        0x2010,
        131,
        &body(v131_zero, &[2; 4]),
    ));

    let mut v74_ff = RAW;
    v74_ff[6] = &[0x00, 0xFF];
    base.push(record_ver(b"FURN", 0xA11, 0, 74, &body(v74_ff, &[1; 4])));
    patch.push(record_ver(b"FURN", 0xA11, 0, 74, &body(v74_ff, &[9; 4])));

    let mut v74_fe = RAW;
    v74_fe[6] = &[0x00, 0xFE];
    base.push(record_ver(b"FURN", 0xA12, 0, 74, &body(v74_ff, &[])));
    patch.push(record_ver(b"FURN", 0xA12, 0, 74, &body(v74_fe, &[])));

    base.push(record_ver(b"FURN", 0xA13, 0, 74, &body(v74_zero, &[])));
    patch.push(record_ver(b"FURN", 0xA13, 0, 125, &body(v131_zero, &[])));

    base.push(record_ver(
        b"FURN",
        0xA14,
        0x2000_0000,
        99,
        &body(v131_zero, &[]),
    ));
    patch.push(record_ver(
        b"FURN",
        0xA14,
        0x1000_2010,
        130,
        &body(v131_zero, &[]),
    ));

    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"FURN", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch.len() as u32, &[b"Base.esm\0"]),
                group(b"FURN", &patch),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    for i in 0..8 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0xA00 + i as u32)
            .unwrap();
        for pair in [[v(0), v(1)], [v(1), v(0)]] {
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && cmp.metadata_differences.internal_version
                    && cmp.metadata_differences.flags
            );
            let TypedVersionCompareOutcome::FurnLegacy(diff) = &cmp.outcome else {
                panic!()
            };
            assert!(!diff.opaque_fields_compared);
            assert_eq!(diff.any_known_field_different, i < 7);
            let mut expected = [TypedFieldDifference::Same; 7];
            if i < 7 {
                expected[i] = TypedFieldDifference::DifferentValue;
            }
            assert_eq!(
                [
                    diff.fields.edid,
                    diff.fields.obnd,
                    diff.fields.modl,
                    diff.fields.pnam,
                    diff.fields.fnam,
                    diff.fields.mnam,
                    diff.fields.wbdt,
                ],
                expected
            );
            let exact = size_of::<TypedVersionComparison>()
                + size_of::<FurnVersionDiff>()
                + payload_allocated(&cmp.sides[0].payload)
                + payload_allocated(&cmp.sides[1].payload);
            assert_eq!(cmp.result_bytes, exact);
            doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
                .unwrap();
            assert!(matches!(
                doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
                Err(Error::ResultBudgetExceeded {
                    requested_bytes,
                    budget_bytes,
                }) if requested_bytes == exact && budget_bytes == exact - 1
            ));
        }
    }

    for (id, expect_wbdt_diff, expect_ver_diff) in [
        (0xA10, true, true),
        (0xA11, false, false),
        (0xA12, true, false),
        (0xA13, true, true),
        (0xA14, false, true),
    ] {
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        for pair in [[v(0), v(1)], [v(1), v(0)]] {
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert!(!cmp.full_record_equality_claimed);
            assert_eq!(cmp.metadata_differences.internal_version, expect_ver_diff);
            let TypedVersionCompareOutcome::FurnLegacy(diff) = &cmp.outcome else {
                panic!("expected FurnLegacy for {id:#X}")
            };
            assert!(!diff.opaque_fields_compared);
            assert_eq!(diff.any_known_field_different, expect_wbdt_diff);
            assert_eq!(
                diff.fields.wbdt,
                if expect_wbdt_diff {
                    TypedFieldDifference::DifferentValue
                } else {
                    TypedFieldDifference::Same
                }
            );
            let exact = size_of::<TypedVersionComparison>()
                + size_of::<FurnVersionDiff>()
                + payload_allocated(&cmp.sides[0].payload)
                + payload_allocated(&cmp.sides[1].payload);
            assert_eq!(cmp.result_bytes, exact);
            assert!(matches!(
                doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
                Err(Error::ResultBudgetExceeded { .. })
            ));
        }
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn furn_legacy_availability_tombstone_ignored_blocked_malformed_and_cross_type() {
    let v74_body = body(legacy_parts(74), &[]);
    let v129_body = body(legacy_parts(129), &[]);
    let v131_body = body(RAW, &[]);
    let base = vec![
        record_ver(b"FURN", 0xB01, RECORD_FLAG_DELETED, 129, &v129_body),
        record_ver(b"FURN", 0xB02, RECORD_FLAG_IGNORED, 125, &v129_body),
        record_ver(
            b"FURN",
            0xB03,
            RECORD_FLAG_IGNORED | RECORD_FLAG_DELETED,
            125,
            &v129_body,
        ),
        record_ver(b"FURN", 0xB04, RECORD_FLAG_DELETED, 74, &v74_body),
        record_ver(b"FURN", 0xB05, 0x2010, 74, &v74_body),
        record_ver(
            b"FURN",
            0xB06,
            RECORD_FLAG_COMPRESSED,
            74,
            &crate::npc_tests::zlib_deflate_payload(&v74_body),
        ),
        record_ver(b"FURN", 0xB07, 0, 74, &v131_body),
        record_ver(b"FURN", 0xB08, 0, 125, &v74_body),
        record_ver(b"FURN", 0xB09, 0, 74, &v74_body),
        record_ver(b"FURN", 0xB0A, 0, 75, &[]),
    ];
    let patch_furn = vec![
        record_ver(b"FURN", 0xB04, 0, 131, &v131_body),
        record_ver(b"FURN", 0xB05, RECORD_FLAG_DELETED, 131, &v131_body),
    ];
    let patch_cont = vec![record_ver(
        b"CONT",
        0xB09,
        0,
        121,
        &[
            sub(b"EDID", b"C\0"),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", b"M\0"),
            sub(b"DATA", &[0; 5]),
        ]
        .concat(),
    )];
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"FURN", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(
                    0,
                    (patch_furn.len() + patch_cont.len()) as u32,
                    &[b"Base.esm\0"],
                ),
                group(b"FURN", &patch_furn),
                group(b"CONT", &patch_cont),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    let tomb_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xB01)
        .unwrap();
    let tomb_win = doc.inspect_typed_form(&rev, tomb_sel.handle()).unwrap();
    assert!(matches!(
        tomb_win.payload,
        TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive {
            winner: WinnerOutcome::Deleted { .. },
            ..
        })
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev, &tomb_sel, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
            is_tombstone: true,
            ..
        })
    ));

    for id in [0xB02, 0xB03] {
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        assert!(matches!(
            doc.inspect_typed_form(&rev, sel.handle()).unwrap().payload,
            TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive {
                winner: WinnerOutcome::AllVersionsIgnored { .. },
                ..
            })
        ));
        assert!(matches!(
            doc.inspect_typed_version(&rev, &sel, v(0))
                .unwrap()
                .version
                .payload,
            TypedVersionPayload::Unavailable(TypedVersionUnavailable::IgnoredVersion { .. })
        ));
    }

    let resurrected = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xB04)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &resurrected, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
            is_tombstone: false,
            ..
        })
    ));
    let cmp_res = doc
        .compare_typed_versions(&rev, &resurrected, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cmp_res.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));
    assert_eq!(
        cmp_res.result_bytes,
        size_of::<TypedVersionComparison>() + payload_allocated(&cmp_res.sides[1].payload)
    );

    let killed = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xB05)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_form(&rev, killed.handle())
            .unwrap()
            .payload,
        TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive {
            winner: WinnerOutcome::Deleted { .. },
            ..
        })
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev, &killed, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::FurnLegacy { .. }
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev, &killed, v(1))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
            is_tombstone: true,
            ..
        })
    ));
    let cmp_killed = doc
        .compare_typed_versions(&rev, &killed, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cmp_killed.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: true,
            right_available: false,
            ..
        })
    ));

    let comp_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xB06)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &comp_sel, v(0)),
        Err(Error::MalformedRecord(TypedRecordError {
            record_type: FOURCC_FURN,
            internal_version: 74,
            kind: TypedRecordErrorKind::UnsupportedFurnLayout {
                tag: FOURCC_FURN,
                reason: "compressed_furn_not_supported",
                ..
            },
            ..
        }))
    ));

    for (id, ver, expected, actual) in [(0xB07, 74u16, 2u64, 1u64), (0xB08, 125, 1, 2)] {
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        assert!(matches!(
            doc.inspect_typed_version(&rev, &sel, v(0)),
            Err(Error::MalformedRecord(TypedRecordError {
                record_type: FOURCC_FURN,
                internal_version,
                kind: TypedRecordErrorKind::WrongFieldWidth {
                    tag: FOURCC_WBDT,
                    expected: e,
                    actual: a,
                    ..
                },
                ..
            })) if internal_version == ver && e == expected && a == actual
        ));
    }

    let cross_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xB09)
        .unwrap();
    let cross = doc
        .compare_typed_versions(&rev, &cross_sel, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cross.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type: FOURCC_FURN,
                right_type: FOURCC_CONT,
                ..
            }
        )
    ));

    let gap_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xB0A)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_form(&rev, gap_sel.handle()).unwrap().payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                record_type: FOURCC_FURN,
                internal_version: 75,
                supported_version: 131,
                supported_versions,
                reason: "furn_internal_version_not_observed",
            }
        ) if supported_versions == FURN_SUPPORTED_INTERNAL_VERSIONS
    ));

    assert!(matches!(
        version_availability_unavailable(
            Scope::Blocked,
            RecordFlagsDetail::from_raw(ck_store::RawRecordFlags(0)),
            false,
            FOURCC_FURN,
            74
        ),
        Some(TypedVersionUnavailable::Blocked { .. })
    ));
    let (cov, blocked_out) =
        compare_sides(Scope::Blocked, &cmp_killed.sides[0], &cmp_killed.sides[0]);
    assert_eq!(cov, TypedVersionCompareCoverage::Unavailable);
    assert!(matches!(
        blocked_out,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::Blocked { .. })
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
