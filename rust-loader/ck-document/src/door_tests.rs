use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::FILE_FLAG_ESM;
use std::mem::size_of;

fn body(fields: [Option<&[u8]>; 6], opaque: &[u8]) -> Vec<u8> {
    let tags = [b"EDID", b"OBND", b"MODL", b"SNAM", b"ANAM", b"FNAM"];
    let mut body: Vec<u8> = tags
        .into_iter()
        .zip(fields)
        .filter_map(|(t, b)| b.map(|v| sub(t, v)))
        .flatten()
        .collect();
    body.extend(sub(b"ZZZZ", opaque));
    body
}
const FULL: [Option<&[u8]>; 6] = [
    Some(b"X\0"),
    Some(&[0; 12]),
    Some(b"M\0"),
    Some(&[2; 4]),
    Some(&[3; 4]),
    Some(&[4]),
];
#[test]
fn door_physical_winner_optional_comparison_metadata_and_shared_budget() {
    let mut base = vec![];
    let mut patch = vec![];
    for i in 0..11 {
        let mut rhs = FULL;
        match i {
            0 => rhs[0] = Some(b"Y\0"),
            1 => rhs[1] = Some(&[1; 12]),
            2 => rhs[2] = Some(b"N\0"),
            3 => rhs[3] = Some(&[7; 4]),
            4 => rhs[4] = Some(&[8; 4]),
            5 => rhs[5] = Some(&[9]),
            6..=8 => rhs[i - 4] = None,
            _ => {}
        }
        let mut lhs = FULL;
        if i == 10 {
            lhs[2..5].fill(None);
            rhs[2..5].fill(None)
        }
        let ver = if i == 9 {
            131
        } else if i % 2 == 0 {
            126
        } else {
            115
        };
        let id = 0x810 + i as u32;
        base.push(record_ver(b"DOOR", id, 0, ver, &body(lhs, &[1])));
        patch.push(record_ver(
            b"DOOR",
            id,
            ck_format::RECORD_FLAG_COMPRESSED,
            131,
            &crate::npc_tests::zlib_deflate_payload(&body(rhs, &[2])),
        ));
    }
    base.push(record_ver(b"DOOR", 0x825, 0, 120, &sub(b"OBND", &[0; 11])));
    patch.push(record_ver(b"DOOR", 0x825, 0, 115, &body(FULL, &[])));
    patch.push(record_ver(b"DOOR", 0x01000826, 0, 126, &sub(b"EDID", b"X")));
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(FILE_FLAG_ESM, base.len() as u32, &[]),
                group(b"DOOR", &base),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, patch.len() as u32, &[b"Base.esm\0"]),
                group(b"DOOR", &patch),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let page = doc
        .catalog_page(
            &rev,
            &CatalogQuery {
                record_type: Some(FOURCC_DOOR),
                ..Default::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 13);
    let v = VersionSelector::Index;
    for i in 0..11 {
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810 + i as u32)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
        let TypedInspectionPayload::DoorV131 { fields: w, .. } = &winner.payload else {
            panic!()
        };
        let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        let TypedVersionPayload::DoorV131 { fields: f, .. } = &physical.version.payload else {
            panic!()
        };
        assert_eq!(w, f);
        assert_eq!(w.edid().framing.offset, TypedFieldOffset::DecodedBody(6));
        assert!(winner.read_only && physical.read_only && physical.version.provenance.is_winner);
        assert_eq!(
            winner.winner_header_offset,
            Some(physical.version.provenance.header_offset)
        );
        assert_eq!(
            physical.version.provenance.plugin_name.as_str(),
            "patch.esp"
        );
        for rev_order in [false, true] {
            let pair = if rev_order {
                [v(1), v(0)]
            } else {
                [v(0), v(1)]
            };
            let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
            assert!(!cmp.full_record_equality_claimed && cmp.read_only);
            assert_eq!(cmp.metadata_differences.internal_version, i != 9);
            assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
            let (fields, any, lo, ro, opaque) = match &cmp.outcome {
                TypedVersionCompareOutcome::DoorV131 {
                    fields,
                    any_known_field_different,
                    left_opaque_fields,
                    right_opaque_fields,
                    opaque_fields_compared,
                } if i == 9 => (
                    fields,
                    *any_known_field_different,
                    *left_opaque_fields,
                    *right_opaque_fields,
                    *opaque_fields_compared,
                ),
                TypedVersionCompareOutcome::DoorLegacy {
                    fields,
                    any_known_field_different,
                    left_opaque_fields,
                    right_opaque_fields,
                    opaque_fields_compared,
                } if i != 9 => (
                    fields,
                    *any_known_field_different,
                    *left_opaque_fields,
                    *right_opaque_fields,
                    *opaque_fields_compared,
                ),
                _ => panic!(),
            };
            assert_eq!((any, lo, ro, opaque), (i < 9, 1, 1, false));
            use TypedFieldDifference::*;
            let mut expected = [Same; 6];
            match i {
                0..=5 => expected[i] = DifferentValue,
                6..=8 => {
                    expected[i - 4] = if rev_order {
                        AddedOnRight
                    } else {
                        RemovedOnRight
                    }
                }
                10 => expected[2..5].fill(BothAbsent),
                _ => {}
            }
            assert_eq!(
                [
                    fields.edid,
                    fields.obnd,
                    fields.modl,
                    fields.snam,
                    fields.anam,
                    fields.fnam
                ],
                expected
            );
            let mut exact = size_of::<TypedVersionComparison>();
            for side in &cmp.sides {
                match &side.payload {
                    TypedVersionPayload::DoorV131 {
                        fields,
                        opaque_fields,
                        ..
                    }
                    | TypedVersionPayload::DoorLegacy {
                        fields,
                        opaque_fields,
                        ..
                    } => {
                        exact += fields.allocated_bytes()
                            + opaque_fields.capacity() * size_of::<TypedOpaqueField>()
                    }
                    _ => panic!(),
                }
            }
            assert_eq!(cmp.result_bytes, exact);
            doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
                .unwrap();
            assert!(matches!(
                doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1),
                Err(Error::ResultBudgetExceeded { .. })
            ));
        }
    }
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x825)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &sel, v(0))
            .unwrap()
            .version
            .payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
            internal_version: 120,
            supported_versions: [115, 126, 131],
            reason: "door_internal_version_not_observed",
            ..
        })
    ));
    assert!(matches!(
        doc.compare_typed_versions(&rev, &sel, [v(0), v(1)])
            .unwrap()
            .outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x826),
        Err(Error::MalformedRecord(TypedRecordError {
            record_type: FOURCC_DOOR,
            internal_version: 126,
            kind: TypedRecordErrorKind::UnsupportedDoorLayout {
                reason: "invalid_edid_termination",
                ..
            },
            ..
        }))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

mod installed;
