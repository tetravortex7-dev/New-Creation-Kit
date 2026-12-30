use crate::catalog_tests::{group, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_fields::{FOURCC_CNAM, FOURCC_EDID};
use std::mem::size_of;

mod installed;

const TAGS: [&[u8; 4]; 5] = [b"EDID", b"CNAM", b"GNAM", b"ONAM", b"LNAM"];

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        b"XXXX".as_slice(),
        &4u16.to_le_bytes(),
        &(data.len() as u32).to_le_bytes(),
        tag.as_slice(),
        &0u16.to_le_bytes(),
        data,
    ]
    .concat()
}

fn body_with_mask(mask: u8, changed: usize, opaque_variant: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut edid = b"SynthSndr\0".to_vec();
    if changed == 0 {
        edid[0] ^= 1;
    }
    bytes.extend(sub(b"EDID", &edid));

    let mut cnam = [0x53, 0x54, 0x44, 0x53];
    if changed == 1 {
        cnam[0] ^= 1;
    }
    bytes.extend(sub(b"CNAM", &cnam));

    if (mask & 1) != 0 {
        let mut gnam = [0x11, 0x22, 0x33, 0x00];
        if changed == 2 {
            gnam[0] ^= 1;
        }
        bytes.extend(sub(b"GNAM", &gnam));
    }
    bytes.extend(sub(b"ANAM", &[opaque_variant, 0]));
    bytes.extend(sub(b"ANAM", &[opaque_variant ^ 0x55, 0]));

    if (mask & 2) != 0 {
        let mut onam = [0x44, 0x55, 0x66, 0x00];
        if changed == 3 {
            onam[0] ^= 1;
        }
        bytes.extend(sub(b"ONAM", &onam));
    }
    bytes.extend(sub(b"CTDA", &[opaque_variant; 32]));

    if (mask & 4) != 0 {
        let mut lnam = [0x77, 0x88, 0x99, 0x00];
        if changed == 4 {
            lnam[0] ^= 1;
        }
        bytes.extend(sub(b"LNAM", &lnam));
    }
    bytes.extend(sub(
        b"BNAM",
        if opaque_variant == 0 {
            &[1, 2, 3, 4, 5, 6][..]
        } else {
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10][..]
        },
    ));
    bytes.extend(sub(b"DNAM", &[opaque_variant; 8]));
    bytes
}

fn pair_version(v: u16, left: Vec<u8>, right: Vec<u8>) -> Document {
    open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 1, &[]),
                group(b"SNDR", &[record_ver(b"SNDR", 0x810, 0, v, &left)]),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), group(b"SNDR", &[right])].concat(),
            true,
        ),
    ])
}

fn pair(left: Vec<u8>, right: Vec<u8>) -> Document {
    pair_version(131, left, right)
}

fn budget_failure(e: Error, n: usize) {
    assert!(matches!(
        e,
        Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } if requested_bytes == n && budget_bytes == n - 1
    ));
}

fn statuses(d: SndrFieldDiffs) -> [TypedFieldDifference; 5] {
    [d.edid, d.cnam, d.gnam, d.onam, d.lnam]
}

fn mask_has(mask: u8, idx: usize) -> bool {
    match idx {
        0 | 1 => true,
        2 => (mask & 1) != 0,
        3 => (mask & 2) != 0,
        4 => (mask & 4) != 0,
        _ => false,
    }
}

