use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

mod installed;

const TAGS: [&[u8; 4]; 8] = [
    b"EDID", b"OBND", b"MODL", b"MODT", b"DATA", b"SNAM", b"LNAM", b"DNAM",
];
const ORDERS: [&[usize]; 5] = [
    &[0, 1, 4, 6, 7],
    &[0, 1, 2, 3, 4, 7],
    &[0, 1, 2, 3, 4, 6, 7],
    &[0, 1, 2, 3, 4, 5, 7],
    &[0, 1, 2, 3, 4, 5, 6, 7],
];
fn body(order: &[usize], changed: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &i in order {
        let mut raw = match i {
            1 => vec![1; 12],
            3 => vec![2; 20],
            4..=7 => vec![3; 4],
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
    open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 1, &[]),
                group(b"ADDN", &[record_ver(b"ADDN", 0x810, 0, 131, &left)]),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), group(b"ADDN", &[right])].concat(),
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
fn addn_independent_diffs_shared_budget_and_read_only() {
    assert_eq!(size_of::<AddnV131Fields>(), 2 * size_of::<usize>());
    for order in ORDERS {
        for changed in order.iter().copied().chain([12]) {
            let mut doc = pair(
                body(order, 12),
                record_ver(b"ADDN", 0x810, 0, 131, &body(order, changed)),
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
            let TypedInspectionPayload::AddnV131 { fields: w, .. } = &winner.payload else {
                panic!()
            };
            let TypedVersionPayload::AddnV131 { fields: f, .. } = &physical.version.payload else {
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
                let TypedVersionCompareOutcome::AddnV131(diff) = cmp.outcome else {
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
                let exact = both + size_of::<AddnVersionDiff>();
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
fn statuses(d: AddnFieldDiffs) -> [TypedFieldDifference; 8] {
    [
        d.edid, d.obnd, d.modl, d.modt, d.data, d.snam, d.lnam, d.dnam,
    ]
}

#[test]
fn addn_presence_both_directions() {
    for order in ORDERS {
        let doc = pair(
            body(ORDERS[1], 12),
            record_ver(b"ADDN", 0x810, 0, 131, &body(order, 12)),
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
            let TypedVersionCompareOutcome::AddnV131(diff) = cmp.outcome else {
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
fn addn_rejects_unobserved_versions_and_preserves_availability_and_malformed_provenance() {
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
            record_ver(b"ADDN", 0x810, flags, version, &payload),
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
                matches!(winner.unwrap().payload,TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion{supported_version:131,supported_versions,reason:"addn_internal_version_not_observed",..}) if supported_versions==[72,96,99,109,111,112,116,118,119,120,122,124,126,127,128,129,130,131])
            );
            assert!(
                matches!(side.unwrap().version.payload,TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion{supported_version:131,supported_versions,..}) if supported_versions==[72,96,99,109,111,112,116,118,119,120,122,124,126,127,128,129,130,131])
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
                0x400 => "unobserved_addn_flags",
                _ => "compressed_addn_not_supported",
            };
            assert!(
                matches!(e.kind,TypedRecordErrorKind::UnsupportedAddnLayout{reason,..} if reason==expected)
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
fn addn_owned_record_rejects_scalar_edits() {
    let buf = [
        tes4(0, 1, &[]),
        group(
            b"ADDN",
            &[record_ver(b"ADDN", 0x810, 0, 131, &body(ORDERS[0], 12))],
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
fn addn_legacy_and_current_comparison_and_shared_budget() {
    let doc = pair(
        body(ORDERS[4], 12),
        record_ver(b"ADDN", 0x810, 0, 128, &body(&[0, 1, 4, 7], 12)),
    );
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
    let TypedInspectionPayload::AddnLegacy { fields, .. } = &winner.payload else {
        panic!()
    };
    let limit = size_of::<TypedFormInspector>() + fields.allocated_bytes();
    assert_eq!(winner.result_bytes, limit);
    budget_failure(
        doc.inspect_typed_form_with_budget(&rev, sel.handle(), limit - 1)
            .unwrap_err(),
        limit,
    );
    let v = VersionSelector::Index;
    for (a, b) in [(0, 1), (1, 0), (1, 1)] {
        let cmp = doc
            .compare_typed_versions(&rev, &sel, [v(a), v(b)])
            .unwrap();
        let TypedVersionCompareOutcome::AddnLegacy(diff) = cmp.outcome else {
            panic!()
        };
        assert_eq!(
            cmp.sides[1].provenance.internal_version,
            if b == 1 { 128 } else { 131 }
        );
        assert_eq!(diff.any_known_field_different, a != b);
        for (i, d) in statuses(diff.fields).into_iter().enumerate() {
            use TypedFieldDifference::*;
            assert_eq!(
                d,
                if [0, 1, 4, 7].contains(&i) {
                    Same
                } else if a == b {
                    BothAbsent
                } else if a == 0 {
                    RemovedOnRight
                } else {
                    AddedOnRight
                }
            );
        }
        let size = cmp.result_bytes;
        doc.compare_typed_versions_with_budget(&rev, &sel, [v(a), v(b)], size)
            .unwrap();
        budget_failure(
            doc.compare_typed_versions_with_budget(&rev, &sel, [v(a), v(b)], size - 1)
                .unwrap_err(),
            size,
        );
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
