use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

const TAGS: [&[u8; 4]; 6] = [b"EDID", b"OBND", b"MODL", b"DATA", b"SNAM", b"QNAM"];
const RAW: [Option<&[u8]>; 6] = [
    Some(b"E\0"),
    Some(&[0; 12]),
    Some(b"M\0"),
    Some(&[1; 5]),
    Some(&[2; 4]),
    Some(&[3; 4]),
];
fn body(parts: [Option<&[u8]>; 6], opaque: &[u8]) -> Vec<u8> {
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
fn cont_comparison_independent_fields_absences_opaque_provenance_and_shared_result_budget() {
    let mut base = vec![];
    let mut patch = vec![];

    for i in 0..9 {
        let mut l = RAW;
        if i == 8 {
            l[4] = None;
            l[5] = None;
        }
        let mut r = l;
        match i {
            0 => r[0] = Some(b"R\0"),
            1 => r[1] = Some(&[1; 12]),
            2 => r[2] = Some(b"N\0"),
            3 => r[3] = Some(&[8; 5]),
            4 | 5 => r[i] = Some(&[8; 4]),
            6 => {
                r[4] = None;
                r[5] = None;
            }
            _ => {}
        }
        let id = 0x810 + i as u32;
        base.push(record_ver(b"CONT", id, 0, 131, &body(l, &[1])));
        patch.push(record_ver(b"CONT", id, 0, 131, &body(r, &[2])));
    }
    base.push(record_ver(b"CONT", 0x830, 0, 125, &[]));
    patch.push(record_ver(b"CONT", 0x830, 0, 131, &body(RAW, &[])));
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(1, base.len() as u32, &[]), group(b"CONT", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch.len() as u32, &[b"Base.esm\0"]),
                group(b"CONT", &patch),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let v = VersionSelector::Index;
    for i in 0..9 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810 + i as u32)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        let TypedInspectionPayload::ContV131 { fields: w, .. } = &winner.payload else {
            panic!()
        };
        let TypedVersionPayload::ContV131 { fields: f, .. } = &physical.version.payload else {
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
            TypedFieldOffset::SourceFile(_)
        ));
        for reverse in [false, true] {
            let pair = if reverse { [v(1), v(0)] } else { [v(0), v(1)] };
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && !cmp.metadata_differences.compression
                    && !cmp.metadata_differences.internal_version
            );
            let TypedVersionCompareOutcome::ContV131(diff) = &cmp.outcome else {
                panic!()
            };
            let ContVersionDiff {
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
            let mut d = [Same; 6];
            match i {
                0..=5 => d[i] = DifferentValue,
                6 => {
                    d[4] = if reverse {
                        AddedOnRight
                    } else {
                        RemovedOnRight
                    };
                    d[5] = d[4];
                }
                8 => {
                    d[4] = BothAbsent;
                    d[5] = BothAbsent;
                }
                _ => {}
            }
            assert_eq!(
                [
                    fields.edid,
                    fields.obnd,
                    fields.modl,
                    fields.data,
                    fields.snam,
                    fields.qnam
                ],
                d
            );
            let mut exact = size_of::<TypedVersionComparison>() + size_of::<ContVersionDiff>();
            for side in &cmp.sides {
                let TypedVersionPayload::ContV131 {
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
    let TypedVersionPayload::ContV131 {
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
fn cont_read_only_rejects_edit_on_active_own_record() {
    let buf = [
        tes4(0, 1, &[]),
        group(
            b"CONT",
            &[record_ver(b"CONT", 0x801, 0, 131, &body(RAW, &[]))],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![PluginInput::from_memory("Own.esp", buf, true)]);
    let rev = doc.revision();
    let form = doc.find_form("Own.esp", 0x801).unwrap();
    assert!(matches!(
        doc.inspect_typed_form(&rev, form).unwrap().payload,
        TypedInspectionPayload::ContV131 { .. }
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

mod installed;
