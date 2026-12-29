use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::typed_version::{compare_sides, version_availability_unavailable};
use crate::{
    CancelControl, Document, DocumentConfig, Error, FourCc, GlobV131FieldDiffs,
    InspectorProjection, KywdV131FieldDiffs, LoadProfile, OpenRequest, PluginInput,
    RecordFlagsDetail, Scope, SlotRange, TypedFieldDifference, TypedFieldOffset,
    TypedInspectionCoverage, TypedOpaqueField, TypedRecordErrorKind, TypedVersionCompareCoverage,
    TypedVersionCompareOutcome, TypedVersionCompareUnavailable, TypedVersionComparison,
    TypedVersionInspector, TypedVersionPayload, TypedVersionUnavailable, VersionSelector,
    WinnerOutcome, MAX_TYPED_SUBRECORDS,
};
use ck_format::{FILE_FLAG_ESM, RECORD_FLAG_COMPRESSED};
use ck_store::{RawRecordFlags, RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED};
use std::mem::size_of;
use std::path::PathBuf;

fn zlib_stored_payload(body: &[u8]) -> Vec<u8> {
    assert!(body.len() <= u16::MAX as usize);
    let len = body.len() as u16;
    let nlen = !len;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in body {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let adler = ((b << 16) | a).to_be_bytes();
    let mut out = Vec::with_capacity(4 + 2 + 5 + body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01, 0x01]);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&nlen.to_le_bytes());
    out.extend_from_slice(body);
    out.extend_from_slice(&adler);
    out
}