#[test]
fn sndr_independent_diffs_shared_budget_and_read_only() {
    assert_eq!(size_of::<SndrV131Fields>(), 2 * size_of::<usize>());
    for mask in 0u8..8 {
        for changed in [0usize, 1, 2, 3, 4, 99] {
            if changed < 5 && !mask_has(mask, changed) {
                continue;
            }
            let mut doc = pair(
                body_with_mask(mask, 99, 0),
                record_ver(b"SNDR", 0x810, 0, 131, &body_with_mask(mask, changed, 1)),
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
            let TypedInspectionPayload::SndrV131 {
                fields: w,
                opaque_fields: wo,
                total_opaque_fields: wto,
                opaque_fields_truncated: wt,
                ..
            } = &winner.payload
            else {
                panic!()
            };
            let TypedVersionPayload::SndrV131 {
                fields: f,
                opaque_fields: fo,
                total_opaque_fields: fto,
                opaque_fields_truncated: ft,
                ..
            } = &physical.version.payload
            else {
                panic!()
            };
            assert_eq!(w, f);
            assert_eq!((wo, *wto, *wt), (fo, *fto, *ft));
            assert_eq!((*wto, *wt, wo.len()), (5, false, 5));
            for other in [
                doc.inspect_typed_selected(&rev).unwrap(),
                doc.inspect_typed_selection(&rev, &sel).unwrap(),
                doc.inspect_typed_by_key(&rev, "Base.esm", 0x810).unwrap(),
            ] {
                assert_eq!(winner.payload, other.payload);
            }
            let opaque_alloc = wo.capacity() * size_of::<TypedOpaqueField>();
            let win = size_of::<TypedFormInspector>() + w.allocated_bytes() + opaque_alloc;
            assert_eq!(winner.result_bytes, win);
            doc.inspect_typed_form_with_budget(&rev, form, win).unwrap();
            budget_failure(
                doc.inspect_typed_form_with_budget(&rev, form, win - 1)
                    .unwrap_err(),
                win,
            );
            let ver = size_of::<TypedVersionInspector>() + f.allocated_bytes() + opaque_alloc;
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
                let TypedVersionCompareOutcome::SndrV131(diff) = cmp.outcome else {
                    panic!()
                };
                assert!(!diff.opaque_fields_compared);
                assert_eq!((diff.left_opaque_fields, diff.right_opaque_fields), (5, 5));
                for (i, status) in statuses(diff.fields).into_iter().enumerate() {
                    assert_eq!(
                        status,
                        if i == changed {
                            TypedFieldDifference::DifferentValue
                        } else if !mask_has(mask, i) {
                            TypedFieldDifference::BothAbsent
                        } else {
                            TypedFieldDifference::Same
                        }
                    );
                }
                assert_eq!(diff.any_known_field_different, changed < 5);
                let both =
                    size_of::<TypedVersionComparison>() + 2 * (f.allocated_bytes() + opaque_alloc);
                let exact = both + size_of::<SndrVersionDiff>();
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
                    bits: 1,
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

#[test]
fn sndr_presence_both_directions_and_order_independence() {
    use TypedFieldDifference::*;
    for mask in 0u8..8 {
        let doc = pair(
            body_with_mask(0b111, 99, 0),
            record_ver(b"SNDR", 0x810, 0, 131, &body_with_mask(mask, 99, 0)),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let v = VersionSelector::Index;
        for (selectors, left_mask, right_mask) in
            [([v(0), v(1)], 0b111u8, mask), ([v(1), v(0)], mask, 0b111u8)]
        {
            let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
            let TypedVersionCompareOutcome::SndrV131(diff) = cmp.outcome else {
                panic!()
            };
            for (i, status) in statuses(diff.fields).into_iter().enumerate() {
                assert_eq!(
                    status,
                    match (mask_has(left_mask, i), mask_has(right_mask, i)) {
                        (true, true) => Same,
                        (true, false) => RemovedOnRight,
                        (false, true) => AddedOnRight,
                        (false, false) => BothAbsent,
                    }
                );
            }
            assert_eq!(diff.any_known_field_different, mask != 0b111);
        }
    }

    let ordered = [
        sub(b"EDID", b"OrderTest\0"),
        sub(b"CNAM", &[1, 2, 3, 4]),
        sub(b"GNAM", &[5, 6, 7, 8]),
        sub(b"ONAM", &[9, 10, 11, 12]),
        sub(b"LNAM", &[13, 14, 15, 16]),
    ]
    .concat();
    let reordered = [
        sub(b"DNAM", &[0; 4]),
        sub(b"LNAM", &[13, 14, 15, 16]),
        sub(b"CNAM", &[1, 2, 3, 4]),
        sub(b"ONAM", &[9, 10, 11, 12]),
        sub(b"EDID", b"OrderTest\0"),
        sub(b"GNAM", &[5, 6, 7, 8]),
        sub(b"BNAM", &[0; 10]),
    ]
    .concat();
    let doc = pair(ordered, record_ver(b"SNDR", 0x810, 0, 131, &reordered));
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    let v = VersionSelector::Index;
    let cmp = doc
        .compare_typed_versions(&rev, &sel, [v(0), v(1)])
        .unwrap();
    let TypedVersionCompareOutcome::SndrV131(diff) = cmp.outcome else {
        panic!()
    };
    assert!(!diff.any_known_field_different);
    assert_eq!(statuses(diff.fields), [Same; 5]);
    assert_eq!((diff.left_opaque_fields, diff.right_opaque_fields), (0, 2));
    let TypedVersionPayload::SndrV131 { fields: rf, .. } = &cmp.sides[1].payload else {
        panic!()
    };
    let right_tags: Vec<[u8; 4]> = rf.raw_fields().map(|(f, _)| f.tag.0).collect();
    assert_eq!(
        right_tags,
        [*b"LNAM", *b"CNAM", *b"ONAM", *b"EDID", *b"GNAM"]
    );
}

#[test]
fn sndr_availability_unsupported_versions_flags_and_malformed() {
    let v = VersionSelector::Index;
    for (flags, version) in [
        (0u32, 34u16),
        (0, 36),
        (0, 61),
        (0, 117),
        (0, 132),
        (0x20, 131),
        (0x1000, 131),
        (0x400, 131),
        (0x40000, 131),
    ] {
        let plain = sub(b"EDID", b"x\0");
        let payload = if flags == ck_format::RECORD_FLAG_COMPRESSED {
            crate::npc_tests::zlib_deflate_payload(&plain)
        } else {
            plain
        };
        let doc = pair(
            body_with_mask(0, 99, 0),
            record_ver(b"SNDR", 0x810, flags, version, &payload),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let winner = doc.inspect_typed_form(&rev, sel.handle());
        let side = doc.inspect_typed_version(&rev, &sel, v(1));
        let cmp = doc.compare_typed_versions(&rev, &sel, [v(0), v(1)]);
        if version != 131 {
            assert!(matches!(
                winner.unwrap().payload,
                TypedInspectionPayload::Unavailable(
                    TypedInspectionUnavailable::UnsupportedInternalVersion {
                        record_type: FOURCC_SNDR,
                        internal_version,
                        supported_version: 131,
                        supported_versions,
                        reason: "sndr_internal_version_not_observed",
                    }
                ) if internal_version == version && supported_versions == ck_fields::supported_internal_versions(FOURCC_SNDR)
            ));
            assert!(matches!(
                side.unwrap().version.payload,
                TypedVersionPayload::Unavailable(
                    TypedVersionUnavailable::UnsupportedInternalVersion {
                        record_type: FOURCC_SNDR,
                        internal_version,
                        supported_version: 131,
                        supported_versions,
                        reason: "sndr_internal_version_not_observed",
                    }
                ) if internal_version == version && supported_versions == ck_fields::supported_internal_versions(FOURCC_SNDR)
            ));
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
        } else if flags == 0x20 {
            assert!(matches!(
                winner.unwrap().payload,
                TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive { .. })
            ));
            assert!(matches!(
                side.unwrap().version.payload,
                TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
                    is_tombstone: true,
                    ..
                })
            ));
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
        } else if flags == 0x1000 {
            assert!(matches!(
                winner.unwrap().payload,
                TypedInspectionPayload::SndrV131 { .. }
            ));
            assert!(matches!(
                side.unwrap().version.payload,
                TypedVersionPayload::Unavailable(TypedVersionUnavailable::IgnoredVersion { .. })
            ));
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
        } else {
            let expected = if flags == ck_format::RECORD_FLAG_COMPRESSED {
                "compressed_sndr_not_supported"
            } else {
                "unobserved_sndr_flags"
            };
            for err in [winner.unwrap_err(), side.unwrap_err(), cmp.unwrap_err()] {
                let Error::MalformedRecord(e) = err else {
                    panic!()
                };
                assert!(e.plugin.as_str().eq_ignore_ascii_case("Patch.esp"));
                assert_eq!(e.record_type, FOURCC_SNDR);
                assert!(matches!(
                    e.kind,
                    TypedRecordErrorKind::UnsupportedSndrLayout {
                        tag: FOURCC_SNDR,
                        subrecord_index: None,
                        offset: None,
                        reason,
                    } if reason == expected
                ));
            }
        }
    }

    for (bad_body, check) in [
        (sub(b"EDID", b"x\0"), "missing_cnam"),
        (
            [sub(b"EDID", b"x"), sub(b"CNAM", &[1; 4])].concat(),
            "bad_edid",
        ),
        (
            [sub(b"EDID", b"x\0"), xxxx_sub(b"CNAM", &[1; 4])].concat(),
            "xxxx",
        ),
        (
            [
                sub(b"EDID", b"x\0"),
                sub(b"CNAM", &[1; 4]),
                sub(b"CNAM", &[2; 4]),
            ]
            .concat(),
            "dup",
        ),
        (
            [sub(b"EDID", b"x\0"), sub(b"CNAM", &[1; 3])].concat(),
            "width",
        ),
    ] {
        let doc = pair(
            body_with_mask(0, 99, 0),
            record_ver(b"SNDR", 0x810, 0, 131, &bad_body),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        let Error::MalformedRecord(e) = doc.inspect_typed_form(&rev, sel.handle()).unwrap_err()
        else {
            panic!()
        };
        match check {
            "missing_cnam" => assert!(matches!(
                e.kind,
                TypedRecordErrorKind::UnsupportedSndrLayout {
                    tag: FOURCC_CNAM,
                    reason: "missing_required_field",
                    ..
                }
            )),
            "bad_edid" => assert!(matches!(
                e.kind,
                TypedRecordErrorKind::UnsupportedSndrLayout {
                    tag: FOURCC_EDID,
                    reason: "invalid_edid_termination",
                    ..
                }
            )),
            "xxxx" => assert!(matches!(
                e.kind,
                TypedRecordErrorKind::UnsupportedSndrLayout {
                    tag: FOURCC_CNAM,
                    reason: "extended_size_not_supported",
                    ..
                }
            )),
            "dup" => assert!(matches!(
                e.kind,
                TypedRecordErrorKind::DuplicateField {
                    tag: FOURCC_CNAM,
                    ..
                }
            )),
            "width" => assert!(matches!(
                e.kind,
                TypedRecordErrorKind::WrongFieldWidth {
                    tag: FOURCC_CNAM,
                    expected: 4,
                    actual: 3,
                    ..
                }
            )),
            _ => unreachable!(),
        }
    }

    let soun_body = [
        sub(b"EDID", b"x\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"SDSC", &[0; 4]),
    ]
    .concat();
    let doc = pair(
        body_with_mask(0, 99, 0),
        record_ver(b"SOUN", 0x810, 0, 131, &soun_body),
    );
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    let cmp = doc
        .compare_typed_versions(&rev, &sel, [v(0), v(1)])
        .unwrap();
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type: FOURCC_SNDR,
                right_type: FOURCC_SOUN,
                ..
            }
        )
    ));
}

#[test]
fn sndr_opaque_truncation_and_exact_budget() {
    let mut body = vec![sub(b"EDID", b"Trunc\0"), sub(b"CNAM", &[1; 4])];
    for i in 0u16..260 {
        body.push(sub(b"CTDA", &i.to_le_bytes()));
    }
    let doc = open_doc(vec![PluginInput::from_memory(
        "Base.esm",
        [
            tes4(1, 1, &[]),
            group(
                b"SNDR",
                &[record_ver(b"SNDR", 0x810, 0, 131, &body.concat())],
            ),
        ]
        .concat(),
        false,
    )]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x810)
        .unwrap();
    let winner = doc.inspect_typed_form(&rev, sel.handle()).unwrap();
    let TypedInspectionPayload::SndrV131 {
        fields,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        total_subrecords,
        ..
    } = &winner.payload
    else {
        panic!()
    };
    assert_eq!(*total_subrecords, 262);
    assert_eq!(*total_opaque_fields, 260);
    assert_eq!(opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert!(*opaque_fields_truncated);
    let exact = size_of::<TypedFormInspector>()
        + fields.allocated_bytes()
        + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
    assert_eq!(winner.result_bytes, exact);
    doc.inspect_typed_form_with_budget(&rev, sel.handle(), exact)
        .unwrap();
    budget_failure(
        doc.inspect_typed_form_with_budget(&rev, sel.handle(), exact - 1)
            .unwrap_err(),
        exact,
    );
}

#[test]
fn sndr_legacy_both_directions_absence_and_v131_compatibility() {
    let v = VersionSelector::Index;
    let bare = sub(b"CNAM", &[0x53, 0x54, 0x44, 0x53]);
    for other in [35, 131] {
        let doc = pair_version(
            130,
            bare.clone(),
            record_ver(b"SNDR", 0x810, 0, other, &body_with_mask(7, 99, 0)),
        );
        let rev = doc.revision();
        let sel = doc
            .resolve_selection_by_key(&rev, "Base.esm", 0x810)
            .unwrap();
        for (index, version) in [(0, 130), (1, other)] {
            let side = doc.inspect_typed_version(&rev, &sel, v(index)).unwrap();
            assert_eq!(side.version.provenance.internal_version, version);
            match side.version.payload {
                TypedVersionPayload::SndrLegacy { fields, .. } if version == 130 => {
                    assert_eq!(fields.raw(b"EDID"), None)
                }
                TypedVersionPayload::SndrLegacy { fields, .. } if version == 35 => {
                    assert_eq!(fields.raw(b"EDID"), Some(b"SynthSndr\0".as_slice()))
                }
                TypedVersionPayload::SndrV131 { fields, .. } if version == 131 => {
                    assert_eq!(fields.raw(b"EDID"), Some(b"SynthSndr\0".as_slice()))
                }
                _ => panic!(),
            }
        }
        for (a, b, presence) in [
            (0, 1, TypedFieldDifference::AddedOnRight),
            (1, 0, TypedFieldDifference::RemovedOnRight),
        ] {
            let cmp = doc
                .compare_typed_versions(&rev, &sel, [v(a), v(b)])
                .unwrap();
            assert!(
                cmp.read_only
                    && !cmp.full_record_equality_claimed
                    && cmp.metadata_differences.internal_version
            );
            let TypedVersionCompareOutcome::SndrLegacy(diff) = cmp.outcome else {
                panic!()
            };
            assert_eq!(
                statuses(diff.fields),
                [
                    presence,
                    TypedFieldDifference::Same,
                    presence,
                    presence,
                    presence
                ]
            );
            assert!(diff.any_known_field_different && !diff.opaque_fields_compared);
            assert_eq!(
                (diff.left_opaque_fields, diff.right_opaque_fields),
                if a == 0 { (0, 5) } else { (5, 0) }
            );
        }
        assert!(!doc.is_dirty());
    }
}
