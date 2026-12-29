use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

const TAGS: [&[u8; 4]; 7] = [
    b"EDID", b"OBND", b"MODL", b"PNAM", b"FNAM", b"MNAM", b"WBDT",
];
const RAW: [&[u8]; 7] = [b"F\0", &[0; 12], b"M\0", &[1; 4], &[2; 2], &[3; 4], &[8]];

fn body(parts: [&[u8]; 7], opaque: &[u8]) -> Vec<u8> {
    let mut b: Vec<_> = TAGS
        .into_iter()
        .zip(parts)
        .flat_map(|(t, v)| sub(t, v))
        .collect();
    b.extend(sub(b"SNAM", opaque));
    b
}

#[test]
fn furn_comparison_independent_fields_flags_opaque_provenance_and_shared_budget() {
    let mut base = vec![];
    let mut patch = vec![];

    for i in 0..8 {
        let l = RAW;
        let mut r = l;
        match i {
            0 => r[0] = b"R\0",
            1 => r[1] = &[1; 12],
            2 => r[2] = b"N\0",
            3 => r[3] = &[9; 4],
            4 => r[4] = &[9; 2],
            5 => r[5] = &[9; 4],
            6 => r[6] = &[0],
            _ => {}
        }
        let id = 0x810 + i as u32;
        let left_flags = if i == 7 { 0x2000 } else { 0 };
        let right_flags = if i == 7 { 0x2010 } else { 0x0200_2000 };
        base.push(record_ver(b"FURN", id, left_flags, 131, &body(l, &[1; 16])));
        patch.push(record_ver(
            b"FURN",
            id,
            right_flags,
            131,
            &body(r, &[2; 32]),
        ));
    }
    base.push(record_ver(b"FURN", 0x830, 0, 121, &[]));
    patch.push(record_ver(b"FURN", 0x830, 0x12010, 131, &body(RAW, &[])));
    base.push(record_ver(
        b"FURN",
        0x831,
        ck_format::RECORD_FLAG_COMPRESSED | 0x2000,
        131,
        &crate::npc_tests::zlib_deflate_payload(&body(RAW, &[])),
    ));
    base.push(record_ver(b"FURN", 0x832, 0x2000, 131, &body(RAW, &[])));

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
            [tes4(1, base.len() as u32, &[]), group(b"FURN", &base)].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, (patch.len() + 1) as u32, &[b"Base.esm\0"]),
                group(b"FURN", &patch),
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
        let TypedInspectionPayload::FurnV131 { fields: w, .. } = &winner.payload else {
            panic!()
        };
        let TypedVersionPayload::FurnV131 { fields: f, .. } = &physical.version.payload else {
            panic!()
        };
        assert_eq!(w, f);
        let expected_flags = if i == 7 { 0x2010 } else { 0x0200_2000 };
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
            let TypedVersionCompareOutcome::FurnV131(diff) = &cmp.outcome else {
                panic!()
            };
            let FurnVersionDiff {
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
            let mut d = [Same; 7];
            if i < 7 {
                d[i] = DifferentValue;
            }
            assert_eq!(
                [
                    fields.edid,
                    fields.obnd,
                    fields.modl,
                    fields.pnam,
                    fields.fnam,
                    fields.mnam,
                    fields.wbdt,
                ],
                d
            );
            let mut exact = size_of::<TypedVersionComparison>() + size_of::<FurnVersionDiff>();
            for side in &cmp.sides {
                let TypedVersionPayload::FurnV131 {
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
            record_type: FOURCC_FURN,
            internal_version: 121,
            supported_version: 131,
            supported_versions,
            reason: "furn_internal_version_not_observed",
        }) if supported_versions == FURN_SUPPORTED_INTERNAL_VERSIONS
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
    let TypedVersionPayload::FurnV131 {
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
            record_type: FOURCC_FURN,
            internal_version: 131,
            kind: TypedRecordErrorKind::UnsupportedFurnLayout {
                tag: FOURCC_FURN,
                subrecord_index: None,
                offset: None,
                reason: "compressed_furn_not_supported",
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
                left_type: FOURCC_FURN,
                right_type: FOURCC_CONT,
                ..
            }
        )
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn furn_read_only_rejects_edit_and_gates_legacy_winner() {
    let buf = [
        tes4(0, 3, &[]),
        group(
            b"FURN",
            &[
                record_ver(b"FURN", 0x801, 0x2010, 131, &body(RAW, &[])),
                record_ver(b"FURN", 0x802, 0, 121, &[]),
                record_ver(b"FURN", 0x803, 0x1000_2010, 130, &body(RAW, &[])),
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
        TypedInspectionPayload::FurnV131 { .. }
    ));
    assert_eq!(win.winner_flags.unwrap().raw, 0x2010);
    assert!(matches!(
        doc.execute(Command::SetGlobFltv {
            revision: rev.clone(),
            form,
            bits: 1
        }),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    let unlisted = doc.find_form("Own.esp", 0x802).unwrap();
    let unlisted_win = doc.inspect_typed_form(&rev, unlisted).unwrap();
    assert!(matches!(
        unlisted_win.payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                record_type: FOURCC_FURN,
                internal_version: 121,
                supported_version: 131,
                supported_versions,
                reason: "furn_internal_version_not_observed",
            }
        ) if supported_versions == FURN_SUPPORTED_INTERNAL_VERSIONS
    ));
    let legacy = doc.find_form("Own.esp", 0x803).unwrap();
    let legacy_win = doc.inspect_typed_form(&rev, legacy).unwrap();
    assert!(matches!(
        legacy_win.payload,
        TypedInspectionPayload::FurnLegacy { .. }
    ));
    assert_eq!(legacy_win.winner_flags.unwrap().raw, 0x1000_2010);
    assert!(matches!(
        doc.execute(Command::SetGlobFltv {
            revision: rev.clone(),
            form: legacy,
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
mod legacy;
