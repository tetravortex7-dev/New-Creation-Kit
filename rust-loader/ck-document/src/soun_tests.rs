use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

mod installed;

const TAGS: [&[u8; 4]; 4] = [b"EDID", b"OBND", b"SDSC", b"REPT"];
const ORDERS: [&[usize]; 2] = [&[0, 1, 2], &[0, 1, 2, 3]];
fn body_rept(order: &[usize], changed: usize, rept_len: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &i in order {
        let mut raw = match i {
            1 => vec![1; 12],
            2 => vec![2; 4],
            3 => vec![3; rept_len],
            _ => vec![0xff, 0],
        };
        if i == changed {
            raw[0] ^= 1;
        }
        bytes.extend(sub(TAGS[i], &raw));
    }
    bytes
}
fn body(order: &[usize], changed: usize) -> Vec<u8> {
    body_rept(order, changed, 9)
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
                group(b"SOUN", &[record_ver(b"SOUN", 0x810, 0, v, &left)]),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), group(b"SOUN", &[right])].concat(),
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
fn soun_independent_diffs_shared_budget_and_read_only() {
    assert_eq!(size_of::<SounV131Fields>(), 2 * size_of::<usize>());
    for order in ORDERS {
        for changed in order.iter().copied().chain([12]) {
            let mut doc = pair(
                body(order, 12),
                record_ver(b"SOUN", 0x810, 0, 131, &body(order, changed)),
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
            let TypedInspectionPayload::SounV131 { fields: w, .. } = &winner.payload else {
                panic!()
            };
            let TypedVersionPayload::SounV131 { fields: f, .. } = &physical.version.payload else {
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
                let TypedVersionCompareOutcome::SounV131(diff) = cmp.outcome else {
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
                let exact = both + size_of::<SounVersionDiff>();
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
fn statuses(d: SounFieldDiffs) -> [TypedFieldDifference; 4] {
    [d.edid, d.obnd, d.sdsc, d.rept]
}

#[test]
fn soun_presence_both_directions() {
    for order in ORDERS {
        let doc = pair(
            body(ORDERS[1], 12),
            record_ver(b"SOUN", 0x810, 0, 131, &body(order, 12)),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let v = VersionSelector::Index;
        use TypedFieldDifference::*;
        for (selectors, left, right) in [
            ([v(0), v(1)], ORDERS[1], order),
            ([v(1), v(0)], order, ORDERS[1]),
        ] {
            let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
            let TypedVersionCompareOutcome::SounV131(diff) = cmp.outcome else {
                panic!()
            };
            for (i, status) in statuses(diff.fields).into_iter().enumerate() {
                assert_eq!(
                    status,
                    match (left.contains(&i), right.contains(&i)) {
                        (true, true) => Same,
                        (true, false) => RemovedOnRight,
                        (false, true) => AddedOnRight,
                        (false, false) => BothAbsent,
                    }
                );
            }
            assert_eq!(diff.any_known_field_different, order != ORDERS[1]);
        }
    }
}
#[test]
fn soun_rejects_unobserved_version_and_preserves_availability_and_malformed_provenance() {
    let v = VersionSelector::Index;
    for (flags, version) in [
        (0, 125),
        (0, 114),
        (0, 130),
        (0, 113),
        (0x20, 131),
        (0x1000, 131),
        (0x20, 112),
        (0x1000, 112),
        (0x400, 131),
        (0x400, 112),
        (0x40000, 131),
        (0x40000, 112),
        (0, 131),
    ] {
        let plain = if version == 113 && flags == 0 {
            body(ORDERS[0], 12)
        } else {
            sub(b"EDID", b"x\0")
        };
        let payload = if flags == ck_format::RECORD_FLAG_COMPRESSED {
            crate::npc_tests::zlib_deflate_payload(&plain)
        } else {
            plain
        };
        let doc = pair(
            body(ORDERS[0], 12),
            record_ver(b"SOUN", 0x810, flags, version, &payload),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle());
        let side = doc.inspect_typed_version(&rev, &sel, v(1));
        let cmp = doc.compare_typed_versions(&rev, &sel, [v(0), v(1)]);
        if matches!(version, 114 | 125) {
            assert!(
                matches!(winner.unwrap().payload,TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion{supported_version:131,supported_versions,reason:"soun_internal_version_not_observed",..}) if supported_versions==installed::legacy::VERSIONS)
            );
            assert!(
                matches!(side.unwrap().version.payload,TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion{supported_version:131,supported_versions,reason:"soun_internal_version_not_observed",..}) if supported_versions==installed::legacy::VERSIONS)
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
            assert_eq!(e.internal_version, version);
            let expected = match flags {
                0 => "missing_required_field",
                0x400 => "unobserved_soun_flags",
                _ => "compressed_soun_not_supported",
            };
            assert!(
                matches!(e.kind,TypedRecordErrorKind::UnsupportedSounLayout{reason,..} if reason==expected)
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
fn soun_owned_record_rejects_scalar_edits() {
    for (version, payload) in [
        (131u16, body(ORDERS[0], 12)),
        (112u16, body_rept(ORDERS[1], 12, 8)),
    ] {
        let buf = [
            tes4(0, 1, &[]),
            group(b"SOUN", &[record_ver(b"SOUN", 0x810, 0, version, &payload)]),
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
}

#[test]
fn soun_cross_version_comparisons_keep_raw_values_widths_and_budget() {
    for &(version, rept, _) in installed::legacy::MATRIX {
        let legacy_body = match rept {
            None => body(ORDERS[0], 0),
            Some(w) => body_rept(ORDERS[1], 0, w as usize),
        };
        for current_order in ORDERS {
            let doc = pair(
                body(current_order, 12),
                record_ver(b"SOUN", 0x810, 0, version, &legacy_body),
            );
            let rev = doc.revision();
            let sel = doc
                .resolve_selection_by_key(&rev, "Base.esm", 0x810)
                .unwrap();
            let v = VersionSelector::Index;
            let left = doc.inspect_typed_version(&rev, &sel, v(0)).unwrap();
            let right = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
            let TypedVersionPayload::SounV131 { fields: l, .. } = left.version.payload else {
                panic!()
            };
            let TypedVersionPayload::SounLegacy { fields: r, .. } = right.version.payload else {
                panic!()
            };
            assert_eq!(right.version.provenance.internal_version, version);
            let win = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
            assert!(
                matches!(&win.payload, TypedInspectionPayload::SounLegacy { fields: f, .. } if f == &r)
            );
            assert_eq!(
                win.result_bytes,
                size_of::<TypedFormInspector>() + r.allocated_bytes()
            );
            for (selectors, a, b, cross) in [
                ([v(0), v(1)], &l, &r, true),
                ([v(1), v(0)], &r, &l, true),
                ([v(1), v(1)], &r, &r, false),
            ] {
                let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
                let TypedVersionCompareOutcome::SounLegacy(d) = cmp.outcome else {
                    panic!()
                };
                assert_eq!(cmp.metadata_differences.internal_version, cross);
                let mut any_diff = false;
                for (tag, status) in TAGS.iter().zip(statuses(d.fields)) {
                    use TypedFieldDifference::*;
                    let expected = match (a.raw(tag), b.raw(tag)) {
                        (None, None) => BothAbsent,
                        (Some(_), None) => RemovedOnRight,
                        (None, Some(_)) => AddedOnRight,
                        (Some(x), Some(y)) if x == y => Same,
                        _ => DifferentValue,
                    };
                    assert_eq!(status, expected);
                    any_diff |= expected.is_different();
                }
                assert_eq!(d.any_known_field_different, any_diff);
                assert!(
                    cmp.read_only && !cmp.full_record_equality_claimed && !d.opaque_fields_compared
                );
                let n = size_of::<TypedVersionComparison>()
                    + a.allocated_bytes()
                    + b.allocated_bytes()
                    + size_of::<SounVersionDiff>();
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
}

#[test]
fn soun_compares_legacy_pairs_for_presence_and_rept_width() {
    use TypedFieldDifference::*;
    let cases = [
        (
            112u16,
            body_rept(ORDERS[1], 12, 8),
            113u16,
            body_rept(ORDERS[1], 12, 9),
            DifferentValue,
            DifferentValue,
            true,
        ),
        (
            57u16,
            body(ORDERS[0], 12),
            112u16,
            body_rept(ORDERS[1], 12, 8),
            AddedOnRight,
            RemovedOnRight,
            true,
        ),
        (
            57u16,
            body(ORDERS[0], 12),
            113u16,
            body_rept(ORDERS[1], 12, 9),
            AddedOnRight,
            RemovedOnRight,
            true,
        ),
        (
            112u16,
            body(ORDERS[0], 12),
            126u16,
            body(ORDERS[0], 12),
            BothAbsent,
            BothAbsent,
            false,
        ),
        (
            112u16,
            body_rept(ORDERS[1], 12, 8),
            131u16,
            body_rept(ORDERS[1], 12, 9),
            DifferentValue,
            DifferentValue,
            true,
        ),
    ];
    for (v0, b0, v1, b1, forward_rept, reverse_rept, any_diff) in cases {
        let doc = pair_version(v0, b0, record_ver(b"SOUN", 0x810, 0, v1, &b1));
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let v = VersionSelector::Index;
        for (selectors, rept_diff) in [([v(0), v(1)], forward_rept), ([v(1), v(0)], reverse_rept)] {
            let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
            assert!(
                cmp.metadata_differences.internal_version
                    && cmp.read_only
                    && !cmp.full_record_equality_claimed
            );
            let TypedVersionCompareOutcome::SounLegacy(d) = cmp.outcome else {
                panic!()
            };
            assert_eq!(statuses(d.fields), [Same, Same, Same, rept_diff]);
            assert_eq!(d.any_known_field_different, any_diff);
        }
    }
}
