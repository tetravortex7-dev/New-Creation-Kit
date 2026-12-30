use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

mod installed;

const TAGS: [&[u8; 4]; 12] = [
    b"EDID", b"OBND", b"TX00", b"TX01", b"TX02", b"TX03", b"TX04", b"TX05", b"TX07", b"DODT",
    b"DNAM", b"MNAM",
];
const ORDERS: [&[usize]; 5] = [
    &[0, 1, 2, 3, 6, 4, 8, 10],
    &[0, 1, 2, 3, 5, 8, 9, 10],
    &[0, 1, 9, 10, 11],
    &[0, 1, 2, 3, 7, 8, 9, 10],
    &[0, 1, 10],
];
fn body(order: &[usize], changed: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &i in order {
        let mut raw = match i {
            1 => vec![1; 12],
            9 => vec![2; 36],
            10 => vec![3; 2],
            _ => vec![0xff, 0],
        };
        if i == changed {
            raw[0] ^= 1;
        }
        bytes.extend(sub(TAGS[i], &raw));
    }
    bytes
}
fn pair(left: Vec<u8>, right: Vec<u8>) -> Document {
    pair_version(131, left, right)
}
fn pair_version(v: u16, left: Vec<u8>, right: Vec<u8>) -> Document {
    open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 1, &[]),
                group(b"TXST", &[record_ver(b"TXST", 0x810, 0, v, &left)]),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), group(b"TXST", &[right])].concat(),
            true,
        ),
    ])
}

fn budget_failure(e: Error, n: usize) {
    assert!(
        matches!(e,Error::ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==n && budget_bytes==n-1)
    );
}