#[test]
fn availability_policy_tombstone_ignored_type_mismatch_unsupported_and_blocked() {
    let base = [
        tes4(FILE_FLAG_ESM, 7, &[]),
        group(
            b"KYWD",
            &[
                record(
                    b"KYWD",
                    0x801,
                    0,
                    &[sub(b"EDID", b"DelBase\0"), sub(b"CNAM", &[1, 2, 3, 4])].concat(),
                ),
                record(
                    b"KYWD",
                    0x802,
                    RECORD_FLAG_DELETED,
                    &sub(b"EDID", b"EarlyDel\0"),
                ),
                record(
                    b"KYWD",
                    0x803,
                    RECORD_FLAG_IGNORED,
                    &sub(b"EDID", b"IgnOnly\0"),
                ),
                record(
                    b"KYWD",
                    0x804,
                    RECORD_FLAG_IGNORED | RECORD_FLAG_DELETED,
                    &sub(b"EDID", b"IgnDel\0"),
                ),
                record(
                    b"KYWD",
                    0x805,
                    0,
                    &[sub(b"EDID", b"ConflictK\0"), sub(b"CNAM", &[9, 8, 7, 6])].concat(),
                ),
            ],
        ),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x806,
                0,
                &[
                    sub(b"EDID", b"Ver131\0"),
                    sub(b"FLTV", &1.0f32.to_bits().to_le_bytes()),
                ]
                .concat(),
            )],
        ),
        group(b"FLST", &[record(b"FLST", 0x807, 0, &[])]),
    ]
    .concat();

    let patch = [
        tes4(0, 5, &[b"Base.esm\0"]),
        group(
            b"KYWD",
            &[
                record(b"KYWD", 0x801, RECORD_FLAG_DELETED, &[]),
                record(
                    b"KYWD",
                    0x802,
                    0,
                    &[sub(b"EDID", b"Revived\0"), sub(b"TNAM", &[5, 0, 0, 0])].concat(),
                ),
            ],
        ),
        group(
            b"GLOB",
            &[
                record(
                    b"GLOB",
                    0x805,
                    0,
                    &[
                        sub(b"EDID", b"ConflictG\0"),
                        sub(b"FLTV", &2.0f32.to_bits().to_le_bytes()),
                    ]
                    .concat(),
                ),
                record_ver(b"GLOB", 0x806, 0, 130, &sub(b"EDID", b"Ver130\0")),
            ],
        ),
        group(b"FLST", &[record(b"FLST", 0x807, 0, &[])]),
    ]
    .concat();

    let doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, false),
    ]);
    let rev = doc.revision();

    let sel_del = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x801)
        .unwrap();
    let del_base = doc
        .inspect_typed_version(&rev, &sel_del, VersionSelector::Index(0))
        .unwrap();
    assert!(matches!(del_base.winner, WinnerOutcome::Deleted { .. }));
    assert!(!del_base.version.provenance.is_winner);
    assert!(!del_base.version.provenance.is_tombstone);
    assert!(matches!(
        del_base.version.payload,
        TypedVersionPayload::KywdV131 { .. }
    ));

    let del_tomb = doc
        .inspect_typed_version(&rev, &sel_del, VersionSelector::Index(1))
        .unwrap();
    assert!(del_tomb.version.provenance.is_tombstone);
    assert_eq!(
        del_tomb.version.coverage,
        TypedInspectionCoverage::Unavailable
    );
    assert!(matches!(
        del_tomb.version.payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
            is_tombstone: true,
            ..
        })
    ));

    let cmp_del = doc
        .compare_typed_versions(
            &rev,
            &sel_del,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert_eq!(cmp_del.coverage, TypedVersionCompareCoverage::Unavailable);
    assert!(matches!(
        cmp_del.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: true,
            right_available: false,
            ..
        })
    ));

    let sel_revived = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x802)
        .unwrap();
    let early_del = doc
        .inspect_typed_version(&rev, &sel_revived, VersionSelector::Index(0))
        .unwrap();
    assert!(matches!(
        early_del.version.payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::DeletedVersion {
            is_tombstone: false,
            ..
        })
    ));
    let revived = doc
        .inspect_typed_version(&rev, &sel_revived, VersionSelector::Index(1))
        .unwrap();
    assert!(revived.version.provenance.is_winner);
    assert!(matches!(
        revived.version.payload,
        TypedVersionPayload::KywdV131 { .. }
    ));

    for id in [0x803u32, 0x804u32] {
        let sel = doc.resolve_selection_by_key(&rev, "base.esm", id).unwrap();
        let ign = doc
            .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
            .unwrap();
        assert!(matches!(
            ign.version.payload,
            TypedVersionPayload::Unavailable(TypedVersionUnavailable::IgnoredVersion { .. })
        ));
    }

    let sel_conf = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x805)
        .unwrap();
    let cmp_conf = doc
        .compare_typed_versions(
            &rev,
            &sel_conf,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(cmp_conf.metadata_differences.record_type);
    assert!(matches!(
        cmp_conf.sides[0].payload,
        TypedVersionPayload::KywdV131 { .. }
    ));
    assert!(matches!(
        cmp_conf.sides[1].payload,
        TypedVersionPayload::GlobV131 { .. }
    ));
    assert_eq!(cmp_conf.coverage, TypedVersionCompareCoverage::Unavailable);
    assert!(matches!(
        cmp_conf.outcome,
        TypedVersionCompareOutcome::Unavailable(
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type,
                right_type,
                ..
            }
        ) if left_type == FourCc(*b"KYWD") && right_type == FourCc(*b"GLOB")
    ));

    let sel_ver = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x806)
        .unwrap();
    let cmp_ver = doc
        .compare_typed_versions(
            &rev,
            &sel_ver,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(cmp_ver.metadata_differences.internal_version);
    assert!(matches!(
        cmp_ver.sides[1].payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
            internal_version: 130,
            supported_version: 131,
            ..
        })
    ));
    assert!(matches!(
        cmp_ver.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: true,
            right_available: false,
            ..
        })
    ));

    let sel_flst = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x807)
        .unwrap();
    let cmp_flst = doc
        .compare_typed_versions(
            &rev,
            &sel_flst,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cmp_flst.sides[0].payload,
        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedRecordType {
            reason: "typed_inspection_supports_only_glob_kywd_gmst_dobj_avif_and_fact_v131",
            record_type,
            ..
        }) if record_type == FourCc(*b"FLST")
    ));
    assert!(matches!(
        cmp_flst.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: false,
            ..
        })
    ));

    assert!(matches!(
        version_availability_unavailable(
            Scope::Blocked,
            RecordFlagsDetail::from_raw(RawRecordFlags::new(0)),
            false,
            FourCc(*b"GLOB"),
            131,
        ),
        Some(TypedVersionUnavailable::Blocked { .. })
    ));
    let (blocked_cov, blocked_out) =
        compare_sides(Scope::Blocked, &cmp_conf.sides[0], &cmp_conf.sides[1]);
    assert_eq!(blocked_cov, TypedVersionCompareCoverage::Unavailable);
    assert!(matches!(
        blocked_out,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::Blocked { .. })
    ));
}

