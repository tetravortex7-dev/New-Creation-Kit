use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

const TAGS: [&[u8; 4]; 4] = [b"EDID", b"OBND", b"MODL", b"DATA"];
const RAW: [&[u8]; 4] = [b"F\0", &[0; 12], b"M\0", &[8; 28]];

fn body(parts: [&[u8]; 4], opaque: &[u8]) -> Vec<u8> {
    let mut b: Vec<_> = TAGS
        .into_iter()
        .zip(parts)
        .flat_map(|(t, v)| {
            if t == b"DATA" {
                [sub(b"ONAM", &[7; 4]), sub(t, v)].concat()
            } else {
                sub(t, v)
            }
        })
        .collect();
    b.extend(sub(b"MODT", opaque));
    b
}

#[test]
fn scol_comparison_independent_fields_flags_opaque_provenance_and_shared_budget() {
    let mut base = vec![];
    let mut patch = vec![];

    for i in 0..8 {
        let l = RAW;
        let mut r = l;
        match i {
            0 => r[0] = b"R\0",
            1 => r[1] = &[1; 12],
            2 => r[2] = b"N\0",
            3 => r[3] = &[9; 28],
            _ => {}
        }
        let id = 0x810 + i as u32;
        base.push(record_ver(b"SCOL", id, 0, 131, &body(l, &[1; 16])));
        let mut right = body(r, &[2; 32]);
        let extra = [sub(b"ONAM", &[1; 4]), sub(b"DATA", &[3; 56])].concat();
        match i {
            4 => right[40] ^= 1,
            5 => right.extend(&extra),
            6 => {
                let mut left = body(l, &[1; 16]);
                left.extend(&extra);
                *base.last_mut().unwrap() = record_ver(b"SCOL", id, 0, 131, &left);
                right.splice(34..34, extra);
            }
            7 => {
                let opaque = right.split_off(78);
                right.splice(34..34, opaque);
            }
            _ => {}
        }
        patch.push(record_ver(b"SCOL", id, 0x400, 131, &right));
    }
    base.push(record_ver(b"SCOL", 0x830, 0, 121, &[]));
    patch.push(record_ver(b"SCOL", 0x830, 0, 131, &body(RAW, &[])));
    base.push(record_ver(
        b"SCOL",
        0x831,
        ck_format::RECORD_FLAG_COMPRESSED,
        131,
        &crate::npc_tests::zlib_deflate_payload(&body(RAW, &[])),
    ));
    base.push(record_ver(b"SCOL", 0x832, 0, 131, &body(RAW, &[])));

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
            [tes4(1, base.len() as u32, &[]), group(b"SCOL", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, (patch.len() + 1) as u32, &[b"Base.esm\0"]),
                group(b"SCOL", &patch),
                group(b"CONT", &[cross_cont]),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;

    for i in 0..8 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810 + i as u32)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        let TypedInspectionPayload::ScolV131 {
            fields: w,
            opaque_fields: wo,
            ..
        } = &winner.payload
        else {
            panic!()
        };
        let TypedVersionPayload::ScolV131 {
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
            doc.inspect_typed_version_with_budget(
                &rev,
                &sel,
                v(1),
                exact_ver - 1
            ),
            Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            }) if requested_bytes == exact_ver && budget_bytes == exact_ver - 1
        ));

        let expected_flags = 0x400;
        assert_eq!(winner.winner_flags.unwrap().raw, expected_flags);
        assert_eq!(physical.version.provenance.flags.raw, expected_flags);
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
            w.obnd().framing.offset,
            TypedFieldOffset::SourceFile(_)
        ));
        for reverse in [false, true] {
            let pair = if reverse { [v(1), v(0)] } else { [v(0), v(1)] };
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && cmp.metadata_differences.flags
                    && !cmp.metadata_differences.compression
                    && !cmp.metadata_differences.internal_version
            );
            let TypedVersionCompareOutcome::ScolV131(diff) = &cmp.outcome else {
                panic!()
            };
            let ScolVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields: 1,
                right_opaque_fields: 1,
                opaque_fields_compared: false,
            } = **diff
            else {
                panic!()
            };
            assert_eq!(any_known_field_different, i < 7);
            use TypedFieldDifference::*;
            let mut d = [Same; 4];
            if i < 7 {
                d[i.min(3)] = DifferentValue;
            }
            assert_eq!([fields.edid, fields.obnd, fields.modl, fields.pairs,], d);
            let mut exact = size_of::<TypedVersionComparison>() + size_of::<ScolVersionDiff>();
            for side in &cmp.sides {
                let TypedVersionPayload::ScolV131 {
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
            record_type: FOURCC_SCOL,
            internal_version: 121,
            supported_version: 131,
            supported_versions,
            reason: "scol_internal_version_not_observed",
        }) if supported_versions == [71,126,131]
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
    let TypedVersionPayload::ScolV131 {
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
            record_type: FOURCC_SCOL,
            internal_version: 131,
            kind: TypedRecordErrorKind::UnsupportedScolLayout {
                tag: FOURCC_SCOL,
                subrecord_index: None,
                offset: None,
                reason: "compressed_scol_not_supported",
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
                left_type: FOURCC_SCOL,
                right_type: FOURCC_CONT,
                ..
            }
        )
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn scol_read_only_rejects_edit_and_gates_legacy_winner() {
    let buf = [
        tes4(0, 4, &[]),
        group(
            b"SCOL",
            &[
                record_ver(b"SCOL", 0x801, 0, 131, &body(RAW, &[])),
                record_ver(b"SCOL", 0x802, 0, 121, &[]),
                record_ver(b"SCOL", 0x803, 0, 132, &body(RAW, &[])),
                record_ver(b"SCOL", 0x804, 0x2000, 131, &body(RAW, &[])),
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
        TypedInspectionPayload::ScolV131 { .. }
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
                kind: TypedRecordErrorKind::UnsupportedScolLayout {
                    tag: FOURCC_SCOL,
                    subrecord_index: None,
                    offset: None,
                    reason: "unobserved_scol_flags"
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
        doc.inspect_typed_by_key(&rev, "Own.esp", 0x803)
            .unwrap()
            .payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                internal_version: 132,
                ..
            }
        )
    ));
    let unlisted = doc.find_form("Own.esp", 0x802).unwrap();
    let unlisted_win = doc.inspect_typed_form(&rev, unlisted).unwrap();
    assert!(matches!(
        unlisted_win.payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                record_type: FOURCC_SCOL,
                internal_version: 121,
                supported_version: 131,
                supported_versions,
                reason: "scol_internal_version_not_observed",
            }
        ) if supported_versions == [71,126,131]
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

use crate::typed_version::{compare_sides, version_availability_unavailable};

const RECORD_FLAG_DELETED: u32 = 0x0000_0020;
const RECORD_FLAG_IGNORED: u32 = 0x0000_1000;

#[test]
fn scol_availability_tombstone_ignored_blocked() {
    let v131_body = body(RAW, &[]);
    let base = vec![
        record_ver(b"SCOL", 0xB01, RECORD_FLAG_DELETED, 131, &v131_body),
        record_ver(b"SCOL", 0xB02, RECORD_FLAG_IGNORED, 131, &v131_body),
        record_ver(
            b"SCOL",
            0xB03,
            RECORD_FLAG_IGNORED | RECORD_FLAG_DELETED,
            131,
            &v131_body,
        ),
        record_ver(b"SCOL", 0xB04, RECORD_FLAG_DELETED, 131, &v131_body),
        record_ver(b"SCOL", 0xB05, 0, 131, &v131_body),
    ];
    let patch_scol = vec![
        record_ver(b"SCOL", 0xB04, 0, 131, &v131_body),
        record_ver(b"SCOL", 0xB05, RECORD_FLAG_DELETED, 131, &v131_body),
    ];
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"SCOL", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, (patch_scol.len()) as u32, &[b"Base.esm\0"]),
                group(b"SCOL", &patch_scol),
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
        TypedVersionPayload::ScolV131 { .. }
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
            FOURCC_SCOL,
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
fn scol_malformed_override_identifies_the_physical_field_on_either_side() {
    let mut bad = RAW;
    bad[3] = &[1; 3];
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 1, &[]),
                group(
                    b"SCOL",
                    &[record_ver(b"SCOL", 0x850, 0, 131, &body(RAW, &[]))],
                ),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 1, &[b"Base.esm\0"]),
                group(
                    b"SCOL",
                    &[record_ver(b"SCOL", 0x850, 0, 131, &body(bad, &[]))],
                ),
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
        TypedRecordErrorKind::UnsupportedScolLayout {
            tag: ck_fields::FOURCC_DATA,
            subrecord_index: Some(4),
            offset: Some(err.header_offset + 24 + 44),
            reason: "invalid_data_length"
        }
    );
    assert!(doc.inspect_typed_version(&rev, &sel, v(0)).is_ok());
    assert!(
        matches!(doc.inspect_typed_version(&rev,&sel,v(1)),Err(Error::MalformedRecord(e)) if e==err)
    );
    for pair in [[v(0), v(1)], [v(1), v(0)]] {
        assert!(
            matches!(doc.compare_typed_versions(&rev,&sel,pair),Err(Error::MalformedRecord(e)) if e==err)
        );
    }
    doc.check_revision(&rev).unwrap();
}
mod installed;

