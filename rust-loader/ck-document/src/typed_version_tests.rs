use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::{
    CancelControl, CatalogQuery, Command, CommandOutput, CompareLimits, Document, DocumentConfig,
    Error, FourCc, GlobV131FieldDiffs, InspectorProjection, KywdV131FieldDiffs, OpenRequest,
    PluginInput, ProvenEditorIdStatus, SemanticActionStatus, SemanticUnsupportedReason, SlotRange,
    TypedFieldDifference, TypedInspectionCoverage, TypedInspectionPayload,
    TypedVersionCompareCoverage, TypedVersionCompareOutcome, TypedVersionPayload, VersionSelector,
    MAX_RESULT_ALLOCATION_BYTES,
};
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED};
use ck_store::ContributionKind;

#[test]
fn active_overrides_provenance_exact_raw_bits_presence_and_opaque_policy() {
    let g_nan_same = record(
        b"GLOB",
        0x00000801,
        0,
        &[
            sub(b"EDID", b"NanSame\0"),
            sub(b"FLTV", &0x7FC0_1234u32.to_le_bytes()),
        ]
        .concat(),
    );
    let g_nan_diff = record(
        b"GLOB",
        0x00000802,
        0,
        &[
            sub(b"EDID", b"NanDiff\0"),
            sub(b"FLTV", &0x7FC0_1234u32.to_le_bytes()),
        ]
        .concat(),
    );
    let g_zero = record(
        b"GLOB",
        0x00000803,
        0,
        &[
            sub(b"EDID", b"SignedZero\0"),
            sub(b"FLTV", &0x0000_0000u32.to_le_bytes()),
        ]
        .concat(),
    );
    let g_presence = record(b"GLOB", 0x00000804, 0, &sub(b"EDID", b"OnlyEdid\0"));
    let g_both_absent = record(b"GLOB", 0x00000805, 0, &sub(b"FNAM", b"f"));
    let g_edid_nul = record(
        b"GLOB",
        0x00000806,
        0,
        &[
            sub(b"EDID", b"RawNul\0"),
            sub(b"FLTV", &1.5f32.to_bits().to_le_bytes()),
        ]
        .concat(),
    );
    let g_edid_interior = record(b"GLOB", 0x00000807, 0, &sub(b"EDID", b"A\0B\0"));
    let g_edid_non_utf8 = record(b"GLOB", 0x00000808, 0, &sub(b"EDID", &[0x80, 0xFF, 0x00]));
    let k_ovr = record(
        b"KYWD",
        0x00000810,
        0,
        &[
            sub(b"EDID", b"BaseKywd\0"),
            sub(b"CNAM", &[0xFF, 0xFF, 0xFF, 0x00]),
            sub(b"TNAM", &[0x00, 0x00, 0x00, 0x00]),
            sub(b"FULL", &[0x01, 0x02, 0x03, 0x04]),
        ]
        .concat(),
    );
    let k_opaque_same_meta = record(
        b"KYWD",
        0x00000811,
        0,
        &[
            sub(b"EDID", b"OpaqueMeta\0"),
            sub(b"CNAM", &[1, 2, 3, 4]),
            sub(b"FULL", &[0xAA, 0xBB, 0xCC, 0xDD]),
        ]
        .concat(),
    );
    let base = [
        tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 10, &[]),
        group(
            b"GLOB",
            &[
                g_nan_same,
                g_nan_diff,
                g_zero,
                g_presence,
                g_both_absent,
                g_edid_nul,
                g_edid_interior,
                g_edid_non_utf8,
            ],
        ),
        group(b"KYWD", &[k_ovr, k_opaque_same_meta]),
    ]
    .concat();

    let p_nan_same = record(
        b"GLOB",
        0x00000801,
        0,
        &[
            sub(b"EDID", b"NanSame\0"),
            sub(b"FLTV", &0x7FC0_1234u32.to_le_bytes()),
        ]
        .concat(),
    );
    let p_nan_diff = record(
        b"GLOB",
        0x00000802,
        0,
        &[
            sub(b"EDID", b"NanDiff\0"),
            sub(b"FLTV", &0x7FC0_5678u32.to_le_bytes()),
        ]
        .concat(),
    );
    let p_zero = record(
        b"GLOB",
        0x00000803,
        0,
        &[
            sub(b"EDID", b"SignedZero\0"),
            sub(b"FLTV", &0x8000_0000u32.to_le_bytes()),
        ]
        .concat(),
    );
    let p_presence = record(
        b"GLOB",
        0x00000804,
        0,
        &sub(b"FLTV", &2.0f32.to_bits().to_le_bytes()),
    );
    let p_both_absent = record(b"GLOB", 0x00000805, 0, &sub(b"FNAM", b"s"));
    let p_edid_nul = record(
        b"GLOB",
        0x00000806,
        0,
        &[
            sub(b"EDID", b"RawNul"),
            sub(b"FLTV", &1.5f32.to_bits().to_le_bytes()),
        ]
        .concat(),
    );
    let p_edid_interior = record(b"GLOB", 0x00000807, 0, &sub(b"EDID", b"A\0C\0"));
    let p_edid_non_utf8 = record(b"GLOB", 0x00000808, 0, &sub(b"EDID", &[0x80, 0xFF, 0x00]));
    let pk_ovr = record(
        b"KYWD",
        0x00000810,
        0,
        &[
            sub(b"EDID", b"PatchKywd\0"),
            sub(b"CNAM", &[0xFF, 0xFF, 0xFF, 0x00]),
            sub(b"DNAM", b"opaque\0"),
        ]
        .concat(),
    );
    let pk_opaque_same_meta = record(
        b"KYWD",
        0x00000811,
        0,
        &[
            sub(b"EDID", b"OpaqueMeta\0"),
            sub(b"CNAM", &[1, 2, 3, 4]),
            sub(b"FULL", &[0x11, 0x22, 0x33, 0x44]),
        ]
        .concat(),
    );
    let patch = [
        tes4(0, 10, &[b"Base.esm\0"]),
        group(
            b"GLOB",
            &[
                p_nan_same,
                p_nan_diff,
                p_zero,
                p_presence,
                p_both_absent,
                p_edid_nul,
                p_edid_interior,
                p_edid_non_utf8,
            ],
        ),
        group(b"KYWD", &[pk_ovr, pk_opaque_same_meta]),
    ]
    .concat();

    let doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ]);
    let rev = doc.revision();

    let sel_zero = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x803)
        .unwrap();
    let base_ver = doc
        .inspect_typed_version(&rev, &sel_zero, VersionSelector::Index(0))
        .unwrap();
    assert!(base_ver.read_only);
    assert_eq!(base_ver.total_versions, 2);
    assert_eq!(base_ver.version.provenance.version_index, 0);
    assert_eq!(base_ver.version.provenance.plugin_name, "base.esm");
    assert!(!base_ver.version.provenance.is_winner);
    assert!(!base_ver.version.provenance.is_active_plugin);
    assert!(base_ver.version.provenance.plugin_localized);
    assert_eq!(
        base_ver.version.provenance.contribution_kind,
        ContributionKind::InitialOwnDefinition
    );
    assert_eq!(
        base_ver.version.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    let TypedVersionPayload::GlobV131 { fields: bf, .. } = &base_ver.version.payload else {
        panic!("expected GlobV131");
    };
    assert_eq!(bf.fltv.unwrap().raw_bits(), 0x0000_0000);

    let patch_ver = doc
        .inspect_typed_version(&rev, &sel_zero, VersionSelector::Index(1))
        .unwrap();
    assert_eq!(patch_ver.version.provenance.version_index, 1);
    assert_eq!(patch_ver.version.provenance.plugin_name, "patch.esp");
    assert!(patch_ver.version.provenance.is_winner);
    assert!(patch_ver.version.provenance.is_active_plugin);
    assert!(!patch_ver.version.provenance.plugin_localized);
    assert_eq!(
        patch_ver.version.provenance.contribution_kind,
        ContributionKind::OverrideOfOwnDefinition
    );
    let TypedVersionPayload::GlobV131 { fields: pf, .. } = &patch_ver.version.payload else {
        panic!("expected GlobV131");
    };
    assert_eq!(pf.fltv.unwrap().raw_bits(), 0x8000_0000);

    let by_handle = doc
        .inspect_typed_version(
            &rev,
            &sel_zero,
            VersionSelector::Handle(base_ver.version.provenance.handle),
        )
        .unwrap();
    assert_eq!(by_handle.version, base_ver.version);

    let cmp_zero = doc
        .compare_typed_versions(
            &rev,
            &sel_zero,
            [
                VersionSelector::Handle(base_ver.version.provenance.handle),
                VersionSelector::Handle(patch_ver.version.provenance.handle),
            ],
        )
        .unwrap();
    assert!(cmp_zero.read_only);
    assert!(!cmp_zero.full_record_equality_claimed);
    assert!(!cmp_zero.metadata_differences.same_version_handle);
    assert!(cmp_zero.metadata_differences.contributing_plugin);
    assert!(!cmp_zero.metadata_differences.record_type);
    assert!(!cmp_zero.metadata_differences.internal_version);
    assert_eq!(
        cmp_zero.coverage,
        TypedVersionCompareCoverage::KnownFieldsOnly
    );
    assert_eq!(
        cmp_zero.outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                fltv: TypedFieldDifference::DifferentValue,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );
    assert!(cmp_zero.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);

    let compare_glob = |id: u32| {
        let sel = doc.resolve_selection_by_key(&rev, "base.esm", id).unwrap();
        doc.compare_typed_versions(
            &rev,
            &sel,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap()
    };

    assert_eq!(
        compare_glob(0x801).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                fltv: TypedFieldDifference::Same,
            },
            any_known_field_different: false,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );
    assert_eq!(
        compare_glob(0x802).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                fltv: TypedFieldDifference::DifferentValue,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );
    assert_eq!(
        compare_glob(0x804).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::RemovedOnRight,
                fltv: TypedFieldDifference::AddedOnRight,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );
    assert_eq!(
        compare_glob(0x805).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::BothAbsent,
                fltv: TypedFieldDifference::BothAbsent,
            },
            any_known_field_different: false,
            left_opaque_fields: 1,
            right_opaque_fields: 1,
            opaque_fields_compared: false,
        }
    );
    assert_eq!(
        compare_glob(0x806).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::DifferentValue,
                fltv: TypedFieldDifference::Same,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );
    assert_eq!(
        compare_glob(0x807).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::DifferentValue,
                fltv: TypedFieldDifference::BothAbsent,
            },
            any_known_field_different: true,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );
    assert_eq!(
        compare_glob(0x808).outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                fltv: TypedFieldDifference::BothAbsent,
            },
            any_known_field_different: false,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );

    let sel_kywd = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x810)
        .unwrap();
    let cmp_kywd = doc
        .compare_typed_versions(
            &rev,
            &sel_kywd,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!cmp_kywd.full_record_equality_claimed);
    assert_eq!(
        cmp_kywd.outcome,
        TypedVersionCompareOutcome::KywdV131 {
            fields: KywdV131FieldDiffs {
                edid: TypedFieldDifference::DifferentValue,
                cnam: TypedFieldDifference::Same,
                tnam: TypedFieldDifference::RemovedOnRight,
            },
            any_known_field_different: true,
            left_opaque_fields: 1,
            right_opaque_fields: 1,
            opaque_fields_compared: false,
        }
    );

    let sel_opaque = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x811)
        .unwrap();
    let cmp_opaque = doc
        .compare_typed_versions(
            &rev,
            &sel_opaque,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!cmp_opaque.full_record_equality_claimed);
    assert_eq!(
        cmp_opaque.outcome,
        TypedVersionCompareOutcome::KywdV131 {
            fields: KywdV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                cnam: TypedFieldDifference::Same,
                tnam: TypedFieldDifference::BothAbsent,
            },
            any_known_field_different: false,
            left_opaque_fields: 1,
            right_opaque_fields: 1,
            opaque_fields_compared: false,
        }
    );
}

