use super::*;
use crate::catalog_tests::{group, record, sub, tes4};
use crate::npc_tests::zlib_deflate_payload;
use crate::typed_inspector_tests::{open_doc, record_ver};
use ck_format::{FILE_FLAG_ESM, RECORD_FLAG_COMPRESSED};
use std::mem::size_of;

const DNAM8_A: [u8; 8] = [0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00];
const DNAM8_B: [u8; 8] = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
const DNAM16_A: [u8; 16] = [
    0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x80, 0x3f,
];
const DNAM16_B: [u8; 16] = [0u8; 16];

fn stat_body(
    edid: Option<&[u8]>,
    obnd: [u8; 12],
    modl: Option<&[u8]>,
    dnam: &[u8],
    opaque: usize,
) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some(id) = edid {
        out.extend(sub(b"EDID", id));
    }
    out.extend(sub(b"OBND", &obnd));
    if let Some(m) = modl {
        out.extend(sub(b"MODL", m));
    }
    for _ in 0..opaque {
        out.extend(sub(b"VMAD", &[1, 2]));
    }
    out.extend(sub(b"DNAM", dnam));
    out
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        sub(b"XXXX", &(data.len() as u32).to_le_bytes()),
        tag.as_slice().to_vec(),
        0u16.to_le_bytes().to_vec(),
        data.to_vec(),
    ]
    .concat()
}

