use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

const TAGS: [&[u8; 4]; 7] = [
    b"EDID", b"OBND", b"MODL", b"PNAM", b"SNAM", b"VNAM", b"FNAM",
];
const RAW: [Option<&[u8]>; 7] = [
    Some(b"E\0"),
    Some(&[0; 12]),
    Some(b"M\0"),
    Some(&[1; 4]),
    Some(&[2; 4]),
    None,
    Some(&[3; 2]),
];
fn body(parts: [Option<&[u8]>; 7], opaque: &[u8]) -> Vec<u8> {
    let mut b: Vec<_> = TAGS
        .into_iter()
        .zip(parts)
        .filter_map(|(t, v)| v.map(|v| sub(t, v)))
        .flatten()
        .collect();
    b.extend(sub(b"FULL", opaque));
    b
}
#[test]
fn acti_comparison_independent_fields_absences_opaque_provenance_and_shared_result_budget() {
    let mut base = vec![];
    let mut patch = vec![];
    let optional = [0, 2, 4, 5];
    for i in 0..13 {
        let mut l = RAW;
        if matches!(i, 5 | 10) {
            l[4] = None;
            l[5] = Some(&[4; 4]);
        }
        if i == 11 {
            for n in optional {
                l[n] = None
            }
        }
        let mut r = l;
        match i {
            0 => r[i] = Some(b"R\0"),
            1 => r[i] = Some(&[1; 12]),
            2 => r[i] = Some(b"N\0"),
            3..=5 => r[i] = Some(&[8; 4]),
            6 => r[i] = Some(&[9; 2]),
            7..=10 => r[optional[i - 7]] = None,
            _ => {}
        }
        let id = 0x810 + i as u32;
        base.push(record_ver(b"ACTI", id, 0, 131, &body(l, &[1])));
        patch.push(record_ver(
            b"ACTI",
            id,
            ck_format::RECORD_FLAG_COMPRESSED,
            131,
            &crate::npc_tests::zlib_deflate_payload(&body(r, &[2])),
        ));
    }
    base.push(record_ver(b"ACTI", 0x830, 0, 125, &[]));
    patch.push(record_ver(b"ACTI", 0x830, 0, 131, &body(RAW, &[])));
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"ACTI", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch.len() as u32, &[b"Base.esm\0"]),
                group(b"ACTI", &patch),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;
    for i in 0..13 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810 + i as u32)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        let TypedInspectionPayload::ActiV131 { fields: w, .. } = &winner.payload else {
            panic!()
        };
        let TypedVersionPayload::ActiV131 { fields: f, .. } = &physical.version.payload else {
            panic!()
        };
        assert_eq!(w, f);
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
            TypedFieldOffset::DecodedBody(_)
        ));
        for reverse in [false, true] {
            let pair = if reverse { [v(1), v(0)] } else { [v(0), v(1)] };
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && cmp.metadata_differences.compression
                    && !cmp.metadata_differences.internal_version
            );
            let TypedVersionCompareOutcome::ActiV131(diff) = &cmp.outcome else {
                panic!()
            };
            let ActiVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields: 1,
                right_opaque_fields: 1,
                opaque_fields_compared: false,
            } = **diff
            else {
                panic!()
            };
            assert_eq!(any_known_field_different, i < 11);
            use TypedFieldDifference::*;
            let mut d = [Same; 7];
            d[if matches!(i, 5 | 10) { 4 } else { 5 }] = BothAbsent;
            match i {
                0..=6 => d[i] = DifferentValue,
                7..=10 => {
                    d[optional[i - 7]] = if reverse {
                        AddedOnRight
                    } else {
                        RemovedOnRight
                    }
                }
                11 => {
                    for n in optional {
                        d[n] = BothAbsent
                    }
                }
                _ => {}
            }
            assert_eq!(
                [
                    fields.edid,
                    fields.obnd,
                    fields.modl,
                    fields.pnam,
                    fields.snam,
                    fields.vnam,
                    fields.fnam
                ],
                d
            );
            let mut exact = size_of::<TypedVersionComparison>() + size_of::<ActiVersionDiff>();
            for side in &cmp.sides {
                let TypedVersionPayload::ActiV131 {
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
                Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes }) if requested_bytes == exact && budget_bytes == exact-1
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
            internal_version: 125,
            supported_versions,
            ..
        }) if supported_versions == ACTI_SUPPORTED_INTERNAL_VERSIONS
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
    let TypedVersionPayload::ActiV131 {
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
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
#[test]
fn acti_and_door_valid_active_own_edits_rejected_without_state_change() {
    let door = [
        sub(b"EDID", b"D\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"FNAM", &[0]),
    ]
    .concat();
    let src = [
        tes4(0, 3, &[]),
        group(
            b"ACTI",
            &[
                record_ver(b"ACTI", 0x801, 0, 131, &body(RAW, &[])),
                record_ver(b"ACTI", 0x803, 0, 126, &body(RAW, &[])),
            ],
        ),
        group(b"DOOR", &[record_ver(b"DOOR", 0x802, 0, 131, &door)]),
    ]
    .concat();
    let mut doc = open_doc(vec![PluginInput::from_memory("Own.esp", src, true)]);
    let rev = doc.revision();
    for id in [0x801, 0x802, 0x803] {
        let form = doc.find_form("Own.esp", id).unwrap();
        let info = doc.inspect_typed_form(&rev, form).unwrap();
        assert!(matches!(
            (id, info.payload),
            (0x801, TypedInspectionPayload::ActiV131 { .. })
                | (0x802, TypedInspectionPayload::DoorV131 { .. })
                | (0x803, TypedInspectionPayload::ActiLegacy { .. })
        ));
        assert!(matches!(
            doc.execute(Command::SetGlobFltv {
                revision: rev.clone(),
                form,
                bits: 1
            }),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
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
mod installed;

#[test]
fn acti_legacy_compare_both_directions_and_exact_shared_charge() {
    let mut alt = RAW;
    alt[0] = None;
    alt[1] = Some(&[7; 12]);
    alt[2] = None;
    alt[3] = Some(&[8; 4]);
    alt[4] = None;
    alt[5] = Some(&[9; 4]);
    alt[6] = Some(&[10; 2]);
    let inputs = [
        (54, "Base.esm", RAW),
        (130, "Older.esp", RAW),
        (131, "Newer.esp", alt),
    ];
    let doc = open_doc(
        inputs
            .into_iter()
            .enumerate()
            .map(|(i, (ver, name, parts))| {
                PluginInput::from_memory(
                    name,
                    [
                        tes4(
                            u32::from(i == 0),
                            1,
                            if i == 0 { &[] } else { &[b"Base.esm\0"] },
                        ),
                        group(
                            b"ACTI",
                            &[record_ver(b"ACTI", 0x810, 0, ver, &body(parts, &[i as u8]))],
                        ),
                    ]
                    .concat(),
                    i == 2,
                )
            })
            .collect(),
    );
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    use TypedFieldDifference::*;
    for (li, ri) in [(0, 0), (0, 1), (1, 0), (0, 2), (2, 0)] {
        let pair = [VersionSelector::Index(li), VersionSelector::Index(ri)];
        let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
        assert!(cmp.read_only && !cmp.full_record_equality_claimed);
        assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
        assert_eq!(cmp.metadata_differences.internal_version, li != ri);
        let TypedVersionCompareOutcome::ActiLegacy(d) = &cmp.outcome else {
            panic!()
        };
        let mut exact = size_of::<TypedVersionComparison>() + size_of::<ActiVersionDiff>();
        for (side, idx) in cmp.sides.iter().zip([li, ri]) {
            assert_eq!(side.provenance.internal_version, inputs[idx].0);
            let (fields, opaque) = match (&side.payload, idx) {
                (
                    TypedVersionPayload::ActiLegacy {
                        fields,
                        opaque_fields,
                        ..
                    },
                    0 | 1,
                )
                | (
                    TypedVersionPayload::ActiV131 {
                        fields,
                        opaque_fields,
                        ..
                    },
                    2,
                ) => (fields, opaque_fields),
                _ => panic!(),
            };
            exact += fields.allocated_bytes() + opaque.capacity() * size_of::<TypedOpaqueField>();
        }
        let f = &d.fields;
        let cross = li == 2 || ri == 2;
        assert_eq!(d.any_known_field_different, cross);
        assert_eq!(
            (
                d.left_opaque_fields,
                d.right_opaque_fields,
                d.opaque_fields_compared
            ),
            (1, 1, false)
        );
        let gone = if li == 2 {
            AddedOnRight
        } else {
            RemovedOnRight
        };
        let new = if li == 2 {
            RemovedOnRight
        } else {
            AddedOnRight
        };
        assert_eq!(
            [f.edid, f.obnd, f.modl, f.pnam, f.snam, f.vnam, f.fnam],
            if cross {
                [
                    gone,
                    DifferentValue,
                    gone,
                    DifferentValue,
                    gone,
                    new,
                    DifferentValue,
                ]
            } else {
                [Same, Same, Same, Same, Same, BothAbsent, Same]
            }
        );
        assert_eq!(cmp.result_bytes, exact);
        assert_eq!(
            doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
                .unwrap()
                .result_bytes,
            exact
        );
        assert!(
            matches!(doc.compare_typed_versions_with_budget(&rev,&sel,pair,exact-1),Err(Error::ResultBudgetExceeded{requested_bytes,budget_bytes})if requested_bytes==exact&&budget_bytes==exact-1)
        );
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
