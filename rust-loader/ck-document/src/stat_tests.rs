use crate::catalog_tests::{group, record, sub, tes4};
use crate::npc_tests::zlib_deflate_payload;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::{FILE_FLAG_ESM, RECORD_FLAG_COMPRESSED};
use std::mem::size_of;

fn body(edid: Option<&[u8]>, model: Option<&[u8]>, seed: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(id) = edid {
        bytes.extend(sub(b"EDID", id));
    }
    bytes.extend(sub(b"OBND", &[seed; 12]));
    if let Some(m) = model {
        bytes.extend(sub(b"MODL", m));
    }
    bytes.extend(sub(b"DNAM", &[seed; 16]));
    bytes
}

#[test]
fn stat_optional_comparison_provenance_and_budget() {
    let minimal = body(None, None, 0);
    let both = body(Some(b"\0"), Some(b"\0"), 0);
    let changed = body(Some(b"\xff\0"), Some(b"\xfe\0"), 1);
    let opaque = [both.clone(), sub(b"VMAD", &[5])].concat();
    let base = [
        record(b"STAT", 0x800, 0, &minimal),
        record(b"STAT", 0x801, 0, &both),
        record(b"STAT", 0x802, 0, &both),
        record_ver(b"STAT", 0x803, 0, 107, &sub(b"OBND", &[0; 11])),
        record(b"STAT", 0x804, 0, &body(Some(b"X\0"), None, 2)),
        record(b"STAT", 0x805, 0, &body(None, Some(b"X\0"), 2)),
        record(b"STAT", 0x806, 0, &both),
        record(b"STAT", 0x807, 0, &both),
    ];
    let obnd_only = [
        sub(b"EDID", b"\0"),
        sub(b"OBND", &[9; 12]),
        sub(b"MODL", b"\0"),
        sub(b"DNAM", &[0; 16]),
    ]
    .concat();
    let dnam_only = [
        sub(b"EDID", b"\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"MODL", b"\0"),
        sub(b"DNAM", &[9; 16]),
    ]
    .concat();
    let patch = [
        record(
            b"STAT",
            0x800,
            RECORD_FLAG_COMPRESSED,
            &zlib_deflate_payload(&both),
        ),
        record(b"STAT", 0x801, 0, &changed),
        record(b"STAT", 0x802, 0, &opaque),
        record(b"STAT", 0x803, 0, &minimal),
        record(b"STAT", 0x804, 0, &body(Some(b"X\0"), Some(b"M\0"), 2)),
        record(b"STAT", 0x805, 0, &body(Some(b"X\0"), Some(b"X\0"), 2)),
        record(b"STAT", 0x806, 0, &obnd_only),
        record(b"STAT", 0x807, 0, &dnam_only),
        record(b"STAT", 0x01000810, 0, &both),
        record(b"STAT", 0x01000811, 0, &body(None, Some(b"x"), 0)),
        record_ver(b"STAT", 0x01000812, 0, 132, &minimal),
    ];
    let mut doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(FILE_FLAG_ESM, 8, &[]), group(b"STAT", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 11, &[b"Base.esm\0"]), group(b"STAT", &patch)].concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let sel = |id| doc.resolve_selection_by_key(&rev, "Base.esm", id).unwrap();
    let winner = doc.inspect_typed_selection(&rev, &sel(0x800)).unwrap();
    assert_eq!(winner.winner_is_compressed, Some(true));
    let TypedInspectionPayload::StatV131 { fields, .. } = winner.payload else {
        panic!()
    };
    assert_eq!(fields.edid().unwrap().raw_bytes(), b"\0");
    assert_eq!(fields.modl().unwrap().raw_bytes(), b"\0");
    assert_eq!(
        fields.modl().unwrap().framing.offset,
        TypedFieldOffset::DecodedBody(31)
    );
    use TypedFieldDifference::*;
    let v = VersionSelector::Index;
    for (id, left, right, edid, obnd, modl, dnam) in [
        (0x800, 0, 0, BothAbsent, Same, BothAbsent, Same),
        (0x800, 0, 1, AddedOnRight, Same, AddedOnRight, Same),
        (0x800, 1, 0, RemovedOnRight, Same, RemovedOnRight, Same),
        (
            0x801,
            0,
            1,
            DifferentValue,
            DifferentValue,
            DifferentValue,
            DifferentValue,
        ),
        (0x804, 0, 1, Same, Same, AddedOnRight, Same),
        (0x805, 0, 1, AddedOnRight, Same, Same, Same),
        (0x806, 0, 1, Same, DifferentValue, Same, Same),
        (0x807, 0, 1, Same, Same, Same, DifferentValue),
        (0x802, 0, 1, Same, Same, Same, Same),
    ] {
        let pair = [v(left), v(right)];
        let key = sel(id);
        let cmp = doc.compare_typed_versions(&rev, &key, pair).unwrap();
        assert!(!cmp.full_record_equality_claimed);
        assert_eq!(cmp.coverage, TypedVersionCompareCoverage::KnownFieldsOnly);
        let TypedVersionCompareOutcome::StatV131 {
            fields,
            any_known_field_different,
            left_opaque_fields: 0,
            right_opaque_fields,
            opaque_fields_compared: false,
        } = cmp.outcome
        else {
            panic!()
        };
        assert_eq!(
            fields,
            StatV131FieldDiffs {
                edid,
                modl,
                obnd,
                dnam,
            }
        );
        assert_eq!(
            any_known_field_different,
            edid.is_different()
                || obnd.is_different()
                || modl.is_different()
                || dnam.is_different()
        );
        assert_eq!(right_opaque_fields, usize::from(id == 0x802));
        let mut exact = size_of::<TypedVersionComparison>();
        for (side, index) in cmp.sides.iter().zip([left, right]) {
            assert_eq!(
                side.provenance.plugin_name.as_str(),
                if index == 0 { "base.esm" } else { "patch.esp" }
            );
            let TypedVersionPayload::StatV131 {
                fields,
                opaque_fields,
                ..
            } = &side.payload
            else {
                panic!()
            };
            exact +=
                fields.allocated_bytes() + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
        }
        assert_eq!(cmp.result_bytes, exact);
        doc.compare_typed_versions_with_budget(&rev, &key, pair, exact)
            .unwrap();
        assert!(matches!(
            doc.compare_typed_versions_with_budget(&rev, &key, pair, exact - 1),
            Err(Error::ResultBudgetExceeded { .. })
        ));
    }
    for id in [0x804, 0x805] {
        let info = doc
            .inspect_typed_version(&rev, &sel(id), v(0))
            .unwrap()
            .version;
        let TypedVersionPayload::StatV131 { fields, .. } = info.payload else {
            panic!()
        };
        assert_eq!(fields.edid().is_some(), id == 0x804);
        assert_eq!(fields.modl().is_some(), id == 0x805);
    }
    let cmp = doc
        .compare_typed_versions(&rev, &sel(0x803), [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x812)
            .unwrap()
            .payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                internal_version: 132,
                supported_versions,
                reason: "stat_internal_version_not_observed",
                ..
            }
        ) if supported_versions == STAT_SUPPORTED_INTERNAL_VERSIONS
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Patch.esp", 0x811),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::UnsupportedStatLayout {
                reason: "invalid_modl_termination",
                subrecord_index: Some(1),
                ..
            },
            ..
        }))
    ));
    let own = doc.find_form("Patch.esp", 0x810).unwrap();
    let err = doc.set_fact_data(&rev, own, 1).unwrap_err();
    assert!(
        matches!(err, Error::Edit(ck_edit::Error::IncompleteSchema)),
        "{err:?}"
    );
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[cfg(target_pointer_width = "64")]
fn stat_preserves_gmst_raw_limits() {
    assert_eq!(
        MAX_RESULT_ALLOCATION_BYTES - size_of::<TypedFormInspector>() - 3,
        1_047_845
    );
    assert_eq!(
        MAX_RESULT_ALLOCATION_BYTES - size_of::<TypedVersionInspector>() - 3,
        1_047_821
    );
    assert_eq!(
        (MAX_RESULT_ALLOCATION_BYTES - size_of::<TypedVersionComparison>()) / 2 - 3,
        523_613
    );
}

mod installed;
mod legacy;