#[test]
fn stat_legacy_inspection_cross_width_compare_and_required_only_diffs() {
    let base = [
        record_ver(
            b"STAT",
            0x820,
            0,
            99,
            &stat_body(Some(b"Cross8to16\0"), [1; 12], Some(b"M\0"), &DNAM8_A, 1),
        ),
        record_ver(
            b"STAT",
            0x821,
            0,
            25,
            &stat_body(Some(b"Zero8to16\0"), [0; 12], None, &DNAM8_B, 0),
        ),
        record_ver(
            b"STAT",
            0x822,
            0,
            106,
            &stat_body(Some(b"Leg8vsLeg16\0"), [2; 12], Some(b"A\0"), &DNAM8_A, 2),
        ),
        record_ver(
            b"STAT",
            0x823,
            0,
            25,
            &stat_body(Some(b"Same8\0"), [3; 12], None, &DNAM8_A, 1),
        ),
        record_ver(
            b"STAT",
            0x824,
            0,
            108,
            &stat_body(Some(b"Same16\0"), [4; 12], Some(b"B\0"), &DNAM16_A, 1),
        ),
        record_ver(
            b"STAT",
            0x825,
            0,
            130,
            &stat_body(Some(b"Leg16vs131\0"), [5; 12], Some(b"C\0"), &DNAM16_A, 2),
        ),
        record_ver(
            b"STAT",
            0x826,
            0,
            99,
            &stat_body(Some(b"ObndOnly\0"), [6; 12], Some(b"D\0"), &DNAM8_A, 0),
        ),
        record_ver(
            b"STAT",
            0x827,
            0,
            109,
            &stat_body(Some(b"DnamOnly16\0"), [7; 12], None, &DNAM16_A, 0),
        ),
        record_ver(
            b"STAT",
            0x828,
            0,
            99,
            &stat_body(Some(b"DnamOnly8\0"), [7; 12], None, &DNAM8_A, 0),
        ),
        record_ver(
            b"STAT",
            0x829,
            0,
            126,
            &stat_body(Some(b"EdidRemoved\0"), [8; 12], Some(b"E\0"), &DNAM16_A, 0),
        ),
        record_ver(
            b"STAT",
            0x82A,
            0,
            108,
            &stat_body(Some(b"GapSide\0"), [0; 12], None, &DNAM16_A, 0),
        ),
        record_ver(
            b"STAT",
            0x82B,
            0,
            99,
            &stat_body(Some(b"TypeMix\0"), [0; 12], None, &DNAM8_A, 0),
        ),
    ];
    let patch = [
        record_ver(
            b"STAT",
            0x820,
            0,
            131,
            &stat_body(Some(b"Cross8to16\0"), [1; 12], Some(b"M\0"), &DNAM16_A, 3),
        ),
        record_ver(
            b"STAT",
            0x821,
            0,
            131,
            &stat_body(Some(b"Zero8to16\0"), [0; 12], None, &DNAM16_B, 0),
        ),
        record_ver(
            b"STAT",
            0x822,
            0,
            108,
            &stat_body(Some(b"Leg8vsLeg16\0"), [2; 12], Some(b"A\0"), &DNAM16_A, 0),
        ),
        record_ver(
            b"STAT",
            0x823,
            RECORD_FLAG_COMPRESSED,
            106,
            &zlib_deflate_payload(&stat_body(Some(b"Same8\0"), [3; 12], None, &DNAM8_A, 4)),
        ),
        record_ver(
            b"STAT",
            0x824,
            0,
            130,
            &stat_body(Some(b"Same16\0"), [4; 12], Some(b"B\0"), &DNAM16_A, 5),
        ),
        record_ver(
            b"STAT",
            0x825,
            0,
            131,
            &stat_body(Some(b"Leg16vs131\0"), [5; 12], Some(b"C\0"), &DNAM16_A, 0),
        ),
        record_ver(
            b"STAT",
            0x826,
            0,
            99,
            &stat_body(Some(b"ObndOnly\0"), [9; 12], Some(b"D\0"), &DNAM8_A, 0),
        ),
        record_ver(
            b"STAT",
            0x827,
            0,
            109,
            &stat_body(Some(b"DnamOnly16\0"), [7; 12], None, &DNAM16_B, 0),
        ),
        record_ver(
            b"STAT",
            0x828,
            0,
            99,
            &stat_body(Some(b"DnamOnly8\0"), [7; 12], None, &DNAM8_B, 0),
        ),
        record_ver(
            b"STAT",
            0x829,
            0,
            131,
            &stat_body(None, [8; 12], None, &DNAM16_A, 0),
        ),
        record_ver(b"STAT", 0x82A, 0, 107, &sub(b"OBND", &[0; 3])),
        record_ver(
            b"STAT",
            0x0100_0830,
            0,
            99,
            &stat_body(Some(b"OwnLegacy\0"), [1; 12], None, &DNAM8_A, 0),
        ),
        record_ver(
            b"STAT",
            0x0100_0831,
            0,
            106,
            &stat_body(None, [0; 12], None, &DNAM8_A, 0),
        ),
        record_ver(
            b"STAT",
            0x0100_0832,
            0,
            106,
            &stat_body(Some(b"BadW16\0"), [0; 12], None, &DNAM16_A, 0),
        ),
        record_ver(
            b"STAT",
            0x0100_0833,
            0,
            108,
            &stat_body(Some(b"BadW8\0"), [0; 12], None, &DNAM8_A, 0),
        ),
        record_ver(
            b"STAT",
            0x0100_0834,
            0,
            99,
            &[
                sub(b"EDID", b"Ext\0"),
                xxxx_sub(b"OBND", &[0; 12]),
                sub(b"DNAM", &DNAM8_A),
            ]
            .concat(),
        ),
        record_ver(
            b"STAT",
            0x0100_0835,
            0,
            130,
            &[
                sub(b"EDID", b"Dup\0"),
                sub(b"OBND", &[0; 12]),
                sub(b"DNAM", &DNAM16_A),
                sub(b"DNAM", &DNAM16_A),
            ]
            .concat(),
        ),
    ];
    let fact_conflict = record(
        b"FACT",
        0x82B,
        0,
        &[sub(b"EDID", b"F\0"), sub(b"DATA", &[0; 4])].concat(),
    );
    let mut doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(FILE_FLAG_ESM, 12, &[]), group(b"STAT", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 18, &[b"Base.esm\0"]),
                group(b"STAT", &patch),
                group(b"FACT", &[fact_conflict]),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let sel = |id| doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
    let v = VersionSelector::Index;

    use TypedFieldDifference::*;
    let cases = [
        (
            0x820,
            (0, 1),
            (99, 131),
            true,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: Same,
                dnam: DifferentValue,
            },
            true,
            (1, 3),
        ),
        (
            0x821,
            (0, 1),
            (25, 131),
            true,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: BothAbsent,
                dnam: DifferentValue,
            },
            true,
            (0, 0),
        ),
        (
            0x822,
            (0, 1),
            (106, 108),
            true,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: Same,
                dnam: DifferentValue,
            },
            true,
            (2, 0),
        ),
        (
            0x823,
            (0, 1),
            (25, 106),
            true,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: BothAbsent,
                dnam: Same,
            },
            false,
            (1, 4),
        ),
        (
            0x823,
            (0, 0),
            (25, 25),
            false,
            true,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: BothAbsent,
                dnam: Same,
            },
            false,
            (1, 1),
        ),
        (
            0x824,
            (0, 1),
            (108, 130),
            true,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: Same,
                dnam: Same,
            },
            false,
            (1, 5),
        ),
        (
            0x825,
            (0, 1),
            (130, 131),
            true,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: Same,
                dnam: Same,
            },
            false,
            (2, 0),
        ),
        (
            0x826,
            (0, 1),
            (99, 99),
            false,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: DifferentValue,
                modl: Same,
                dnam: Same,
            },
            true,
            (0, 0),
        ),
        (
            0x827,
            (0, 1),
            (109, 109),
            false,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: BothAbsent,
                dnam: DifferentValue,
            },
            true,
            (0, 0),
        ),
        (
            0x828,
            (0, 1),
            (99, 99),
            false,
            false,
            StatFieldDiffs {
                edid: Same,
                obnd: Same,
                modl: BothAbsent,
                dnam: DifferentValue,
            },
            true,
            (0, 0),
        ),
        (
            0x829,
            (0, 1),
            (126, 131),
            true,
            false,
            StatFieldDiffs {
                edid: RemovedOnRight,
                obnd: Same,
                modl: RemovedOnRight,
                dnam: Same,
            },
            true,
            (0, 0),
        ),
    ];
    for (
        id,
        (li, ri),
        (lv, rv),
        ver_changed,
        same_handle,
        expected_fields,
        expected_any,
        (lo, ro),
    ) in cases
    {
        let key = sel(id);
        let pair = [v(li), v(ri)];
        let cmp = doc.compare_typed_versions(&rev, &key, pair).unwrap();
        assert!(!cmp.full_record_equality_claimed);
        assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
        assert_eq!(cmp.metadata_differences.internal_version, ver_changed);
        assert_eq!(cmp.metadata_differences.same_version_handle, same_handle);
        assert_eq!(
            (
                cmp.sides[0].provenance.internal_version,
                cmp.sides[1].provenance.internal_version
            ),
            (lv, rv)
        );
        let TypedVersionCompareOutcome::StatLegacy {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared: false,
        } = cmp.outcome
        else {
            panic!("expected StatLegacy for 0x{id:X}")
        };
        assert_eq!(fields, expected_fields);
        assert_eq!(any_known_field_different, expected_any);
        assert_eq!((left_opaque_fields, right_opaque_fields), (lo, ro));

        let mut exact = size_of::<TypedVersionComparison>();
        for side in &cmp.sides {
            match &side.payload {
                TypedVersionPayload::StatV131 {
                    fields,
                    opaque_fields,
                    ..
                } => {
                    exact += fields.allocated_bytes()
                        + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
                }
                TypedVersionPayload::StatLegacy {
                    fields,
                    opaque_fields,
                    ..
                } => {
                    exact += fields.allocated_bytes()
                        + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
                }
                other => panic!("unexpected payload {other:?}"),
            }
        }
        assert_eq!(cmp.result_bytes, exact);
        doc.compare_typed_versions_with_budget(&rev, &key, pair, exact)
            .unwrap();
        assert!(matches!(
            doc.compare_typed_versions_with_budget(&rev, &key, pair, exact - 1),
            Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact
        ));
    }

    let comp_winner = doc.inspect_typed_selection(&rev, &sel(0x823)).unwrap();
    assert_eq!(comp_winner.winner_internal_version, Some(106));
    assert_eq!(comp_winner.winner_is_compressed, Some(true));
    let TypedInspectionPayload::StatLegacy { fields, .. } = comp_winner.payload else {
        panic!()
    };
    assert_eq!(
        fields.edid().framing.offset,
        TypedFieldOffset::DecodedBody(6)
    );
    assert!(matches!(fields.dnam(), StatLegacyDnam::Bytes8(_)));

    let gap_cmp = doc
        .compare_typed_versions(&rev, &sel(0x82A), [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        gap_cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: true,
            right_available: false,
            ..
        })
    ));
    assert!(matches!(
        gap_cmp.sides[1].payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type,
            internal_version: 107,
            supported_version: 131,
            supported_versions,
            reason: "stat_internal_version_not_observed",
        }) if record_type.0 == *b"STAT" && supported_versions == STAT_SUPPORTED_INTERNAL_VERSIONS
    ));

    let type_cmp = doc
        .compare_typed_versions(&rev, &sel(0x82B), [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        type_cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type,
                right_type,
                ..
            }
        ) if left_type.0 == *b"STAT" && right_type.0 == *b"FACT"
    ));

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x831),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 106,
            kind: TypedRecordErrorKind::UnsupportedStatLayout {
                tag,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            },
            ..
        })) if tag.0 == *b"EDID"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x832),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 106,
            kind: TypedRecordErrorKind::WrongFieldWidth {
                tag,
                expected: 8,
                actual: 16,
                ..
            },
            ..
        })) if tag.0 == *b"DNAM"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x833),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 108,
            kind: TypedRecordErrorKind::WrongFieldWidth {
                tag,
                expected: 16,
                actual: 8,
                ..
            },
            ..
        })) if tag.0 == *b"DNAM"
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x834),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 99,
            kind: TypedRecordErrorKind::UnsupportedStatLayout {
                tag,
                reason: "extended_size_not_supported",
                ..
            },
            detail,
            ..
        })) if tag.0 == *b"OBND" && detail.starts_with("STAT v99 ")
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x835),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 130,
            kind: TypedRecordErrorKind::DuplicateField { tag, .. },
            ..
        })) if tag.0 == *b"DNAM"
    ));

    let own = doc.find_form("Patch.esp", 0x830).unwrap();
    assert!(matches!(
        doc.set_fact_data(&rev, own, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
