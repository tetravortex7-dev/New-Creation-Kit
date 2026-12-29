use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::typed_version::{compare_sides, version_availability_unavailable};
use crate::*;
use std::mem::size_of;

const RECORD_FLAG_DELETED: u32 = 0x0000_0020;
const RECORD_FLAG_IGNORED: u32 = 0x0000_1000;

fn pair_40_68(data_byte: u8, modt_byte: u8) -> Vec<u8> {
    [
        sub(b"DATA", &[data_byte; DEBR_DATA_LEN_40]),
        sub(b"MODT", &[modt_byte; DEBR_MODT_LEN_68]),
    ]
    .concat()
}

fn pair_33_80(data_byte: u8, modt_byte: u8) -> Vec<u8> {
    [
        sub(b"DATA", &[data_byte; DEBR_DATA_LEN_33]),
        sub(b"MODT", &[modt_byte; DEBR_MODT_LEN_80]),
    ]
    .concat()
}

fn body_with_opaque(edid: &[u8], pairs: &[Vec<u8>], opaque: &[u8]) -> Vec<u8> {
    let mut b = sub(b"EDID", edid);
    for p in pairs {
        b.extend(p);
    }
    b.extend(sub(b"FULL", opaque));
    b
}

#[test]
fn debr_comparison_independent_fields_order_widths_opaque_provenance_and_shared_budget() {
    let p_a = pair_40_68(0x11, 0x22);
    let p_b = pair_40_68(0x33, 0x44);
    let p_c = pair_33_80(0x55, 0x66);
    let mut base = vec![];
    let mut patch = vec![];

    for i in 0..7 {
        let id = 0x810 + i as u32;
        let (left_body, right_body) = match i {
            0 => (
                body_with_opaque(b"DebrisLeft\0", &[p_a.clone()], &[1; 8]),
                body_with_opaque(b"DebrisRight\0", &[p_a.clone()], &[2; 12]),
            ),
            1 => (
                body_with_opaque(b"DebrisSame\0", &[p_a.clone()], &[1; 8]),
                body_with_opaque(b"DebrisSame\0", &[pair_40_68(0x12, 0x22)], &[2; 12]),
            ),
            2 => (
                body_with_opaque(b"DebrisSame\0", &[p_a.clone()], &[1; 8]),
                body_with_opaque(b"DebrisSame\0", &[pair_40_68(0x11, 0x23)], &[2; 12]),
            ),
            3 => (
                body_with_opaque(b"DebrisSame\0", &[p_a.clone()], &[1; 8]),
                body_with_opaque(b"DebrisSame\0", &[p_c.clone()], &[2; 12]),
            ),
            4 => (
                body_with_opaque(b"DebrisSame\0", &[p_a.clone()], &[1; 8]),
                body_with_opaque(b"DebrisSame\0", &[p_a.clone(), p_b.clone()], &[2; 12]),
            ),
            5 => (
                body_with_opaque(b"DebrisSame\0", &[p_a.clone(), p_c.clone()], &[1; 8]),
                body_with_opaque(b"DebrisSame\0", &[p_c.clone(), p_a.clone()], &[2; 12]),
            ),
            _ => {
                let mut r = sub(b"EDID", b"DebrisSame\0");
                r.extend(sub(b"FULL", &[9; 16]));
                r.extend(&p_a);
                (
                    body_with_opaque(b"DebrisSame\0", &[p_a.clone()], &[1; 8]),
                    r,
                )
            }
        };
        base.push(record_ver(b"DEBR", id, 0, 131, &left_body));
        patch.push(record_ver(b"DEBR", id, 0, 131, &right_body));
    }

    let valid = [sub(b"EDID", b"DebrisValid\0"), p_a.clone()].concat();
    base.push(record_ver(b"DEBR", 0x830, 0, 130, &[]));
    patch.push(record_ver(b"DEBR", 0x830, 0, 131, &valid));
    base.push(record_ver(
        b"DEBR",
        0x831,
        ck_format::RECORD_FLAG_COMPRESSED,
        131,
        &crate::npc_tests::zlib_deflate_payload(&valid),
    ));
    base.push(record_ver(b"DEBR", 0x832, 0, 131, &valid));

    let cross_cont = record_ver(
        b"CONT",
        0x832,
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

    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"DEBR", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, (patch.len() + 1) as u32, &[b"Base.esm\0"]),
                group(b"DEBR", &patch),
                group(b"CONT", &[cross_cont]),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    for i in 0..7 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810 + i as u32)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        let TypedInspectionPayload::DebrV131 {
            fields: w,
            opaque_fields: wo,
            ..
        } = &winner.payload
        else {
            panic!()
        };
        let TypedVersionPayload::DebrV131 {
            fields: f,
            opaque_fields: vo,
            ..
        } = &physical.version.payload
        else {
            panic!()
        };
        assert_eq!(w, f);
        let exact_win = size_of::<TypedFormInspector>()
            + w.allocated_bytes()
            + wo.capacity() * size_of::<TypedOpaqueField>();
        assert_eq!(winner.result_bytes, exact_win);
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
            + f.allocated_bytes()
            + vo.capacity() * size_of::<TypedOpaqueField>();
        assert_eq!(physical.result_bytes, exact_ver);
        doc.inspect_typed_version_with_budget(&rev, &sel, v(1), exact_ver)
            .unwrap();
        assert!(matches!(
            doc.inspect_typed_version_with_budget(&rev, &sel, v(1), exact_ver - 1),
            Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            }) if requested_bytes == exact_ver && budget_bytes == exact_ver - 1
        ));

        assert_eq!(winner.winner_flags.unwrap().raw, 0);
        assert_eq!(physical.version.provenance.flags.raw, 0);
        assert!(physical.version.provenance.is_winner && physical.read_only && winner.read_only);
        assert_eq!(
            winner.winner_header_offset,
            Some(physical.version.provenance.header_offset)
        );
        assert_eq!(
            physical.version.provenance.plugin_name.as_str(),
            "patch.esp"
        );
        assert!(matches!(
            w.pairs()[0].data.framing.offset,
            TypedFieldOffset::SourceFile(_)
        ));
        for reverse in [false, true] {
            let pair = if reverse { [v(1), v(0)] } else { [v(0), v(1)] };
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && !cmp.metadata_differences.flags
                    && !cmp.metadata_differences.compression
                    && !cmp.metadata_differences.internal_version
            );
            let TypedVersionCompareOutcome::DebrV131(diff) = &cmp.outcome else {
                panic!()
            };
            let DebrVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields: 1,
                right_opaque_fields: 1,
                opaque_fields_compared: false,
            } = **diff
            else {
                panic!()
            };
            use TypedFieldDifference::*;
            let expected = match i {
                0 => (DifferentValue, Same, true),
                1..=5 => (Same, DifferentValue, true),
                _ => (Same, Same, false),
            };
            assert_eq!(
                (fields.edid, fields.pairs, any_known_field_different),
                expected
            );
            let mut exact = size_of::<TypedVersionComparison>() + size_of::<DebrVersionDiff>();
            for side in &cmp.sides {
                let TypedVersionPayload::DebrV131 {
                    fields,
                    opaque_fields,
                    ..
                } = &side.payload
                else {
                    panic!()
                };
                exact += fields.allocated_bytes()
                    + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
            }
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

    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x830)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &sel, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type: FOURCC_DEBR,
            internal_version: 130,
            supported_version: 131,
            supported_versions,
            reason: "typed_inspection_verified_only_for_internal_version_131",
        }) if supported_versions == [131]
    ));
    let pair = [v(0), v(1)];
    let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));
    let TypedVersionPayload::DebrV131 {
        fields,
        opaque_fields,
        ..
    } = &cmp.sides[1].payload
    else {
        panic!()
    };
    let exact = size_of::<TypedVersionComparison>()
        + fields.allocated_bytes()
        + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
    assert_eq!(cmp.result_bytes, exact);
    assert_eq!(
        doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
            .unwrap()
            .result_bytes,
        exact
    );
    assert!(matches!(
        doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
        Err(Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        }) if requested_bytes == exact && budget_bytes == exact - 1
    ));

    let comp_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x831)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &comp_sel, v(0)),
        Err(Error::MalformedRecord(TypedRecordError {
            record_type: FOURCC_DEBR,
            internal_version: 131,
            kind: TypedRecordErrorKind::UnsupportedDebrLayout {
                tag: FOURCC_DEBR,
                subrecord_index: None,
                offset: None,
                reason: "compressed_debr_not_supported",
            },
            ..
        }))
    ));

    let cross_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x832)
        .unwrap();
    let cross = doc
        .compare_typed_versions(&rev, &cross_sel, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cross.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type: FOURCC_DEBR,
                right_type: FOURCC_CONT,
                ..
            }
        )
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn debr_read_only_rejects_edit_and_gates_flags_and_versions() {
    let valid = [sub(b"EDID", b"DebrisOwn001\0"), pair_33_80(0x01, 0x02)].concat();
    let buf = [
        tes4(0, 4, &[]),
        group(
            b"DEBR",
            &[
                record_ver(b"DEBR", 0x801, 0, 131, &valid),
                record_ver(b"DEBR", 0x802, 0, 130, &[]),
                record_ver(b"DEBR", 0x803, 0, 132, &valid),
                record_ver(b"DEBR", 0x804, 0x400, 131, &valid),
            ],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![PluginInput::from_memory("Own.esp", buf, true)]);
    let rev = doc.revision();
    let form = doc.find_form("Own.esp", 0x801).unwrap();
    let win = doc.inspect_typed_form(&rev, form).unwrap();
    assert!(matches!(
        win.payload,
        TypedInspectionPayload::DebrV131 { .. }
    ));
    let selection = doc.select_form(&rev, "Own.esp", 0x801).unwrap();
    for other in [
        doc.inspect_typed_selected(&rev).unwrap(),
        doc.inspect_typed_selection(&rev, &selection).unwrap(),
        doc.inspect_typed_by_key(&rev, "Own.esp", 0x801).unwrap(),
    ] {
        assert_eq!(other.payload, win.payload);
        assert_eq!(other.winner_version, win.winner_version);
        assert_eq!(other.result_bytes, win.result_bytes);
    }
    let flagged = doc
        .resolve_selection_by_key(&rev, "Own.esp", 0x804)
        .unwrap();
    for err in [
        doc.inspect_typed_selection(&rev, &flagged).unwrap_err(),
        doc.inspect_typed_version(&rev, &flagged, VersionSelector::Index(0))
            .unwrap_err(),
    ] {
        assert!(matches!(
            &err,
            Error::MalformedRecord(TypedRecordError {
                kind: TypedRecordErrorKind::UnsupportedDebrLayout {
                    tag: FOURCC_DEBR,
                    subrecord_index: None,
                    offset: None,
                    reason: "unobserved_debr_flags",
                },
                ..
            })
        ));
    }
    assert_eq!(win.winner_flags.unwrap().raw, 0);
    assert!(matches!(
        doc.execute(Command::SetGlobFltv {
            revision: rev.clone(),
            form,
            bits: 1
        }),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(matches!(
        doc.set_fact_data(&rev, form, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    for (local_id, ver) in [(0x802, 130), (0x803, 132)] {
        assert!(matches!(
            doc.inspect_typed_by_key(&rev, "Own.esp", local_id)
                .unwrap()
                .payload,
            TypedInspectionPayload::Unavailable(
                TypedInspectionUnavailable::UnsupportedInternalVersion {
                    record_type: FOURCC_DEBR,
                    internal_version,
                    supported_version: 131,
                    supported_versions,
                    reason: "typed_inspection_verified_only_for_internal_version_131",
                }
            ) if internal_version == ver && supported_versions == [131]
        ));
    }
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
fn debr_availability_tombstone_ignored_blocked() {
    let v131_body = [sub(b"EDID", b"DebrisAvail1\0"), pair_40_68(1, 2)].concat();
    let base = vec![
        record_ver(b"DEBR", 0xB01, RECORD_FLAG_DELETED, 131, &v131_body),
        record_ver(b"DEBR", 0xB02, RECORD_FLAG_IGNORED, 131, &v131_body),
        record_ver(
            b"DEBR",
            0xB03,
            RECORD_FLAG_IGNORED | RECORD_FLAG_DELETED,
            131,
            &v131_body,
        ),
        record_ver(b"DEBR", 0xB04, RECORD_FLAG_DELETED, 131, &v131_body),
        record_ver(b"DEBR", 0xB05, 0, 131, &v131_body),
    ];
    let patch_debr = vec![
        record_ver(b"DEBR", 0xB04, 0, 131, &v131_body),
        record_ver(b"DEBR", 0xB05, RECORD_FLAG_DELETED, 131, &v131_body),
    ];
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"DEBR", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch_debr.len() as u32, &[b"Base.esm\0"]),
                group(b"DEBR", &patch_debr),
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
    assert!(matches!(
        doc.inspect_typed_form(&rev, tomb_sel.handle())
            .unwrap()
            .payload,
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
        TypedVersionPayload::DebrV131 { .. }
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
    assert!(matches!(
        version_availability_unavailable(
            Scope::Blocked,
            RecordFlagsDetail::from_raw(ck_store::RawRecordFlags(0)),
            false,
            FOURCC_DEBR,
            131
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

#[test]
fn debr_malformed_override_identifies_the_physical_field_on_either_side() {
    let good = [sub(b"EDID", b"DebrisGood01\0"), pair_40_68(1, 2)].concat();
    let bad = [
        sub(b"EDID", b"DebrisGood01\0"),
        sub(b"DATA", &[1; DEBR_DATA_LEN_40]),
        sub(b"MODT", &[2; DEBR_MODT_LEN_80]),
    ]
    .concat();
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 1, &[]),
                group(b"DEBR", &[record_ver(b"DEBR", 0x850, 0, 131, &good)]),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 1, &[b"Base.esm\0"]),
                group(b"DEBR", &[record_ver(b"DEBR", 0x850, 0, 131, &bad)]),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x850)
        .unwrap();
    let v = VersionSelector::Index;
    let Error::MalformedRecord(err) = doc
        .inspect_typed_by_key(&rev, "Base.esm", 0x850)
        .unwrap_err()
    else {
        panic!()
    };
    assert_eq!(err.plugin.as_str(), "patch.esp");
    assert_eq!(
        err.kind,
        TypedRecordErrorKind::WrongFieldWidth {
            tag: FOURCC_MODT,
            subrecord_index: 2,
            expected: DEBR_MODT_LEN_68 as u64,
            actual: DEBR_MODT_LEN_80 as u64,
            offset: err.header_offset + 24 + (6 + 13) + (6 + 40) + 6,
        }
    );
    assert!(doc.inspect_typed_version(&rev, &sel, v(0)).is_ok());
    assert!(
        matches!(doc.inspect_typed_version(&rev, &sel, v(1)), Err(Error::MalformedRecord(e)) if e == err)
    );
    for pair in [[v(0), v(1)], [v(1), v(0)]] {
        assert!(
            matches!(doc.compare_typed_versions(&rev, &sel, pair), Err(Error::MalformedRecord(e)) if e == err)
        );
    }
    doc.check_revision(&rev).unwrap();
}

#[test]
#[cfg(target_pointer_width = "64")]
fn debr_preserves_compact_shared_type_sizes() {
    assert_eq!(size_of::<DebrV131Fields>(), 8);
    assert_eq!(size_of::<ck_fields::TypedRecordKind>(), 280);
    assert_eq!(size_of::<ck_fields::TypedInspectErrorKind>(), 56);
    assert_eq!(size_of::<ck_fields::TypedRecordInspectOutput>(), 336);
    assert_eq!(size_of::<TypedRecordErrorKind>(), 56);
    assert_eq!(size_of::<TypedInspectionPayload>(), 328);
    assert_eq!(size_of::<TypedVersionPayload>(), 328);
    assert_eq!(size_of::<TypedVersionCompareOutcome>(), 32);
    assert_eq!(size_of::<TypedFormInspector>(), 728);
    assert_eq!(size_of::<TypedVersionInspector>(), 752);
    assert_eq!(size_of::<TypedVersionComparison>(), 1344);
}

mod installed;