#[test]
fn txst_independent_diffs_shared_budget_and_read_only() {
    assert_eq!(size_of::<TxstV131Fields>(), 2 * size_of::<usize>());
    for order in ORDERS {
        for changed in order.iter().copied().chain([12]) {
            let mut doc = pair(
                body(order, 12),
                record_ver(b"TXST", 0x810, 0, 131, &body(order, changed)),
            );
            let rev = doc.revision();
            let sel = doc.select_form(&rev, "Base.esm", 0x810).unwrap();
            let form = sel.handle();
            let v = VersionSelector::Index;
            let winner = doc.inspect_typed_form(&rev, form).unwrap();
            let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
            assert!(
                winner.read_only && physical.read_only && physical.version.provenance.is_winner
            );
            assert_eq!(
                winner.winner_header_offset,
                Some(physical.version.provenance.header_offset)
            );
            let TypedInspectionPayload::TxstV131 { fields: w, .. } = &winner.payload else {
                panic!()
            };
            let TypedVersionPayload::TxstV131 { fields: f, .. } = &physical.version.payload else {
                panic!()
            };
            assert_eq!(w, f);
            for other in [
                doc.inspect_typed_selected(&rev).unwrap(),
                doc.inspect_typed_selection(&rev, &sel).unwrap(),
                doc.inspect_typed_by_key(&rev, "Base.esm", 0x810).unwrap(),
            ] {
                assert_eq!(winner.payload, other.payload);
            }
            let win = size_of::<TypedFormInspector>() + w.allocated_bytes();
            assert_eq!(winner.result_bytes, win);
            doc.inspect_typed_form_with_budget(&rev, form, win).unwrap();
            budget_failure(
                doc.inspect_typed_form_with_budget(&rev, form, win - 1)
                    .unwrap_err(),
                win,
            );
            let ver = size_of::<TypedVersionInspector>() + f.allocated_bytes();
            assert_eq!(physical.result_bytes, ver);
            doc.inspect_typed_version_with_budget(&rev, &sel, v(1), ver)
                .unwrap();
            budget_failure(
                doc.inspect_typed_version_with_budget(&rev, &sel, v(1), ver - 1)
                    .unwrap_err(),
                ver,
            );
            for selectors in [[v(0), v(1)], [v(1), v(0)]] {
                let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
                assert!(cmp.read_only && !cmp.full_record_equality_claimed);
                assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
                let TypedVersionCompareOutcome::TxstV131(diff) = cmp.outcome else {
                    panic!()
                };
                assert!(!diff.opaque_fields_compared);
                assert_eq!((diff.left_opaque_fields, diff.right_opaque_fields), (0, 0));
                let d = diff.fields;
                for (i, status) in statuses(d).into_iter().enumerate() {
                    assert_eq!(
                        status,
                        if i == changed {
                            TypedFieldDifference::DifferentValue
                        } else if !order.contains(&i) {
                            TypedFieldDifference::BothAbsent
                        } else {
                            TypedFieldDifference::Same
                        }
                    );
                }
                assert_eq!(diff.any_known_field_different, changed < 12);
                let both = size_of::<TypedVersionComparison>() + 2 * f.allocated_bytes();
                let exact = both + size_of::<TxstVersionDiff>();
                assert_eq!(cmp.result_bytes, exact);
                doc.compare_typed_versions_with_budget(&rev, &sel, selectors, exact)
                    .unwrap();
                for n in [both, exact] {
                    budget_failure(
                        doc.compare_typed_versions_with_budget(&rev, &sel, selectors, n - 1)
                            .unwrap_err(),
                        n,
                    );
                }
            }
            assert!(matches!(
                doc.execute(Command::SetGlobFltv {
                    revision: rev.clone(),
                    form,
                    bits: 1
                }),
                Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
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
    }
}
fn statuses(d: TxstFieldDiffs) -> [TypedFieldDifference; 12] {
    [
        d.edid, d.obnd, d.tx00, d.tx01, d.tx02, d.tx03, d.tx04, d.tx05, d.tx07, d.dodt, d.dnam,
        d.mnam,
    ]
}

#[test]
fn txst_presence_both_directions() {
    for order in ORDERS {
        let doc = pair(
            body(ORDERS[4], 12),
            record_ver(b"TXST", 0x810, 0, 131, &body(order, 12)),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let v = VersionSelector::Index;
        use TypedFieldDifference::*;
        for (selectors, change) in [([v(0), v(1)], AddedOnRight), ([v(1), v(0)], RemovedOnRight)] {
            let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
            let TypedVersionCompareOutcome::TxstV131(diff) = cmp.outcome else {
                panic!()
            };
            for (i, status) in statuses(diff.fields).into_iter().enumerate() {
                assert_eq!(
                    status,
                    if ORDERS[4].contains(&i) {
                        Same
                    } else if order.contains(&i) {
                        change
                    } else {
                        BothAbsent
                    }
                );
            }
            assert_eq!(diff.any_known_field_different, order != ORDERS[4]);
        }
    }
}
#[test]
fn txst_rejects_unobserved_version_and_preserves_availability_and_malformed_provenance() {
    let v = VersionSelector::Index;
    for (flags, version) in [
        (0, 125),
        (0, 130),
        (0x20, 131),
        (0x1000, 131),
        (0x400, 131),
        (0x40000, 131),
        (0, 131),
    ] {
        let plain = sub(b"EDID", b"x\0");
        let payload = if flags == ck_format::RECORD_FLAG_COMPRESSED {
            crate::npc_tests::zlib_deflate_payload(&plain)
        } else {
            plain
        };
        let doc = pair(
            body(ORDERS[0], 12),
            record_ver(b"TXST", 0x810, flags, version, &payload),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle());
        let side = doc.inspect_typed_version(&rev, &sel, v(1));
        let cmp = doc.compare_typed_versions(&rev, &sel, [v(0), v(1)]);
        if version == 125 {
            assert!(
                matches!(winner.unwrap().payload,TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion{supported_version:131,supported_versions,reason:"txst_internal_version_not_observed",..}) if supported_versions==installed::legacy::VERSIONS)
            );
            assert!(
                matches!(side.unwrap().version.payload,TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion{supported_version:131,supported_versions,..}) if supported_versions==installed::legacy::VERSIONS)
            );
        } else if flags == 0x20 {
            assert!(matches!(
                side.unwrap().version.payload,
                TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
                    is_tombstone: true,
                    ..
                })
            ));
        } else if flags == 0x1000 {
            assert!(matches!(
                side.unwrap().version.payload,
                TypedVersionPayload::Unavailable(TypedVersionUnavailable::IgnoredVersion { .. })
            ));
        } else {
            let Error::MalformedRecord(e) = winner.unwrap_err() else {
                panic!()
            };
            assert_eq!(e.plugin.as_str(), "patch.esp");
            let expected = match flags {
                0 => "missing_required_field",
                0x400 => "unobserved_txst_flags",
                _ => "compressed_txst_not_supported",
            };
            assert!(
                matches!(e.kind,TypedRecordErrorKind::UnsupportedTxstLayout{reason,..} if reason==expected)
            );
            for err in [
                side.unwrap_err(),
                cmp.unwrap_err(),
                doc.compare_typed_versions(&rev, &sel, [v(1), v(0)])
                    .unwrap_err(),
            ] {
                assert!(matches!(err,Error::MalformedRecord(other) if other==e));
            }
            continue;
        }
        assert!(matches!(
            cmp.unwrap().outcome,
            TypedVersionCompareOutcome::Unavailable(
                TypedVersionCompareUnavailable::SideUnavailable {
                    left_available: true,
                    right_available: false,
                    ..
                }
            )
        ));
    }
}

