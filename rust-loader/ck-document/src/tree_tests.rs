use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::mem::size_of;

mod installed;

fn body(changed: usize) -> Vec<u8> {
    let mut parts = [
        sub(b"EDID", b"\xff\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"MODL", b"abc\0"),
        sub(b"MODT", &[2; 16]),
        sub(b"PFPC", &[3; 4]),
        sub(b"CNAM", &[4; 48]),
    ];
    if changed < 6 {
        parts[changed][6] ^= 1;
    }
    parts.concat()
}

fn pair(right: Vec<u8>) -> Document {
    open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 1, &[]),
                group(b"TREE", &[record_ver(b"TREE", 0x810, 0, 126, &body(6))]),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), group(b"TREE", &[right])].concat(),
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
fn tree_independent_diffs_shared_budget_and_read_only() {
    assert_eq!(size_of::<TreeV126Fields>(), size_of::<usize>());
    for changed in 0..=6 {
        let mut doc = pair(record_ver(b"TREE", 0x810, 0, 126, &body(changed)));
        let rev = doc.revision();
        let sel = doc.select_form(&rev, "Base.esm", 0x810).unwrap();
        let form = sel.handle();
        let v = VersionSelector::Index;
        let winner = doc.inspect_typed_form(&rev, form).unwrap();
        let physical = doc.inspect_typed_version(&rev, &sel, v(1)).unwrap();
        assert!(winner.read_only && physical.read_only && physical.version.provenance.is_winner);
        assert_eq!(
            winner.winner_header_offset,
            Some(physical.version.provenance.header_offset)
        );
        let TypedInspectionPayload::TreeV126 { fields: w, .. } = &winner.payload else {
            panic!()
        };
        let TypedVersionPayload::TreeV126 { fields: f, .. } = &physical.version.payload else {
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
            let TypedVersionCompareOutcome::TreeV126(diff) = cmp.outcome else {
                panic!()
            };
            assert!(!diff.opaque_fields_compared);
            assert_eq!((diff.left_opaque_fields, diff.right_opaque_fields), (0, 0));
            let d = diff.fields;
            for (i, status) in [d.edid, d.obnd, d.modl, d.modt, d.pfpc, d.cnam]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    status,
                    if i == changed {
                        TypedFieldDifference::DifferentValue
                    } else {
                        TypedFieldDifference::Same
                    }
                );
            }
            assert_eq!(diff.any_known_field_different, changed < 6);
            let both = size_of::<TypedVersionComparison>() + 2 * f.allocated_bytes();
            let exact = both + size_of::<TreeVersionDiff>();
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

#[test]
fn tree_rejects_131_and_preserves_availability_and_malformed_provenance() {
    let v = VersionSelector::Index;
    for (flags, version) in [
        (0, 131),
        (0x20, 126),
        (0x1000, 126),
        (0x400, 126),
        (0x40000, 126),
        (0, 126),
    ] {
        let plain = sub(b"EDID", b"x\0");
        let payload = if flags == ck_format::RECORD_FLAG_COMPRESSED {
            crate::npc_tests::zlib_deflate_payload(&plain)
        } else {
            plain
        };
        let doc = pair(record_ver(b"TREE", 0x810, flags, version, &payload));
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle());
        let side = doc.inspect_typed_version(&rev, &sel, v(1));
        let cmp = doc.compare_typed_versions(&rev, &sel, [v(0), v(1)]);
        if version == 131 {
            assert!(
                matches!(winner.unwrap().payload,TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion{supported_version:126,supported_versions,reason:"tree_internal_version_not_observed",..}) if supported_versions==[126])
            );
            assert!(
                matches!(side.unwrap().version.payload,TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion{supported_version:126,supported_versions,..}) if supported_versions==[126])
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
                0x400 => "unobserved_tree_flags",
                _ => "compressed_tree_not_supported",
            };
            assert!(
                matches!(e.kind,TypedRecordErrorKind::UnsupportedTreeLayout{reason,..} if reason==expected)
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
fn tree_owned_record_rejects_scalar_edits() {
    let buf = [
        tes4(0, 1, &[]),
        group(b"TREE", &[record_ver(b"TREE", 0x810, 0, 126, &body(6))]),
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