#[test]
fn compressed_framing_malformed_and_exact_shared_budget() {
    let comp_base_body = [
        sub(b"EDID", b"CompBase\0"),
        sub(b"FLTV", &4.5f32.to_bits().to_le_bytes()),
    ]
    .concat();
    let comp_patch_body = [
        sub(b"EDID", b"CompBase\0"),
        sub(b"FLTV", &9.0f32.to_bits().to_le_bytes()),
    ]
    .concat();
    let over_cap_body = [
        sub(b"ZZZZ", &[]).repeat(MAX_TYPED_SUBRECORDS),
        b"BAD".to_vec(),
    ]
    .concat();

    let base = [
        tes4(FILE_FLAG_ESM, 5, &[]),
        group(
            b"GLOB",
            &[
                record(
                    b"GLOB",
                    0x801,
                    RECORD_FLAG_COMPRESSED,
                    &zlib_stored_payload(&comp_base_body),
                ),
                record(
                    b"GLOB",
                    0x802,
                    0,
                    &[sub(b"EDID", b"abcd\0"), sub(b"ZZZZ", &[])].concat(),
                ),
                record(
                    b"GLOB",
                    0x803,
                    0,
                    &[sub(b"FLTV", &[0; 4]), sub(b"FLTV", &[1, 0, 0, 0])].concat(),
                ),
                record(
                    b"GLOB",
                    0x804,
                    RECORD_FLAG_COMPRESSED,
                    &zlib_stored_payload(&over_cap_body),
                ),
            ],
        ),
        group(
            b"KYWD",
            &[record(b"KYWD", 0x805, 0, &sub(b"EDID", b"Conf\0"))],
        ),
    ]
    .concat();

    let patch = [
        tes4(0, 5, &[b"Base.esm\0"]),
        group(
            b"GLOB",
            &[
                record(b"GLOB", 0x801, 0, &comp_patch_body),
                record(
                    b"GLOB",
                    0x802,
                    0,
                    &[sub(b"EDID", b"wxyz01\0"), sub(b"YYYY", &[])].concat(),
                ),
                record(b"GLOB", 0x803, 0, &sub(b"FLTV", &[0; 4])),
                record(b"GLOB", 0x804, 0, &sub(b"EDID", b"OkWin\0")),
                record(b"GLOB", 0x805, 0, &sub(b"EDID", b"Conf2\0")),
            ],
        ),
    ]
    .concat();

    let doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, false),
    ]);
    let rev = doc.revision();

    let sel_comp = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x801)
        .unwrap();
    let cmp_comp = doc
        .compare_typed_versions(
            &rev,
            &sel_comp,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(cmp_comp.sides[0].provenance.is_compressed);
    assert!(!cmp_comp.sides[1].provenance.is_compressed);
    assert!(cmp_comp.metadata_differences.compression);
    assert!(cmp_comp.metadata_differences.flags);
    let TypedVersionPayload::GlobV131 { fields: lf, .. } = &cmp_comp.sides[0].payload else {
        panic!("expected left GlobV131");
    };
    let TypedVersionPayload::GlobV131 { fields: rf, .. } = &cmp_comp.sides[1].payload else {
        panic!("expected right GlobV131");
    };
    assert!(matches!(
        lf.edid.as_ref().unwrap().framing.offset,
        TypedFieldOffset::DecodedBody(_)
    ));
    assert!(matches!(
        rf.edid.as_ref().unwrap().framing.offset,
        TypedFieldOffset::SourceFile(_)
    ));
    assert_eq!(
        cmp_comp.outcome,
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

    let sel_dup = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x803)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_version(&rev, &sel_dup, VersionSelector::Index(0)),
        Err(Error::MalformedRecord(err))
            if err.plugin == "base.esm"
                && matches!(err.kind, TypedRecordErrorKind::DuplicateField { tag, .. } if tag == FourCc(*b"FLTV"))
    ));
    assert!(doc
        .inspect_typed_version(&rev, &sel_dup, VersionSelector::Index(1))
        .is_ok());

    let sel_cap = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x804)
        .unwrap();
    assert!(matches!(
        doc.compare_typed_versions(
            &rev,
            &sel_cap,
            [VersionSelector::Index(0), VersionSelector::Index(1)]
        ),
        Err(Error::MalformedRecord(err))
            if err.plugin == "base.esm"
                && matches!(err.kind, TypedRecordErrorKind::SubrecordCountLimitExceeded { limit } if limit == MAX_TYPED_SUBRECORDS)
    ));

    let sel_budget = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x802)
        .unwrap();
    let single_base = size_of::<TypedVersionInspector>();
    let opaque = size_of::<TypedOpaqueField>();
    let side0_dyn = 5 + opaque;
    let side1_dyn = 7 + opaque;
    assert!(matches!(
        doc.inspect_typed_version_with_budget(&rev, &sel_budget, VersionSelector::Index(0), single_base - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == single_base && budget_bytes == single_base - 1
    ));
    assert!(matches!(
        doc.inspect_typed_version_with_budget(&rev, &sel_budget, VersionSelector::Index(0), single_base + side0_dyn - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == single_base + side0_dyn && budget_bytes == single_base + side0_dyn - 1
    ));
    let exact_single = doc
        .inspect_typed_version_with_budget(
            &rev,
            &sel_budget,
            VersionSelector::Index(0),
            single_base + side0_dyn,
        )
        .unwrap();
    assert_eq!(exact_single.result_bytes, single_base + side0_dyn);

    let cmp_base = size_of::<TypedVersionComparison>();
    let total_cmp = cmp_base + side0_dyn + side1_dyn;
    assert!(matches!(
        doc.compare_typed_versions_with_budget(
            &rev,
            &sel_budget,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            cmp_base - 1
        ),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == cmp_base && budget_bytes == cmp_base - 1
    ));
    assert!(matches!(
        doc.compare_typed_versions_with_budget(
            &rev,
            &sel_budget,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            cmp_base + side0_dyn
        ),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == total_cmp && budget_bytes == cmp_base + side0_dyn
    ));
    assert!(matches!(
        doc.compare_typed_versions_with_budget(
            &rev,
            &sel_budget,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            total_cmp - 1
        ),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == total_cmp && budget_bytes == total_cmp - 1
    ));
    let exact_cmp = doc
        .compare_typed_versions_with_budget(
            &rev,
            &sel_budget,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            total_cmp,
        )
        .unwrap();
    assert_eq!(exact_cmp.result_bytes, total_cmp);
    let repeated_total = cmp_base + 2 * side0_dyn;
    let repeated = [VersionSelector::Index(0), VersionSelector::Index(0)];
    assert!(matches!(
        doc.compare_typed_versions_with_budget(&rev, &sel_budget, repeated, repeated_total - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == repeated_total && budget_bytes == repeated_total - 1
    ));
    let exact_repeated = doc
        .compare_typed_versions_with_budget(&rev, &sel_budget, repeated, repeated_total)
        .unwrap();
    assert_eq!(exact_repeated.result_bytes, repeated_total);
    assert!(exact_repeated.metadata_differences.same_version_handle);
    assert!(matches!(
        exact_repeated.outcome,
        TypedVersionCompareOutcome::GlobV131 {
            any_known_field_different: false,
            ..
        }
    ));

    let sel_conf = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x805)
        .unwrap();
    let conf_total = cmp_base + 2 * size_of::<FourCc>() + 5 + 6;
    assert!(matches!(
        doc.compare_typed_versions_with_budget(
            &rev,
            &sel_conf,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            conf_total - 1
        ),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == conf_total && budget_bytes == conf_total - 1
    ));
    let exact_conf = doc
        .compare_typed_versions_with_budget(
            &rev,
            &sel_conf,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
            conf_total,
        )
        .unwrap();
    assert_eq!(exact_conf.result_bytes, conf_total);
}

#[test]
#[ignore]
fn opt_in_installed_fallout4_esm_glob_kywd_with_synthetic_override() {
    let path = std::env::var_os("NCK_FALLOUT4_ESM").map_or_else(
        || {
            PathBuf::from(
                r"C:\Program Files (x86)\Steam\steamapps\common\Fallout 4\Data\Fallout4.esm",
            )
        },
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "Fallout4.esm not found at {path:?}; set NCK_FALLOUT4_ESM to run opt-in master test"
    );

    let g_override = record(
        b"GLOB",
        0x0024A3C7,
        0,
        &[
            sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
            sub(b"FLTV", &1.0f32.to_bits().to_le_bytes()),
        ]
        .concat(),
    );
    let k_override = record(
        b"KYWD",
        0x0024A4C2,
        0,
        &[
            sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
            sub(b"CNAM", &[0x01, 0x02, 0x03, 0x00]),
            sub(b"TNAM", &[0x00, 0x00, 0x00, 0x00]),
        ]
        .concat(),
    );
    let synthetic_patch = [
        tes4(0, 2, &[b"Fallout4.esm\0"]),
        group(b"GLOB", &[g_override]),
        group(b"KYWD", &[k_override]),
    ]
    .concat();

    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(path, false).unwrap(),
                PluginInput::from_memory("SyntheticOverride.esp", synthetic_patch, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let status_before = doc.status();

    let sel_glob = doc
        .resolve_selection_by_key(&rev, "fallout4.esm", 0x0024A3C7)
        .unwrap();
    let glob_base = doc
        .inspect_typed_version(&rev, &sel_glob, VersionSelector::Index(0))
        .unwrap();
    assert_eq!(glob_base.total_versions, 2);
    assert_eq!(glob_base.version.provenance.plugin_name, "fallout4.esm");
    assert!(!glob_base.version.provenance.is_winner);
    assert!(glob_base.version.provenance.plugin_localized);
    let TypedVersionPayload::GlobV131 { fields: gbf, .. } = &glob_base.version.payload else {
        panic!("expected base GlobV131");
    };
    assert_eq!(
        gbf.edid.as_ref().unwrap().raw_bytes(),
        b"VRWorkshopShared_IsInstalled\0"
    );
    assert_eq!(gbf.fltv.unwrap().raw_bits(), 0x0000_0000);

    let glob_cmp = doc
        .compare_typed_versions(
            &rev,
            &sel_glob,
            [
                VersionSelector::Handle(glob_base.version.provenance.handle),
                VersionSelector::Index(1),
            ],
        )
        .unwrap();
    assert!(glob_cmp.read_only);
    assert!(!glob_cmp.full_record_equality_claimed);
    assert!(glob_cmp.metadata_differences.contributing_plugin);
    assert_eq!(
        glob_cmp.sides[1].provenance.plugin_name,
        "syntheticoverride.esp"
    );
    assert!(glob_cmp.sides[1].provenance.is_winner);
    assert!(matches!(
        glob_cmp.outcome,
        TypedVersionCompareOutcome::GlobV131 {
            fields: GlobV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                fltv: TypedFieldDifference::DifferentValue,
            },
            any_known_field_different: true,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
            ..
        }
    ));

    let sel_kywd = doc
        .resolve_selection_by_key(&rev, "fallout4.esm", 0x0024A4C2)
        .unwrap();
    let kywd_base = doc
        .inspect_typed_version(&rev, &sel_kywd, VersionSelector::Index(0))
        .unwrap();
    assert_eq!(kywd_base.version.provenance.plugin_name, "fallout4.esm");
    assert!(!kywd_base.version.provenance.is_winner);
    let TypedVersionPayload::KywdV131 { fields: kbf, .. } = &kywd_base.version.payload else {
        panic!("expected base KywdV131");
    };
    assert_eq!(
        kbf.edid.as_ref().unwrap().raw_bytes(),
        b"BypassDestroyedExplosionTest\0"
    );
    assert_eq!(kbf.cnam.unwrap().raw_u32(), 0x00FF_FFFF);
    assert_eq!(kbf.tnam.unwrap().raw_u32(), 0x0000_0000);

    let kywd_cmp = doc
        .compare_typed_versions(
            &rev,
            &sel_kywd,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!kywd_cmp.full_record_equality_claimed);
    assert!(matches!(
        kywd_cmp.outcome,
        TypedVersionCompareOutcome::KywdV131 {
            fields: KywdV131FieldDiffs {
                edid: TypedFieldDifference::Same,
                cnam: TypedFieldDifference::DifferentValue,
                tnam: TypedFieldDifference::Same,
            },
            any_known_field_different: true,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
            ..
        }
    ));

    let legacy = doc
        .inspect_selection(&rev, &sel_glob, SlotRange::default())
        .unwrap();
    assert!(matches!(
        legacy.projection,
        InspectorProjection::NativeOnlyOpaque { .. }
    ));
    let winner_typed = doc
        .inspect_typed_by_key(&rev, "fallout4.esm", 0x0024A3C7)
        .unwrap();
    assert_eq!(
        winner_typed.winner_source_plugin.as_deref(),
        Some("syntheticoverride.esp")
    );
    assert_eq!(doc.status(), status_before);
}

#[test]
fn gmst_raw_data_shared_budget_and_presence() {
    let plugin = |header: Vec<u8>, data: Vec<u8>| {
        let body = [sub(b"EDID", b"sX\0"), data].concat();
        [header, group(b"GMST", &[record(b"GMST", 0x801, 0, &body)])].concat()
    };
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            plugin(tes4(FILE_FLAG_ESM, 1, &[]), vec![]),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            plugin(tes4(0, 1, &[b"Base.esm\0"]), sub(b"DATA", b"abc\0")),
            false,
        ),
    ]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "base.esm", 0x801)
        .unwrap();
    let v = VersionSelector::Index;
    for (indices, diff, bytes) in [
        ([v(0), v(1)], TypedFieldDifference::AddedOnRight, 10),
        ([v(1), v(0)], TypedFieldDifference::RemovedOnRight, 10),
        ([v(1), v(1)], TypedFieldDifference::Same, 14),
        ([v(0), v(0)], TypedFieldDifference::BothAbsent, 6),
    ] {
        let limit = size_of::<TypedVersionComparison>() + bytes;
        assert!(matches!(
            doc.compare_typed_versions_with_budget(&rev, &sel, indices, limit - 1),
            Err(Error::ResultBudgetExceeded { .. })
        ));
        let cmp = doc
            .compare_typed_versions_with_budget(&rev, &sel, indices, limit)
            .unwrap();
        assert_eq!(cmp.result_bytes, limit);
        let TypedVersionCompareOutcome::GmstV131 { fields, .. } = cmp.outcome else {
            panic!()
        };
        assert_eq!(fields.data, diff);
        assert_eq!(fields.edid, TypedFieldDifference::Same);
    }
    assert!(doc.revision().matches(&rev));
}