#[test]
fn scol_legacy_cross_version_comparison_and_budget() {
    use TypedFieldDifference::*;
    let model = [&[1; 32][..], &[0]].concat();
    let make = |v, id| {
        let mut b = [
            sub(b"EDID", b"E\0"),
            sub(b"OBND", &[0; 12]),
            sub(b"FULL", &[v as u8]),
        ]
        .concat();
        if v != 71 {
            b.extend(sub(b"MODL", &model));
        }
        if v == 131 {
            b.extend(sub(b"ONAM", &[1; 4]));
            b.extend(sub(b"DATA", &[2; 28]));
        }
        record_ver(b"SCOL", id, 0, v, &b)
    };
    let cases = [(71, 126), (71, 131), (126, 131), (71, 71), (126, 126)];
    let records = |patch| {
        cases
            .iter()
            .enumerate()
            .map(|(i, &(a, b))| make(if patch { b } else { a }, 0x810 + i as u32))
            .collect::<Vec<_>>()
    };
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, 5, &[]), group(b"SCOL", &records(false))].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 5, &[b"Base.esm\0"]), group(b"SCOL", &records(true))].concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;
    for (i, (l, r)) in cases.into_iter().enumerate() {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810 + i as u32)
            .unwrap();
        let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        if r != 131 {
            let TypedInspectionPayload::ScolLegacy { fields, .. } = &win.payload else {
                panic!()
            };
            assert_eq!(fields.modl().is_some(), r == 126);
            doc.inspect_typed_form_with_budget(&rev, sel.handle(), win.result_bytes)
                .unwrap();
            assert!(matches!(
                doc.inspect_typed_form_with_budget(&rev, sel.handle(), win.result_bytes - 1),
                Err(Error::ResultBudgetExceeded { .. })
            ));
        }
        let base = doc.inspect_typed_version(&rev, &sel, v(0)).unwrap();
        assert!(!base.version.provenance.is_winner);
        assert_eq!(base.version.provenance.internal_version, l);
        doc.inspect_typed_version_with_budget(&rev, &sel, v(0), base.result_bytes)
            .unwrap();
        assert!(matches!(
            doc.inspect_typed_version_with_budget(&rev, &sel, v(0), base.result_bytes - 1),
            Err(Error::ResultBudgetExceeded { .. })
        ));
        for (pair, a, b) in [([v(0), v(1)], l, r), ([v(1), v(0)], r, l)] {
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            let TypedVersionCompareOutcome::ScolLegacy(d) = &cmp.outcome else {
                panic!()
            };
            assert_eq!(
                d.fields.modl,
                match (a, b) {
                    (71, 71) => BothAbsent,
                    (71, _) => AddedOnRight,
                    (_, 71) => RemovedOnRight,
                    _ => Same,
                }
            );
            assert_eq!(d.fields.pairs, if r == 131 { DifferentValue } else { Same });
            assert_eq!((d.fields.edid, d.fields.obnd), (Same, Same));
            assert_eq!(d.any_known_field_different, l != r);
            assert_eq!(cmp.metadata_differences.internal_version, l != r);
            assert!(
                cmp.read_only && !d.opaque_fields_compared && !cmp.full_record_equality_claimed
            );
            let exact = size_of::<TypedVersionComparison>()
                + size_of::<ScolVersionDiff>()
                + cmp
                    .sides
                    .iter()
                    .map(|side| match &side.payload {
                        TypedVersionPayload::ScolLegacy {
                            fields,
                            opaque_fields,
                            ..
                        } => {
                            fields.allocated_bytes()
                                + opaque_fields.capacity() * size_of::<TypedOpaqueField>()
                        }
                        TypedVersionPayload::ScolV131 {
                            fields,
                            opaque_fields,
                            ..
                        } => {
                            fields.allocated_bytes()
                                + opaque_fields.capacity() * size_of::<TypedOpaqueField>()
                        }
                        _ => panic!(),
                    })
                    .sum::<usize>();
            assert_eq!(cmp.result_bytes, exact);
            doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
                .unwrap();
            assert!(
                matches!(doc.compare_typed_versions_with_budget(&rev,&sel,pair,exact-1),Err(Error::ResultBudgetExceeded{requested_bytes,..}) if requested_bytes==exact)
            );
        }
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
