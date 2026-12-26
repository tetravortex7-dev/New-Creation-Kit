mod common;

use std::collections::BTreeSet;

use ck_format::{
    walk_plugin, ErrorCategory, ErrorKind, Limits, SubrecordPolicy, FILE_FLAG_ESL, FILE_FLAG_ESM,
    FILE_FLAG_LOCALIZED,
};
use ck_masters::{
    extract_plugin_metadata_from_bytes, extract_plugin_metadata_from_tes4, parse_master_key,
    parse_plugin_key, resolve_standalone, CatalogCandidate, CatalogLookup, MastNulPolicy,
    MasterErrorKind, MasterPolicy, NameError, NamePolicyVersion, PlanDiagnostic, PluginCatalog,
    PluginExtension, PluginMetadata, PluginSelection, RawMasterName, SourceRevision,
};

use common::{build_tes4_bytes, default_hedr};

#[test]
fn plugin_key_preserves_raw_name_and_uses_full_equality() {
    let k1 = parse_plugin_key(b"Fallout4.esm", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let k2 = parse_plugin_key(b"fallout4.ESM", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let k3 = parse_plugin_key(b"Fallout4.esm", NamePolicyVersion::ExactAsciiV1).unwrap();
    let k4 = parse_plugin_key(b"fallout4.esm", NamePolicyVersion::ExactAsciiV1).unwrap();

    assert_eq!(k1.raw_name(), "Fallout4.esm");
    assert_eq!(k2.raw_name(), "fallout4.ESM");
    assert_eq!(k1, k2);
    assert!(!k1.exact_raw_eq(&k2));
    assert_ne!(k1, k3);
    assert_ne!(k3, k4);
    assert_eq!(k1.extension(), PluginExtension::Esm);
    assert_eq!(
        parse_plugin_key(b"Custom.esu", NamePolicyVersion::AsciiCaseInsensitiveV1)
            .unwrap()
            .extension(),
        PluginExtension::Other
    );

    let mut set = BTreeSet::new();
    for i in 0..200 {
        let name = format!("Plugin_{:04}.esp", i);
        set.insert(
            parse_plugin_key(name.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap(),
        );
    }
    assert_eq!(set.len(), 200);
}

#[test]
fn invalid_encodings_and_malformed_plugin_names_are_rejected() {
    let policy = NamePolicyVersion::AsciiCaseInsensitiveV1;

    assert_eq!(parse_plugin_key(b"", policy), Err(NameError::EmptyName));
    assert_eq!(
        parse_plugin_key(b"NoExtension", policy),
        Err(NameError::MissingExtension)
    );
    assert_eq!(
        parse_plugin_key(b".esm", policy),
        Err(NameError::MissingExtension)
    );
    assert_eq!(
        parse_plugin_key(b"Fallout4.", policy),
        Err(NameError::MissingExtension)
    );
    assert_eq!(
        parse_plugin_key(b"sub/Fallout4.esm", policy),
        Err(NameError::PathSeparator {
            byte: b'/',
            offset: 3
        })
    );
    assert_eq!(
        parse_plugin_key(b"sub\\Fallout4.esm", policy),
        Err(NameError::PathSeparator {
            byte: b'\\',
            offset: 3
        })
    );
    assert_eq!(
        parse_plugin_key(b"C:Fallout4.esm", policy),
        Err(NameError::PathSeparator {
            byte: b':',
            offset: 1
        })
    );
    assert_eq!(
        parse_plugin_key(b"Mod\0.esp", policy),
        Err(NameError::InteriorNul { offset: 3 })
    );
    assert_eq!(
        parse_plugin_key(b"Mod\t.esp", policy),
        Err(NameError::ControlByte {
            byte: b'\t',
            offset: 3
        })
    );
    assert_eq!(
        parse_plugin_key("Möd.esp".as_bytes(), policy),
        Err(NameError::NonAsciiByte {
            byte: 0xC3,
            offset: 1
        })
    );
    assert_eq!(
        parse_plugin_key(b"Bad\xFFName.esp", policy),
        Err(NameError::NonAsciiByte {
            byte: 0xFF,
            offset: 3
        })
    );
}

#[test]
fn raw_master_name_nul_policies_and_interior_nul_checks() {
    let valid = RawMasterName::from_slice(b"Fallout4.esm\0");
    assert!(valid.has_trailing_nul());
    assert!(!valid.has_interior_nul());
    assert_eq!(
        valid.without_single_trailing_nul(),
        Some(&b"Fallout4.esm"[..])
    );

    let (key, missing_nul) = parse_master_key(
        &valid,
        NamePolicyVersion::AsciiCaseInsensitiveV1,
        MastNulPolicy::RequireSingleTrailingNul,
    )
    .unwrap();
    assert_eq!(key.raw_name(), "Fallout4.esm");
    assert!(!missing_nul);

    let no_nul = RawMasterName::from_slice(b"Fallout4.esm");
    assert_eq!(
        parse_master_key(
            &no_nul,
            NamePolicyVersion::AsciiCaseInsensitiveV1,
            MastNulPolicy::RequireSingleTrailingNul,
        ),
        Err(NameError::MissingTrailingNul)
    );
    let (key2, missing_nul2) = parse_master_key(
        &no_nul,
        NamePolicyVersion::AsciiCaseInsensitiveV1,
        MastNulPolicy::AllowOptionalTrailingNul,
    )
    .unwrap();
    assert_eq!(key2.raw_name(), "Fallout4.esm");
    assert!(missing_nul2);

    let extra_after_nul = RawMasterName::from_slice(b"Fallout4.esm\0\0");
    assert!(extra_after_nul.has_interior_nul());
    assert_eq!(
        parse_master_key(
            &extra_after_nul,
            NamePolicyVersion::AsciiCaseInsensitiveV1,
            MastNulPolicy::AllowOptionalTrailingNul,
        ),
        Err(NameError::ExtraBytesAfterNul { nul_offset: 12 })
    );

    let trailing_garbage = RawMasterName::from_slice(b"Fallout4.esm\0junk");
    assert_eq!(
        parse_master_key(
            &trailing_garbage,
            NamePolicyVersion::AsciiCaseInsensitiveV1,
            MastNulPolicy::RequireSingleTrailingNul,
        ),
        Err(NameError::ExtraBytesAfterNul { nul_offset: 12 })
    );
}

#[test]
fn catalog_rejects_duplicate_physical_candidates_and_case_collisions() {
    let meta = PluginMetadata::synthetic(FILE_FLAG_ESM, default_hedr(), &[]);

    let dup_err = PluginCatalog::build(
        vec![
            CatalogCandidate::new(b"Fallout4.esm", meta.clone()).with_revision(SourceRevision(1)),
            CatalogCandidate::new(b"Fallout4.esm", meta.clone()).with_revision(SourceRevision(2)),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap_err();
    assert_eq!(
        dup_err.kind,
        MasterErrorKind::DuplicateCatalogCandidate {
            first_raw: "Fallout4.esm".to_owned(),
            duplicate_raw: "Fallout4.esm".to_owned(),
        }
    );

    for policy in [
        NamePolicyVersion::AsciiCaseInsensitiveV1,
        NamePolicyVersion::ExactAsciiV1,
    ] {
        let case_err = PluginCatalog::build(
            vec![
                CatalogCandidate::new(b"MyMod.esp", meta.clone()),
                CatalogCandidate::new(b"mymod.esp", meta.clone()),
            ],
            policy,
        )
        .unwrap_err();
        assert_eq!(
            case_err.kind,
            MasterErrorKind::CatalogCaseCollision {
                first_raw: "MyMod.esp".to_owned(),
                colliding_raw: "mymod.esp".to_owned(),
            }
        );
    }

    let enc_err = PluginCatalog::build(
        vec![CatalogCandidate::new("Мод.esp".as_bytes(), meta)],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap_err();
    assert!(matches!(
        enc_err.kind,
        MasterErrorKind::InvalidPluginName {
            reason: NameError::NonAsciiByte { .. },
            ..
        }
    ));
}

#[test]
fn exact_vs_case_insensitive_lookup_and_mast_diagnostics() {
    let base_meta = PluginMetadata::synthetic(FILE_FLAG_ESM, default_hedr(), &[]);
    let child_meta = PluginMetadata::synthetic(0, default_hedr(), &[(b"fallout4.ESM\0", Some(42))]);

    let catalog_ci = PluginCatalog::build(
        vec![
            CatalogCandidate::new(b"Fallout4.esm", base_meta.clone()),
            CatalogCandidate::new(b"Child.esp", child_meta.clone()),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    assert!(matches!(
        catalog_ci.lookup_raw(b"FALLOUT4.ESM").unwrap(),
        CatalogLookup::CaseFoldedMatch { catalog_raw, .. } if catalog_raw == "Fallout4.esm"
    ));

    let plan_ci = resolve_standalone(
        &catalog_ci,
        &PluginSelection::from_names(["child.esp"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();
    assert_eq!(plan_ci.ordered_plugins[0].key.raw_name(), "Fallout4.esm");
    assert_eq!(plan_ci.ordered_plugins[1].key.raw_name(), "Child.esp");
    assert_eq!(
        plan_ci.ordered_plugins[1].masters[0].raw_name.raw_bytes(),
        b"fallout4.ESM\0"
    );
    assert!(plan_ci.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::SelectionCaseDifference {
            input_index: 0,
            selected_raw,
            catalog_raw,
        } if selected_raw == "child.esp" && catalog_raw == "Child.esp"
    )));
    assert!(plan_ci.diagnostics.iter().any(|d| matches!(
        d,
        PlanDiagnostic::MastCaseDifference {
            mast_index: 0,
            mast_raw,
            catalog_raw,
            ..
        } if mast_raw == "fallout4.ESM" && catalog_raw == "Fallout4.esm"
    )));

    let catalog_exact = PluginCatalog::build(
        vec![
            CatalogCandidate::new(b"Fallout4.esm", base_meta),
            CatalogCandidate::new(b"Child.esp", child_meta),
        ],
        NamePolicyVersion::ExactAsciiV1,
    )
    .unwrap();
    let exact_policy =
        MasterPolicy::fallout4_default().with_name_policy(NamePolicyVersion::ExactAsciiV1);

    let sel_err = resolve_standalone(
        &catalog_exact,
        &PluginSelection::from_names(["child.esp"]),
        &exact_policy,
    )
    .unwrap_err();
    assert_eq!(
        sel_err.kind,
        MasterErrorKind::SelectedCaseMismatch {
            raw_name: "child.esp".to_owned(),
            catalog_raw: "Child.esp".to_owned(),
        }
    );

    let mast_err = resolve_standalone(
        &catalog_exact,
        &PluginSelection::from_names(["Child.esp"]),
        &exact_policy,
    )
    .unwrap_err();
    assert!(matches!(
        mast_err.kind,
        MasterErrorKind::MasterCaseMismatch {
            mast_index: 0,
            ref master_raw,
            ref catalog_raw,
            ..
        } if master_raw == "fallout4.ESM" && catalog_raw == "Fallout4.esm"
    ));
    assert_eq!(mast_err.dependency_path.len(), 1);
    assert_eq!(mast_err.dependency_path[0].raw_name(), "Child.esp");
}

#[test]
fn header_only_extraction_matches_ck_format_and_preserves_raw_mast_sequence() {
    let custom_flags = FILE_FLAG_ESM | FILE_FLAG_ESL | FILE_FLAG_LOCALIZED | 0x8000_0000;
    let bytes = build_tes4_bytes(
        custom_flags,
        default_hedr(),
        &[
            (b"Zeta.esm\0", Some(111)),
            (b"Alpha.esm\0", None),
            (b"Zeta.esm\0", Some(222)),
        ],
        &[(*b"CNAM", b"Author\0")],
        &[],
    );

    let meta_direct =
        extract_plugin_metadata_from_bytes(&bytes, Limits::load_lab_default()).unwrap();
    let summary = walk_plugin(
        &bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        |_| Ok(()),
    )
    .unwrap();
    let meta_from_tes4 = extract_plugin_metadata_from_tes4(&summary.tes4, &bytes, 0).unwrap();

    assert_eq!(meta_direct, meta_from_tes4);
    assert_eq!(meta_direct.flags.raw, custom_flags);
    assert!(meta_direct.flags.is_esm());
    assert!(meta_direct.flags.is_esl());
    assert!(meta_direct.flags.is_localized());
    assert!(meta_direct.flags.is_hybrid_esm_esl());
    assert_eq!(meta_direct.flags.unknown_bits(), 0x8000_0000);
    assert_eq!(meta_direct.masters.len(), 3);
    assert_eq!(meta_direct.masters[0].mast_index, 0);
    assert_eq!(meta_direct.masters[0].raw_name.raw_bytes(), b"Zeta.esm\0");
    assert_eq!(meta_direct.masters[0].data.unwrap().value, 111);
    assert_eq!(meta_direct.masters[1].mast_index, 1);
    assert_eq!(meta_direct.masters[1].raw_name.raw_bytes(), b"Alpha.esm\0");
    assert!(meta_direct.masters[1].data.is_none());
    assert_eq!(meta_direct.masters[2].mast_index, 2);
    assert_eq!(meta_direct.masters[2].raw_name.raw_bytes(), b"Zeta.esm\0");
    assert_eq!(meta_direct.masters[2].data.unwrap().value, 222);

    let bytes_with_unscanned_tail = build_tes4_bytes(
        FILE_FLAG_ESM,
        default_hedr(),
        &[(b"Fallout4.esm\0", Some(0))],
        &[],
        b"GARBAGE_TRAILING_NOT_A_VALID_RECORD",
    );
    let tail_meta =
        extract_plugin_metadata_from_bytes(&bytes_with_unscanned_tail, Limits::load_lab_default())
            .unwrap();
    assert_eq!(tail_meta.masters.len(), 1);

    let tight_limits = Limits {
        max_single_record_bytes: 18,
        ..Limits::load_lab_default()
    };
    let limit_err = extract_plugin_metadata_from_bytes(&bytes, tight_limits).unwrap_err();
    assert_eq!(limit_err.category, ErrorCategory::LimitExceeded);
    assert_eq!(limit_err.kind, ErrorKind::OversizedRecord);

    let zero_records = Limits {
        max_total_records: 0,
        ..Limits::load_lab_default()
    };
    let zero_err = extract_plugin_metadata_from_bytes(&bytes, zero_records).unwrap_err();
    assert_eq!(zero_err.kind, ErrorKind::RecordCountExceeded);

    let compressed_bytes = build_tes4_bytes(
        ck_format::RECORD_FLAG_COMPRESSED,
        default_hedr(),
        &[],
        &[],
        &[],
    );
    let comp_err =
        extract_plugin_metadata_from_bytes(&compressed_bytes, Limits::load_lab_default())
            .unwrap_err();
    assert_eq!(comp_err.kind, ErrorKind::CompressedTes4Header);

    let mut wrong_tag = build_tes4_bytes(0, default_hedr(), &[], &[], &[]);
    wrong_tag[0..4].copy_from_slice(b"GRUP");
    let tag_err =
        extract_plugin_metadata_from_bytes(&wrong_tag, Limits::load_lab_default()).unwrap_err();
    assert_eq!(tag_err.kind, ErrorKind::InvalidTes4Header);

    let truncated = &bytes[..bytes.len() - 1];
    let trunc_err =
        extract_plugin_metadata_from_bytes(truncated, Limits::load_lab_default()).unwrap_err();
    assert_eq!(trunc_err.kind, ErrorKind::TruncatedPayload);
}

#[test]
fn lookup_key_rejects_mismatched_policy_even_for_identical_raw_name() {
    let meta = PluginMetadata::synthetic(FILE_FLAG_ESM, default_hedr(), &[]);
    let catalog_ci = PluginCatalog::build(
        vec![CatalogCandidate::new(b"Fallout4.esm", meta.clone())],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let catalog_exact = PluginCatalog::build(
        vec![CatalogCandidate::new(b"Fallout4.esm", meta)],
        NamePolicyVersion::ExactAsciiV1,
    )
    .unwrap();

    let key_ci_same =
        parse_plugin_key(b"Fallout4.esm", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let key_ci_lower =
        parse_plugin_key(b"fallout4.esm", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let key_exact_same =
        parse_plugin_key(b"Fallout4.esm", NamePolicyVersion::ExactAsciiV1).unwrap();
    let key_exact_lower =
        parse_plugin_key(b"fallout4.esm", NamePolicyVersion::ExactAsciiV1).unwrap();
    let key_exact_missing =
        parse_plugin_key(b"Missing.esm", NamePolicyVersion::ExactAsciiV1).unwrap();

    assert_ne!(key_ci_same, key_exact_same);

    let err_ci_with_exact = catalog_ci.lookup_key(&key_exact_same).unwrap_err();
    assert_eq!(
        err_ci_with_exact.kind,
        MasterErrorKind::PolicyMismatch {
            catalog_policy: NamePolicyVersion::AsciiCaseInsensitiveV1,
            requested_policy: NamePolicyVersion::ExactAsciiV1,
        }
    );

    let err_exact_with_ci_same = catalog_exact.lookup_key(&key_ci_same).unwrap_err();
    assert_eq!(
        err_exact_with_ci_same.kind,
        MasterErrorKind::PolicyMismatch {
            catalog_policy: NamePolicyVersion::ExactAsciiV1,
            requested_policy: NamePolicyVersion::AsciiCaseInsensitiveV1,
        }
    );

    let err_exact_with_ci_lower = catalog_exact.lookup_key(&key_ci_lower).unwrap_err();
    assert_eq!(
        err_exact_with_ci_lower.kind,
        MasterErrorKind::PolicyMismatch {
            catalog_policy: NamePolicyVersion::ExactAsciiV1,
            requested_policy: NamePolicyVersion::AsciiCaseInsensitiveV1,
        }
    );

    assert!(matches!(
        catalog_ci.lookup_key(&key_ci_same).unwrap(),
        CatalogLookup::ExactMatch(_)
    ));
    assert!(matches!(
        catalog_ci.lookup_key(&key_ci_lower).unwrap(),
        CatalogLookup::CaseFoldedMatch { catalog_raw, .. } if catalog_raw == "Fallout4.esm"
    ));
    assert!(matches!(
        catalog_exact.lookup_key(&key_exact_same).unwrap(),
        CatalogLookup::ExactMatch(_)
    ));
    assert!(matches!(
        catalog_exact.lookup_key(&key_exact_lower).unwrap(),
        CatalogLookup::CaseMismatch { catalog_raw } if catalog_raw == "Fallout4.esm"
    ));
    assert_eq!(
        catalog_exact.lookup_key(&key_exact_missing).unwrap(),
        CatalogLookup::NotFound
    );
}