#[test]
fn txst_owned_record_rejects_scalar_edits() {
    let buf = [
        tes4(0, 1, &[]),
        group(
            b"TXST",
            &[record_ver(b"TXST", 0x810, 0, 131, &body(ORDERS[0], 12))],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![PluginInput::from_memory("Own.esp", buf, true)]);
    let rev = doc.revision();
    let form = doc.find_form("Own.esp", 0x810).unwrap();
    assert!(matches!(
        doc.execute(Command::SetGlobFltv {
            revision: rev.clone(),
            form,
            bits: 1
        }),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn txst_cross_version_comparisons_keep_raw_values_and_budget() {
    for &(version, suffix, _) in installed::legacy::MATRIX {
        let order = format!("EDID OBND {suffix}")
            .split_whitespace()
            .map(|s| TAGS.iter().position(|t| s.as_bytes() == *t).unwrap())
            .collect::<Vec<_>>();
        let doc = pair(
            body(ORDERS[0], 12),
            record_ver(b"TXST", 0x810, 0, version, &body(&order, 0)),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let v = VersionSelector::Index;
        let left = doc.inspect_typed_version(&rev, &sel, v(0)).unwrap();
        let right = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        let TypedVersionPayload::TxstV131 { fields: l, .. } = left.version.payload else {
            panic!()
        };
        let TypedVersionPayload::TxstLegacy { fields: r, .. } = right.version.payload else {
            panic!()
        };
        assert_eq!(right.version.provenance.internal_version, version);
        let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        assert!(matches!(&win.payload,TypedInspectionPayload::TxstLegacy{fields:f,..} if f==&r));
        assert_eq!(
            win.result_bytes,
            size_of::<TypedFormInspector>() + r.allocated_bytes()
        );
        for (selectors, a, b) in [
            ([v(0), v(1)], &l, &r),
            ([v(1), v(0)], &r, &l),
            ([v(1), v(1)], &r, &r),
        ] {
            let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
            let TypedVersionCompareOutcome::TxstLegacy(d) = cmp.outcome else {
                panic!()
            };
            for (tag, status) in TAGS.iter().zip(statuses(d.fields)) {
                use TypedFieldDifference::*;
                assert_eq!(
                    status,
                    match (a.raw(tag), b.raw(tag)) {
                        (None, None) => BothAbsent,
                        (Some(_), None) => RemovedOnRight,
                        (None, Some(_)) => AddedOnRight,
                        (Some(x), Some(y)) if x == y => Same,
                        _ => DifferentValue,
                    }
                );
            }
            assert_eq!(
                d.any_known_field_different,
                a.raw(b"EDID") != b.raw(b"EDID")
            );
            assert!(
                cmp.read_only && !cmp.full_record_equality_claimed && !d.opaque_fields_compared
            );
            let n = size_of::<TypedVersionComparison>()
                + a.allocated_bytes()
                + b.allocated_bytes()
                + size_of::<TxstVersionDiff>();
            assert_eq!(cmp.result_bytes, n);
            doc.compare_typed_versions_with_budget(&rev, &sel, selectors, n)
                .unwrap();
            budget_failure(
                doc.compare_typed_versions_with_budget(&rev, &sel, selectors, n - 1)
                    .unwrap_err(),
                n,
            );
        }
        assert!(!doc.is_dirty());
        doc.check_revision(&rev).unwrap();
    }
}

#[test]
fn txst_compares_different_legacy_versions_without_inferring_semantics() {
    let doc = pair_version(
        64,
        body(&[0, 1, 2, 10, 11], 12),
        record_ver(b"TXST", 0x810, 0, 60, &body(&[0, 1, 2, 3, 9, 10], 12)),
    );
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    let v = VersionSelector::Index;
    use TypedFieldDifference::*;
    for (a, b, new, gone) in [
        (0, 1, AddedOnRight, RemovedOnRight),
        (1, 0, RemovedOnRight, AddedOnRight),
    ] {
        let cmp = doc
            .compare_typed_versions(&rev, &sel, [v(a), v(b)])
            .unwrap();
        assert!(
            cmp.metadata_differences.internal_version
                && cmp.read_only
                && !cmp.full_record_equality_claimed
        );
        let TypedVersionCompareOutcome::TxstLegacy(d) = cmp.outcome else {
            panic!()
        };
        assert_eq!(
            statuses(d.fields),
            [
                Same, Same, Same, new, BothAbsent, BothAbsent, BothAbsent, BothAbsent, BothAbsent,
                new, Same, gone
            ]
        );
        assert!(d.any_known_field_different);
    }
}
