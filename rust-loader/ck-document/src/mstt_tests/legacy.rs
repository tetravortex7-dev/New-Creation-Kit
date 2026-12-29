use super::*;

fn payload_allocated(payload: &TypedVersionPayload) -> usize {
    match payload {
        TypedVersionPayload::MsttV131 {
            fields,
            opaque_fields,
            ..
        }
        | TypedVersionPayload::MsttLegacy {
            fields,
            opaque_fields,
            ..
        } => fields.allocated_bytes() + opaque_fields.capacity() * size_of::<TypedOpaqueField>(),
        _ => 0,
    }
}

#[test]
fn mstt_legacy_all_versions_inspect_compare_and_budgets() {
    let legacy_cases: [(u16, u32); 10] = [
        (99, 0x10000),
        (109, 0x2000000),
        (119, 0),
        (120, 0),
        (122, 0x10000),
        (126, 0x4010000),
        (127, 0x90000),
        (128, 0x10200),
        (129, 0x10000),
        (130, 0x4010000),
    ];
    let mut base = Vec::new();
    let mut patch = Vec::new();
    for (idx, &(ver, flags)) in legacy_cases.iter().enumerate() {
        let id = 0x900 + idx as u32;
        base.push(record_ver(b"MSTT", id, flags, ver, &body(RAW, &[1; 16])));
    }
    for i in 0..5 {
        let mut r = RAW;
        match i {
            0 => r[0] = b"R\0",
            1 => r[1] = &[1; 12],
            2 => r[2] = b"N\0",
            3 => r[3] = &[1],
            _ => {}
        }
        let id = 0x920 + i as u32;
        base.push(record_ver(b"MSTT", id, 0x2000000, 109, &body(RAW, &[1; 8])));
        patch.push(record_ver(b"MSTT", id, 0x300, 131, &body(r, &[2; 24])));
    }
    base.push(record_ver(
        b"MSTT",
        0x930,
        0x6000000,
        99,
        &body(RAW, &[3; 12]),
    ));
    patch.push(record_ver(b"MSTT", 0x930, 0, 130, &body(RAW, &[4; 20])));
    let mut diff_data = RAW;
    diff_data[3] = &[9];
    base.push(record_ver(
        b"MSTT",
        0x931,
        0x10000,
        129,
        &body(RAW, &[5; 4]),
    ));
    patch.push(record_ver(
        b"MSTT",
        0x931,
        0x200,
        126,
        &body(diff_data, &[]),
    ));
    base.push(record_ver(b"MSTT", 0x932, 0, 121, &[]));
    patch.push(record_ver(b"MSTT", 0x932, 0x10000, 122, &body(RAW, &[])));
    base.push(record_ver(b"MSTT", 0x933, 0, 119, &body(RAW, &[])));
    patch.push(record_ver(b"MSTT", 0x01000940, 0, 130, &body(RAW, &[])));
    let cross_cont = record_ver(
        b"CONT",
        0x933,
        0,
        131,
        &[
            sub(b"EDID", b"C\0"),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", b"M\0"),
            sub(b"DATA", &[0; 5]),
        ]
        .concat(),
    );

    let mut doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"MSTT", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, (patch.len() + 1) as u32, &[b"Base.esm\0"]),
                group(b"MSTT", &patch),
                group(b"CONT", &[cross_cont]),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    let own_legacy = doc.find_form("Patch.esp", 0x940).unwrap();
    assert!(matches!(
        doc.inspect_typed_form(&rev, own_legacy).unwrap().payload,
        TypedInspectionPayload::MsttLegacy { .. }
    ));
    assert!(matches!(
        doc.execute(Command::SetGlobFltv {
            revision: rev.clone(),
            form: own_legacy,
            bits: 1,
        }),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));

    for (idx, &(ver, flags)) in legacy_cases.iter().enumerate() {
        let id = 0x900 + idx as u32;
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let phys = doc.inspect_typed_version(&rev, &sel, v(0)).unwrap();
        assert_eq!(win.winner_internal_version, Some(ver));
        assert_eq!(win.winner_flags.unwrap().raw, flags);
        assert_eq!(phys.version.provenance.internal_version, ver);
        assert_eq!(phys.version.provenance.flags.raw, flags);
        let TypedInspectionPayload::MsttLegacy {
            fields: wf,
            opaque_fields: wo,
            ..
        } = &win.payload
        else {
            panic!("v{ver}")
        };
        let TypedVersionPayload::MsttLegacy {
            fields: vf,
            opaque_fields: vo,
            ..
        } = &phys.version.payload
        else {
            panic!("v{ver}")
        };
        assert_eq!(wf, vf);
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
        assert_eq!(phys.result_bytes, exact_ver);
        doc.inspect_typed_version_with_budget(&rev, &sel, v(0), exact_ver)
            .unwrap();
        assert!(matches!(
            doc.inspect_typed_version_with_budget(&rev, &sel, v(0), exact_ver - 1),
            Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            }) if requested_bytes == exact_ver && budget_bytes == exact_ver - 1
        ));
        if idx == 0 {
            let chosen = doc.select_form(&rev, "Base.esm", id).unwrap();
            for other in [
                doc.inspect_typed_selected(&rev).unwrap(),
                doc.inspect_typed_selection(&rev, &chosen).unwrap(),
                doc.inspect_typed_by_key(&rev, "Base.esm", id).unwrap(),
            ] {
                assert_eq!(other.payload, win.payload);
                assert_eq!(other.result_bytes, win.result_bytes);
            }
            assert!(matches!(
                doc.execute(Command::SetGlobFltv {
                    revision: rev.clone(),
                    form: sel.handle(),
                    bits: 1,
                }),
                Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
            ));
        }
        let self_cmp = doc
            .compare_typed_versions(&rev, &sel, [v(0), v(0)])
            .unwrap();
        assert!(matches!(
            self_cmp.outcome,
            TypedVersionCompareOutcome::MsttLegacy(ref d)
                if !d.any_known_field_different && !d.opaque_fields_compared
        ));
    }

    for i in 0..5 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x920 + i as u32)
            .unwrap();
        for reverse in [false, true] {
            let pair = if reverse { [v(1), v(0)] } else { [v(0), v(1)] };
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && cmp.metadata_differences.internal_version
                    && cmp.metadata_differences.flags
                    && !cmp.metadata_differences.compression
            );
            let TypedVersionCompareOutcome::MsttLegacy(diff) = &cmp.outcome else {
                panic!()
            };
            let MsttVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields: 1,
                right_opaque_fields: 1,
                opaque_fields_compared: false,
            } = **diff
            else {
                panic!()
            };
            assert_eq!(any_known_field_different, i < 4);
            let mut expected = [TypedFieldDifference::Same; 4];
            if i < 4 {
                expected[i] = TypedFieldDifference::DifferentValue;
            }
            assert_eq!(
                [fields.edid, fields.obnd, fields.modl, fields.data],
                expected
            );
            let exact = size_of::<TypedVersionComparison>()
                + size_of::<MsttVersionDiff>()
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

    for (id, want_diff, want_data) in [
        (0x930u32, false, TypedFieldDifference::Same),
        (0x931, true, TypedFieldDifference::DifferentValue),
    ] {
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        for pair in [[v(0), v(1)], [v(1), v(0)]] {
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert!(cmp.metadata_differences.internal_version && cmp.metadata_differences.flags);
            let TypedVersionCompareOutcome::MsttLegacy(diff) = &cmp.outcome else {
                panic!()
            };
            assert_eq!(diff.any_known_field_different, want_diff);
            assert_eq!(diff.fields.data, want_data);
            assert!(!diff.opaque_fields_compared);
            let exact = size_of::<TypedVersionComparison>()
                + size_of::<MsttVersionDiff>()
                + payload_allocated(&cmp.sides[0].payload)
                + payload_allocated(&cmp.sides[1].payload);
            assert_eq!(cmp.result_bytes, exact);
            assert!(matches!(
                doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
                Err(Error::ResultBudgetExceeded {
                    requested_bytes,
                    budget_bytes,
                }) if requested_bytes == exact && budget_bytes == exact - 1
            ));
        }
    }

    let gap_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x932)
        .unwrap();
    let gap_cmp = doc
        .compare_typed_versions(&rev, &gap_sel, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        gap_cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));
    let exact_gap =
        size_of::<TypedVersionComparison>() + payload_allocated(&gap_cmp.sides[1].payload);
    assert_eq!(gap_cmp.result_bytes, exact_gap);
    assert!(matches!(
        doc.compare_typed_versions_with_budget(&rev, &gap_sel, [v(0), v(1)], exact_gap - 1),
        Err(Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == exact_gap && budget_bytes == exact_gap - 1
    ));

    let cross_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x933)
        .unwrap();
    let cross_cmp = doc
        .compare_typed_versions(&rev, &cross_sel, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cross_cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type: FOURCC_MSTT,
                right_type: FOURCC_CONT,
                ..
            }
        )
    ));
    assert_eq!(
        (
            doc.undo_depth(),
            doc.redo_depth(),
            doc.status().change_count
        ),
        (0, 0, 0)
    );
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn mstt_legacy_rejects_unobserved_flags_compression_and_malformed_overrides() {
    let mut bad_width = RAW;
    bad_width[3] = &[1, 2];
    let base = vec![
        record_ver(b"MSTT", 0xA01, 0, 109, &body(RAW, &[])),
        record_ver(b"MSTT", 0xA02, 0, 129, &body(RAW, &[])),
        record_ver(b"MSTT", 0xA03, 0x300, 130, &body(RAW, &[])),
        record_ver(b"MSTT", 0xA04, 0x6000000, 126, &body(RAW, &[])),
        record_ver(
            b"MSTT",
            0xA05,
            ck_format::RECORD_FLAG_COMPRESSED | 0x10000,
            126,
            &crate::npc_tests::zlib_deflate_payload(&body(RAW, &[])),
        ),
        record_ver(b"MSTT", 0xA06, 0x10000, 126, &body(RAW, &[])),
    ];
    let patch = vec![record_ver(b"MSTT", 0xA06, 0, 130, &body(bad_width, &[]))];
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"MSTT", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch.len() as u32, &[b"Base.esm\0"]),
                group(b"MSTT", &patch),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    for (id, ver, want) in [
        (0xA01u32, 109u16, "unobserved_mstt_flags"),
        (0xA02, 129, "unobserved_mstt_flags"),
        (0xA03, 130, "unobserved_mstt_flags"),
        (0xA04, 126, "unobserved_mstt_flags"),
        (0xA05, 126, "compressed_mstt_not_supported"),
    ] {
        let sel = doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
        for err in [
            doc.inspect_typed_selection(&rev, &sel).unwrap_err(),
            doc.inspect_typed_version(&rev, &sel, v(0)).unwrap_err(),
            doc.compare_typed_versions(&rev, &sel, [v(0), v(0)])
                .unwrap_err(),
        ] {
            assert!(matches!(
                err,
                Error::MalformedRecord(TypedRecordError {
                    record_type: FOURCC_MSTT,
                    internal_version,
                    kind: TypedRecordErrorKind::UnsupportedMsttLayout {
                        tag: FOURCC_MSTT,
                        subrecord_index: None,
                        offset: None,
                        reason,
                    },
                    ..
                }) if internal_version == ver && reason == want
            ));
        }
    }

    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xA06)
        .unwrap();
    let Error::MalformedRecord(err) = doc.inspect_typed_selection(&rev, &sel).unwrap_err() else {
        panic!()
    };
    assert_eq!(err.internal_version, 130);
    assert_eq!(err.plugin.as_str(), "patch.esp");
    assert_eq!(
        err.kind,
        TypedRecordErrorKind::WrongFieldWidth {
            tag: ck_fields::FOURCC_DATA,
            subrecord_index: 3,
            expected: 1,
            actual: 2,
            offset: err.header_offset + 24 + 40,
        }
    );
    assert!(matches!(
        doc.inspect_typed_version(&rev, &sel, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::MsttLegacy { .. }
    ));
    for pair in [[v(0), v(1)], [v(1), v(0)]] {
        assert!(matches!(
            doc.compare_typed_versions(&rev, &sel, pair),
            Err(Error::MalformedRecord(e)) if e == err
        ));
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn mstt_legacy_availability_tombstone_ignored_and_blocked() {
    let valid_body = body(RAW, &[]);
    let base = vec![
        record_ver(b"MSTT", 0xC01, RECORD_FLAG_DELETED, 109, &valid_body),
        record_ver(b"MSTT", 0xC02, RECORD_FLAG_IGNORED, 129, &valid_body),
        record_ver(
            b"MSTT",
            0xC03,
            RECORD_FLAG_IGNORED | RECORD_FLAG_DELETED,
            130,
            &valid_body,
        ),
        record_ver(b"MSTT", 0xC04, RECORD_FLAG_DELETED, 126, &valid_body),
        record_ver(b"MSTT", 0xC05, 0x10000, 126, &valid_body),
    ];
    let patch = vec![
        record_ver(b"MSTT", 0xC04, 0, 130, &valid_body),
        record_ver(b"MSTT", 0xC05, RECORD_FLAG_DELETED, 130, &valid_body),
    ];
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"MSTT", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch.len() as u32, &[b"Base.esm\0"]),
                group(b"MSTT", &patch),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    let tomb = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xC01)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_form(&rev, tomb.handle()).unwrap().payload,
        TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive {
            winner: WinnerOutcome::Deleted { .. },
            ..
        })
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev, &tomb, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
            is_tombstone: true,
            ..
        })
    ));

    for id in [0xC02u32, 0xC03] {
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
        .resolve_selection_by_key(&rev, "Base.esm", 0xC04)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_form(&rev, resurrected.handle())
            .unwrap()
            .payload,
        TypedInspectionPayload::MsttLegacy { .. }
    ));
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

    let killed = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0xC05)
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
        TypedVersionPayload::MsttLegacy { .. }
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

    for ver in MSTT_SUPPORTED_INTERNAL_VERSIONS {
        assert!(matches!(
            version_availability_unavailable(
                Scope::Blocked,
                RecordFlagsDetail::from_raw(ck_store::RawRecordFlags(0)),
                false,
                FOURCC_MSTT,
                ver,
            ),
            Some(TypedVersionUnavailable::Blocked { .. })
        ));
    }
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