#[test]
fn same_foreign_stale_wrong_form_and_state_preservation() {
    let base = [
        tes4(FILE_FLAG_ESM, 3, &[]),
        group(
            b"GLOB",
            &[
                record(
                    b"GLOB",
                    0x801,
                    0,
                    &[
                        sub(b"EDID", b"G1Base\0"),
                        sub(b"FLTV", &1.0f32.to_bits().to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(
                    b"GLOB",
                    0x802,
                    0,
                    &[
                        sub(b"EDID", b"G2Base\0"),
                        sub(b"FLTV", &2.0f32.to_bits().to_le_bytes()),
                    ]
                    .concat(),
                ),
            ],
        ),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x820,
                0,
                &[
                    sub(b"LNAM", &0x801u32.to_le_bytes()),
                    sub(b"LNAM", &0x802u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat();
    let patch = [
        tes4(0, 3, &[b"Base.esm\0"]),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x801,
                0,
                &[
                    sub(b"EDID", b"G1Patch\0"),
                    sub(b"FLTV", &3.0f32.to_bits().to_le_bytes()),
                ]
                .concat(),
            )],
        ),
        group(
            b"FLST",
            &[
                record(
                    b"FLST",
                    0x820,
                    0,
                    &[
                        sub(b"LNAM", &0x802u32.to_le_bytes()),
                        sub(b"LNAM", &0x801u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(
                    b"FLST",
                    0x01000830,
                    0,
                    &[
                        sub(b"LNAM", &0x801u32.to_le_bytes()),
                        sub(b"LNAM", &0x802u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
            ],
        ),
    ]
    .concat();
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ]);

    let closed = Document::new(DocumentConfig::default());
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(req.clone(), CancelControl::none()).unwrap();
    let other = open_doc(req.plugins.clone());

    let rev0 = doc.revision();
    let sel1 = doc
        .resolve_selection_by_key(&rev0, "base.esm", 0x801)
        .unwrap();
    let sel2 = doc
        .resolve_selection_by_key(&rev0, "base.esm", 0x802)
        .unwrap();
    let foreign_sel = other
        .resolve_selection_by_key(&other.revision(), "base.esm", 0x801)
        .unwrap();

    assert!(matches!(
        closed.inspect_typed_version(&closed.revision(), &sel1, VersionSelector::Index(0)),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        closed.compare_typed_versions(
            &closed.revision(),
            &sel1,
            [VersionSelector::Index(0), VersionSelector::Index(0)]
        ),
        Err(Error::NoDocument)
    ));

    let v0_handle = doc
        .inspect_typed_version(&rev0, &sel1, VersionSelector::Index(0))
        .unwrap()
        .version
        .provenance
        .handle;
    let wrong_form_handle = doc
        .inspect_typed_version(&rev0, &sel2, VersionSelector::Index(0))
        .unwrap()
        .version
        .provenance
        .handle;
    let foreign_ver_handle = other
        .inspect_typed_version(&other.revision(), &foreign_sel, VersionSelector::Index(0))
        .unwrap()
        .version
        .provenance
        .handle;

    let same_cmp = doc
        .compare_typed_versions(
            &rev0,
            &sel1,
            [
                VersionSelector::Handle(v0_handle),
                VersionSelector::Index(0),
            ],
        )
        .unwrap();
    assert!(same_cmp.metadata_differences.same_version_handle);
    assert!(!same_cmp.metadata_differences.contributing_plugin);
    assert!(!same_cmp.full_record_equality_claimed);
    assert_eq!(
        same_cmp.outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                fltv: TypedFieldDifference::Same,
            },
            any_known_field_different: false,
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }
    );

    assert!(matches!(
        doc.inspect_typed_version(&other.revision(), &sel1, VersionSelector::Index(0)),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev0, &foreign_sel, VersionSelector::Index(0)),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev0, &sel1, VersionSelector::Handle(foreign_ver_handle)),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev0, &sel1, VersionSelector::Handle(wrong_form_handle)),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev0, &sel1, VersionSelector::Index(2)),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.compare_typed_versions(
            &rev0,
            &sel1,
            [
                VersionSelector::Index(0),
                VersionSelector::Handle(wrong_form_handle)
            ]
        ),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.compare_typed_versions(
            &rev0,
            &sel1,
            [
                VersionSelector::Handle(foreign_ver_handle),
                VersionSelector::Index(1)
            ]
        ),
        Err(Error::StaleHandle)
    ));

    let own_flst = doc.find_form("patch.esp", 0x830).unwrap();
    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: own_flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edited");
    };
    let CommandOutput::Edited { revision: rev2, .. } =
        doc.execute(Command::Undo { revision: rev1 }).unwrap()
    else {
        panic!("expected undo");
    };

    assert!(matches!(
        doc.inspect_typed_version(&rev0, &sel1, VersionSelector::Index(0)),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.inspect_typed_version(&rev2, &sel1, VersionSelector::Index(0)),
        Err(Error::StaleHandle)
    ));

    let sel1_rev2 = doc.select_form(&rev2, "base.esm", 0x801).unwrap();
    let sel_flst_rev2 = doc
        .resolve_selection_by_key(&rev2, "base.esm", 0x820)
        .unwrap();
    let cat_cursor = doc
        .catalog_page(&rev2, &CatalogQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let cmp_cursor = doc
        .compare_form_versions(
            &rev2,
            &sel_flst_rev2,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            CompareLimits {
                rows: 1,
                fields_per_side: 1,
            },
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let status_before = doc.status();

    let after_edit_same_gen = doc
        .inspect_typed_version(&rev2, &sel1_rev2, VersionSelector::Handle(v0_handle))
        .unwrap();
    assert_eq!(
        after_edit_same_gen.version.provenance.plugin_name,
        "base.esm"
    );
    let _ = doc
        .compare_typed_versions(
            &rev2,
            &sel1_rev2,
            [
                VersionSelector::Handle(v0_handle),
                VersionSelector::Index(1),
            ],
        )
        .unwrap();
    let _ = doc.inspect_typed_version(&rev2, &sel1_rev2, VersionSelector::Index(99));

    assert_eq!(doc.status(), status_before);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel1_rev2.handle()
    );
    assert!(doc
        .catalog_page(
            &rev2,
            &CatalogQuery::new().with_page_size(1),
            Some(&cat_cursor)
        )
        .is_ok());
    assert!(doc
        .compare_form_versions(
            &rev2,
            &sel_flst_rev2,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            CompareLimits {
                rows: 1,
                fields_per_side: 1,
            },
            Some(&cmp_cursor),
        )
        .is_ok());

    let legacy_inspect = doc
        .inspect_selection(&rev2, &sel1_rev2, SlotRange::default())
        .unwrap();
    assert!(matches!(
        legacy_inspect.projection,
        InspectorProjection::NativeOnlyOpaque { .. }
    ));
    assert_eq!(
        legacy_inspect.editor_id,
        ProvenEditorIdStatus::UnavailableOpaqueRecord
    );
    assert_eq!(
        legacy_inspect.capabilities.replace_list_slot,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NativeOnlyOpaqueRecord)
    );
    let winner_typed = doc.inspect_typed_selected(&rev2).unwrap();
    assert_eq!(
        winner_typed.winner_source_plugin.as_deref(),
        Some("patch.esp")
    );
    assert!(matches!(
        winner_typed.payload,
        TypedInspectionPayload::GlobV131 { .. }
    ));
    assert_eq!(winner_typed.winner_record_type, Some(FourCc(*b"GLOB")));

    doc.open(req.with_discard_unsaved(true), CancelControl::none())
        .unwrap();
    let gen2_rev = doc.revision();
    let gen2_sel = doc
        .resolve_selection_by_key(&gen2_rev, "base.esm", 0x801)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&gen2_rev, &gen2_sel, VersionSelector::Handle(v0_handle)),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.compare_typed_versions(
            &gen2_rev,
            &gen2_sel,
            [
                VersionSelector::Handle(v0_handle),
                VersionSelector::Index(0)
            ]
        ),
        Err(Error::StaleHandle)
    ));
}
