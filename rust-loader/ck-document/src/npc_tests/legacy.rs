use super::*;
use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_regression_tests::zlib_fixed_deflate_prefix_and_zeros;
use crate::typed_inspector_tests::{open_doc, record_ver};
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, RECORD_FLAG_COMPRESSED};

#[test]
fn npc_legacy_127_129_130_inspection_cross_version_compare_and_fail_closed() {
    let b127 = npc_body(b"Legacy127\0", 1, 3);
    let b129 = npc_body(b"Legacy129\0", 2, 4);
    let b130 = npc_body(b"Legacy130\0", 3, 5);
    let b131_same = npc_body(b"Legacy129\0", 2, 9);
    let b131_diff = npc_body(b"Legacy129", 4, 2);
    let comp = |v: u16, id: u32, body: &[u8]| {
        record_ver(
            b"NPC_",
            id,
            RECORD_FLAG_COMPRESSED,
            v,
            &zlib_deflate_payload(body),
        )
    };
    let over_1m_hdr = [
        sub(b"XXXX", &((MAX_TYPED_BODY_BYTES as u32) - 15).to_le_bytes()),
        b"FULL".to_vec(),
        0u16.to_le_bytes().to_vec(),
    ]
    .concat();
    let over_1m_comp =
        zlib_fixed_deflate_prefix_and_zeros(&over_1m_hdr, MAX_TYPED_BODY_BYTES as usize - 15);

    let base_bytes = [
        tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 9, &[]),
        group(
            b"NPC_",
            &[
                comp(127, 0x820, &b127),
                comp(129, 0x821, &b129),
                comp(130, 0x822, &b130),
                comp(129, 0x823, &b129),
                comp(129, 0x824, &b129),
                comp(129, 0x825, &b129),
                comp(
                    129,
                    0x826,
                    &[sub(b"EDID", b"W\0"), sub(b"OBND", &[0; 11])].concat(),
                ),
                comp(
                    129,
                    0x827,
                    &[sub(b"EDID", b"X\0"), xxxx_sub(b"OBND", &[0; 12])].concat(),
                ),
                record_ver(b"NPC_", 0x828, RECORD_FLAG_COMPRESSED, 129, &over_1m_comp),
            ],
        ),
    ]
    .concat();
    let patch_bytes = [
        tes4(0, 5, &[b"Base.esm\0"]),
        group(
            b"NPC_",
            &[
                comp(130, 0x820, &b130),
                comp(131, 0x821, &b131_same),
                comp(131, 0x823, &b131_diff),
                record_ver(
                    b"NPC_",
                    0x824,
                    RECORD_FLAG_COMPRESSED,
                    128,
                    &zlib_deflate_payload(&sub(b"OBND", &[0; 3])),
                ),
            ],
        ),
        group(
            b"FACT",
            &[record(
                b"FACT",
                0x825,
                0,
                &[sub(b"EDID", b"F\0"), sub(b"DATA", &[0; 4])].concat(),
            )],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base_bytes, false),
        PluginInput::from_memory("Patch.esp", patch_bytes, true),
    ]);
    let rev = doc.revision();

    let w130 = doc.inspect_typed_by_key(&rev, "Base.esm", 0x822).unwrap();
    assert_eq!(w130.winner_internal_version, Some(130));
    assert!(matches!(
        w130.payload,
        TypedInspectionPayload::NpcLegacy { .. }
    ));

    let sel_127_130 = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x820)
        .unwrap();
    let v127 = doc
        .inspect_typed_version(&rev, &sel_127_130, VersionSelector::Index(0))
        .unwrap();
    assert_eq!(v127.version.provenance.internal_version, 127);
    assert!(matches!(
        v127.version.payload,
        TypedVersionPayload::NpcLegacy { .. }
    ));
    let cmp_127_130 = doc
        .compare_typed_versions(
            &rev,
            &sel_127_130,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(
        !cmp_127_130.full_record_equality_claimed
            && cmp_127_130.metadata_differences.internal_version
            && !cmp_127_130.metadata_differences.same_version_handle
    );
    assert!(matches!(
        cmp_127_130.outcome,
        TypedVersionCompareOutcome::NpcLegacy {
            any_known_field_different: true,
            opaque_fields_compared: false,
            ..
        }
    ));

    let sel_same = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x821)
        .unwrap();
    let self_129 = doc
        .compare_typed_versions(
            &rev,
            &sel_same,
            [VersionSelector::Index(0), VersionSelector::Index(0)],
        )
        .unwrap();
    assert!(
        !self_129.full_record_equality_claimed
            && self_129.metadata_differences.same_version_handle
            && !self_129.metadata_differences.internal_version
    );
    assert!(matches!(
        self_129.outcome,
        TypedVersionCompareOutcome::NpcLegacy {
            any_known_field_different: false,
            opaque_fields_compared: false,
            ..
        }
    ));

    let pair = [VersionSelector::Index(0), VersionSelector::Index(1)];
    let cmp_129_131 = doc.compare_typed_versions(&rev, &sel_same, pair).unwrap();
    assert!(
        !cmp_129_131.full_record_equality_claimed
            && cmp_129_131.metadata_differences.internal_version
            && !cmp_129_131.metadata_differences.same_version_handle
    );
    assert_eq!(
        (
            cmp_129_131.sides[0].provenance.internal_version,
            cmp_129_131.sides[1].provenance.internal_version
        ),
        (129, 131)
    );
    assert!(matches!(
        (&cmp_129_131.sides[0].payload, &cmp_129_131.sides[1].payload),
        (
            TypedVersionPayload::NpcLegacy { .. },
            TypedVersionPayload::NpcV131 { .. }
        )
    ));
    assert!(matches!(
        cmp_129_131.outcome,
        TypedVersionCompareOutcome::NpcLegacy {
            any_known_field_different: false,
            opaque_fields_compared: false,
            ..
        }
    ));
    let exact = cmp_129_131.result_bytes;
    doc.compare_typed_versions_with_budget(&rev, &sel_same, pair, exact)
        .unwrap();
    assert!(
        matches!(doc.compare_typed_versions_with_budget(&rev, &sel_same, pair, exact - 1), Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact)
    );

    let sel_diff = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x823)
        .unwrap();
    let cmp_diff = doc
        .compare_typed_versions(
            &rev,
            &sel_diff,
            [VersionSelector::Index(1), VersionSelector::Index(0)],
        )
        .unwrap();
    assert!(cmp_diff.metadata_differences.internal_version);
    use TypedFieldDifference::*;
    assert!(matches!(
        cmp_diff.outcome,
        TypedVersionCompareOutcome::NpcLegacy {
            fields: NpcFieldDiffs {
                edid: DifferentValue,
                obnd: DifferentValue,
                acbs: DifferentValue,
                aidt: DifferentValue,
                data: Same,
                dnam: DifferentValue,
            },
            any_known_field_different: true,
            opaque_fields_compared: false,
            ..
        }
    ));

    let sel_128 = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x824)
        .unwrap();
    let cmp_unavail = doc
        .compare_typed_versions(
            &rev,
            &sel_128,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cmp_unavail.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: true,
            right_available: false,
            ..
        })
    ));

    let sel_fact = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x825)
        .unwrap();
    let cmp_fact = doc
        .compare_typed_versions(
            &rev,
            &sel_fact,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(
        matches!(cmp_fact.outcome, TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::IncompatibleRecordTypes { left_type, right_type, .. }) if left_type.0 == *b"NPC_" && right_type.0 == *b"FACT")
    );

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x826),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 129,
            kind: TypedRecordErrorKind::WrongFieldWidth { .. },
            ..
        }))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x827),
        Err(Error::MalformedRecord(TypedRecordError {
            internal_version: 129,
            kind: TypedRecordErrorKind::UnsupportedNpcLayout {
                reason: "extended_size_not_supported",
                ..
            },
            detail,
            ..
        })) if detail == "NPC_ v129 does not support XXXX extended size on selected OBND subrecord"
    ));
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x828), Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes }) if requested_bytes as u64 == MAX_TYPED_BODY_BYTES + 1 && budget_bytes as u64 == MAX_TYPED_BODY_BYTES)
    );

    let handle = doc.find_form("Base.esm", 0x822).unwrap();
    assert!(matches!(
        doc.set_fact_data(&rev, handle, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
