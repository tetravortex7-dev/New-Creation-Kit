mod common;

use std::fs;

use ck_format::Limits;
use ck_io::{
    FileSource, ImmutabilityGuarantee, MemorySource, ShareMode, SourceError, SourceGeneration,
    StaleReason, UnprovenReason,
};
use ck_masters::{
    extract_plugin_metadata_from_bytes, resolve_standalone, CatalogCandidate, MasterPolicy,
    NamePolicyVersion, PluginCatalog, PluginSelection, SelectionEntry, SourceRevision,
};
use ck_resources::{
    AmbiguityReason, ArchiveId, ArchiveTieOrder, Ba2Archive, Ba2SupportPolicy, ConfigVersion,
    InvalidationReason, LanguageScope, LanguageTag, PathPolicyVersion, PolicyProvenance,
    PrecedencePolicy, ReadOptions, ResourceCatalog, ResourceDomain, ResourceErrorKind,
    ResourceLimits, ResourceLookupOutcome, ResourceOperation, ResourcePath, ResourceRequest,
    StandalonePrecedencePolicy, StandaloneSourceOrder, TexturePolicy,
};
use common::{build_minimal_tes4, build_synthetic_ba2, SyntheticBa2Entry, TempTestDir};

fn en_lang() -> LanguageTag {
    LanguageTag::parse("en").expect("valid language")
}

fn path_ci(raw: &str) -> ResourcePath {
    ResourcePath::parse(raw, PathPolicyVersion::AsciiCaseInsensitiveBackslashV1)
        .expect("valid path")
}

fn open_mem_ba2(
    name: &str,
    gen: u64,
    policy: PathPolicyVersion,
    entries: &[SyntheticBa2Entry<'_>],
) -> Ba2Archive {
    let raw = build_synthetic_ba2(1, *b"GNRL", entries);
    Ba2Archive::open(
        name,
        Box::new(MemorySource::from_vec(raw, SourceGeneration::new(gen))),
        policy,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open synthetic ba2")
}

#[test]
fn reorder_archives_is_strictly_atomic_on_invalid_or_duplicate_permutations() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let a1 = catalog.attach_archive(
        open_mem_ba2(
            "One - Main.ba2",
            1,
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            &[],
        ),
        LanguageScope::Any,
        None,
    );
    let a2 = catalog.attach_archive(
        open_mem_ba2(
            "Two - Main.ba2",
            2,
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            &[],
        ),
        LanguageScope::Any,
        None,
    );
    let a3 = catalog.attach_archive(
        open_mem_ba2(
            "Three - Main.ba2",
            3,
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            &[],
        ),
        LanguageScope::Any,
        None,
    );

    let stamp_before = catalog.current_stamp();
    let expected_names = vec!["One - Main.ba2", "Two - Main.ba2", "Three - Main.ba2"];

    let dup_err = catalog
        .reorder_archives(&[a3, a1, a3])
        .expect_err("duplicate id in permutation must fail");
    assert_eq!(dup_err.kind, ResourceErrorKind::SourceNotFoundInCatalog);
    assert_eq!(catalog.attached_archive_names(), expected_names);
    assert_eq!(catalog.current_stamp(), stamp_before);

    let unknown_err = catalog
        .reorder_archives(&[a2, ArchiveId(9999), a1])
        .expect_err("unknown id partway through permutation must fail");
    assert_eq!(unknown_err.kind, ResourceErrorKind::SourceNotFoundInCatalog);
    assert_eq!(catalog.attached_archive_names(), expected_names);
    assert_eq!(catalog.current_stamp(), stamp_before);

    let short_err = catalog
        .reorder_archives(&[a2, a1])
        .expect_err("short permutation must fail");
    assert_eq!(short_err.kind, ResourceErrorKind::SourceNotFoundInCatalog);
    assert_eq!(catalog.attached_archive_names(), expected_names);
    assert_eq!(catalog.current_stamp(), stamp_before);

    catalog
        .reorder_archives(&[a3, a1, a2])
        .expect("valid permutation succeeds");
    assert_eq!(
        catalog.attached_archive_names(),
        vec!["Three - Main.ba2", "One - Main.ba2", "Two - Main.ba2"]
    );
    assert!(matches!(
        catalog.validate_stamp(&stamp_before),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::ArchiveListChanged { .. }
            }
        )
    ));
}

#[test]
fn lookup_stamps_and_results_are_isolated_per_catalog_instance() {
    let mut cat_a = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let mut cat_b = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    assert_ne!(cat_a.instance_id(), cat_b.instance_id());

    cat_a.register_loose_source(
        path_ci("Meshes\\Same.nif"),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"CATALOG-A".to_vec(),
            SourceGeneration::new(1),
        )),
    );
    cat_b.register_loose_source(
        path_ci("Meshes\\Same.nif"),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"CATALOG-B".to_vec(),
            SourceGeneration::new(1),
        )),
    );

    let hit_req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::ReadPayload,
        path_ci("Meshes\\Same.nif"),
        en_lang(),
    );
    let miss_req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::Exists,
        path_ci("Meshes\\None.nif"),
        en_lang(),
    );

    let res_a = match cat_a.resolve(&hit_req).expect("resolve A") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found in A, got {:?}", other),
    };
    let miss_a = match cat_a.resolve(&miss_req).expect("miss A") {
        ResourceLookupOutcome::NotFound(a) => a,
        other => panic!("expected NotFound in A, got {:?}", other),
    };

    assert!(matches!(
        cat_b.validate_stamp(&res_a.stamp),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::CatalogInstanceMismatch { .. }
            }
        )
    ));
    assert!(matches!(
        cat_b.verify_resolution(&res_a, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::CatalogInstanceMismatch { .. }
            }
        )
    ));
    assert!(matches!(
        cat_b.verify_negative_lookup(&miss_a),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::CatalogInstanceMismatch { .. }
            }
        )
    ));
    assert!(matches!(
        cat_b.read_resolved(
            &res_a,
            ReadOptions {
                strict_publication: false,
                verify_stamp: false,
            },
            None,
        ),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::CatalogInstanceMismatch { .. }
            }
        )
    ));
}

#[test]
fn open_loose_root_invalidates_stale_archive_winner_and_preserves_ambiguity() {
    let dir1 = TempTestDir::new("open_loose_root_1");
    let dir2 = TempTestDir::new("open_loose_root_2");

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    catalog.add_loose_directory_root(
        dir1.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );
    catalog.attach_archive(
        open_mem_ba2(
            "Base - Main.ba2",
            1,
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            &[SyntheticBa2Entry {
                path: "Meshes\\Item.nif",
                payload: b"ARCHIVE-ITEM",
                compress: false,
            }],
        ),
        LanguageScope::Any,
        None,
    );

    let req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::ReadPayload,
        path_ci("Meshes\\Item.nif"),
        en_lang(),
    );
    let initial_archive_res = match catalog.resolve(&req).expect("resolve initial archive") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found archive, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&initial_archive_res, ReadOptions::default(), None)
            .expect("read archive before loose appears"),
        b"ARCHIVE-ITEM"
    );

    dir1.write_file("Meshes\\Item.nif", b"LOOSE-APPEARED");

    assert!(matches!(
        catalog.verify_resolution(&initial_archive_res, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::OpenLooseRootWinnerChanged
            }
        )
    ));
    assert!(matches!(
        catalog.read_resolved(&initial_archive_res, ReadOptions::default(), None),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::OpenLooseRootWinnerChanged
            }
        )
    ));
    assert!(matches!(
        catalog.read_resolved(
            &initial_archive_res,
            ReadOptions {
                strict_publication: false,
                verify_stamp: false,
            },
            None,
        ),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::OpenLooseRootWinnerChanged
            }
        )
    ));
    match catalog
        .resolve(&req)
        .expect("re-resolve after loose appears")
    {
        ResourceLookupOutcome::Ambiguous(amb) => {
            assert_eq!(amb.reason, AmbiguityReason::UnknownNativeCkPrecedence);
            assert_eq!(amb.candidates.len(), 2);
        }
        other => panic!(
            "expected Ambiguous after external loose file appeared, got {:?}",
            other
        ),
    }

    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "loose-over-ba2",
            1,
            StandaloneSourceOrder::LooseBeforeArchives,
            ArchiveTieOrder::FirstAttachedWins,
        ),
    ));
    let loose_win = match catalog
        .resolve(&req)
        .expect("loose wins under standalone policy")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found loose, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&loose_win, ReadOptions::default(), None)
            .expect("read loose winner"),
        b"LOOSE-APPEARED"
    );

    catalog.add_loose_directory_root(
        dir2.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );
    let loose_win_v2 = match catalog
        .resolve(&req)
        .expect("resolve with empty second root")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found loose with empty root2, got {:?}", other),
    };

    dir2.write_file("Meshes\\Item.nif", b"SECOND-LOOSE-ROOT");
    assert!(matches!(
        catalog.verify_resolution(&loose_win_v2, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::OpenLooseRootWinnerChanged
            }
        )
    ));
    match catalog
        .resolve(&req)
        .expect("re-resolve with two loose files")
    {
        ResourceLookupOutcome::Ambiguous(amb) => {
            assert_eq!(amb.reason, AmbiguityReason::MultipleLooseCandidates);
            assert_eq!(amb.candidates.len(), 3);
        }
        other => panic!("expected MultipleLooseCandidates, got {:?}", other),
    }
}

#[test]
fn apply_load_order_plan_invalidates_stamp_when_plugin_source_revision_changes() {
    let fmt_limits = Limits::default();
    let f4_meta =
        extract_plugin_metadata_from_bytes(&build_minimal_tes4(&[], 0x0000_0001), fmt_limits)
            .expect("f4 meta");
    let mod_meta = extract_plugin_metadata_from_bytes(
        &build_minimal_tes4(&["Fallout4.esm"], 0x0000_0000),
        fmt_limits,
    )
    .expect("mod meta");

    let build_plan = |mod_rev: SourceRevision| {
        let pcat = PluginCatalog::build(
            vec![
                CatalogCandidate::new(b"Fallout4.esm".to_vec(), f4_meta.clone())
                    .with_revision(SourceRevision(1)),
                CatalogCandidate::new(b"ModA.esp".to_vec(), mod_meta.clone())
                    .with_revision(mod_rev),
            ],
            NamePolicyVersion::AsciiCaseInsensitiveV1,
        )
        .expect("build plugin catalog");
        resolve_standalone(
            &pcat,
            &PluginSelection::new(vec![
                SelectionEntry::selected(b"Fallout4.esm".to_vec()),
                SelectionEntry::active(b"ModA.esp".to_vec()),
            ]),
            &MasterPolicy::fallout4_default(),
        )
        .expect("resolve plan")
    };

    let plan_rev1 = build_plan(SourceRevision(10));
    let plan_rev2 = build_plan(SourceRevision(11));

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    catalog.apply_load_order_plan(&plan_rev1);
    let stamp_rev1 = catalog.current_stamp();

    catalog.apply_load_order_plan(&plan_rev1);
    catalog
        .validate_stamp(&stamp_rev1)
        .expect("identical plan and revisions keep stamp valid");

    catalog.apply_load_order_plan(&plan_rev2);
    assert!(matches!(
        catalog.validate_stamp(&stamp_rev1),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::PluginOrderChanged { .. }
            }
        )
    ));
}

#[test]
fn unknown_mutation_invalidates_mutable_shared_ba2_index_until_reattached() {
    let dir = TempTestDir::new("mutable_ba2_invalidation");
    let ba2_bytes = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "Scripts\\Mutable.pex",
            payload: b"MUTABLE-V1",
            compress: false,
        }],
    );
    let ba2_path = dir.write_file("Mutable - Main.ba2", &ba2_bytes);

    let shared_src =
        FileSource::open_with_share_mode(&ba2_path, ShareMode::SharedAll, SourceGeneration::new(1))
            .expect("open SharedAll ba2");
    let shared_arch = Ba2Archive::open(
        "Mutable - Main.ba2",
        Box::new(shared_src),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open SharedAll archive");

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let old_id = catalog.attach_archive(shared_arch, LanguageScope::Any, None);
    let req = ResourceRequest::new(
        ResourceDomain::Scripts,
        ResourceOperation::ReadPayload,
        path_ci("Scripts\\Mutable.pex"),
        en_lang(),
    );

    assert!(matches!(
        catalog
            .resolve(&req)
            .expect("resolve before unknown mutation"),
        ResourceLookupOutcome::Found(_)
    ));

    catalog.invalidate_unknown_mutation();

    let err_after = catalog
        .resolve(&req)
        .expect_err("SharedAll BA2 index must be invalidated until re-attached");
    assert_eq!(
        err_after.kind,
        ResourceErrorKind::ArchiveIndexInvalidated {
            archive_name: "Mutable - Main.ba2".to_string(),
        }
    );

    let removed = catalog.detach_invalidated_archives();
    assert_eq!(removed, vec![old_id]);

    let fresh_src =
        FileSource::open_autonomous(&ba2_path, SourceGeneration::new(2)).expect("open autonomous");
    let fresh_arch = Ba2Archive::open(
        "Mutable - Main.ba2",
        Box::new(fresh_src),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open fresh archive");
    catalog.attach_archive(fresh_arch, LanguageScope::Any, None);

    let res = match catalog.resolve(&req).expect("resolve after re-attach") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found after re-attach, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(
                &res,
                ReadOptions {
                    strict_publication: true,
                    verify_stamp: true,
                },
                None,
            )
            .expect("read re-attached autonomous archive"),
        b"MUTABLE-V1"
    );
}

#[test]
fn dependent_non_matching_mutable_archive_change_invalidates_prior_winner() {
    let dir = TempTestDir::new("dependent_non_matching_ba2");
    let non_matching_bytes = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "Scripts\\Unrelated.pex",
            payload: b"UNRELATED-DATA",
            compress: false,
        }],
    );
    let non_matching_path = dir.write_file("Other - Main.ba2", &non_matching_bytes);

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    catalog.attach_archive(
        open_mem_ba2(
            "Winner - Main.ba2",
            1,
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            &[SyntheticBa2Entry {
                path: "Meshes\\Target.nif",
                payload: b"TARGET-BYTES",
                compress: false,
            }],
        ),
        LanguageScope::Any,
        None,
    );
    let shared_other = FileSource::open_with_share_mode(
        &non_matching_path,
        ShareMode::SharedAll,
        SourceGeneration::new(2),
    )
    .expect("open SharedAll non-matching ba2");
    let other_ba2 = Ba2Archive::open(
        "Other - Main.ba2",
        Box::new(shared_other),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open non-matching archive");
    catalog.attach_archive(other_ba2, LanguageScope::Any, None);

    let req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::ReadPayload,
        path_ci("Meshes\\Target.nif"),
        en_lang(),
    );
    let winner = match catalog.resolve(&req).expect("resolve winner") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found winner, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&winner, ReadOptions::default(), None)
            .expect("read winner before non-matching archive mutates"),
        b"TARGET-BYTES"
    );

    catalog.set_config_version(ConfigVersion::new(2));
    assert_eq!(
        catalog
            .read_resolved(
                &winner,
                ReadOptions {
                    strict_publication: false,
                    verify_stamp: false,
                },
                None,
            )
            .expect("verify_stamp=false allows read when only config version changed"),
        b"TARGET-BYTES"
    );

    {
        let f = fs::OpenOptions::new()
            .write(true)
            .open(&non_matching_path)
            .expect("open non-matching archive for truncate");
        f.set_len(16).expect("truncate non-matching archive");
    }

    assert!(matches!(
        catalog.read_resolved(
            &winner,
            ReadOptions {
                strict_publication: false,
                verify_stamp: false,
            },
            None,
        ),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::SourceIo(SourceError::StaleSource {
                reason: StaleReason::Truncated { .. },
                ..
            })
        )
    ));

    let fresh_cat_stamp = catalog.current_stamp();
    let mut winner_current_stamp = winner;
    winner_current_stamp.stamp = fresh_cat_stamp;
    assert!(matches!(
        catalog.verify_resolution(&winner_current_stamp, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::SourceIo(SourceError::StaleSource {
                reason: StaleReason::Truncated { .. },
                ..
            })
        )
    ));
}

#[test]
fn provenance_immutability_and_uncontested_status_are_verified_against_live_catalog() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    catalog.register_loose_source(
        path_ci("Meshes\\Check.nif"),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"LOOSE-CHECK".to_vec(),
            SourceGeneration::new(1),
        )),
    );

    let req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::ReadPayload,
        path_ci("Meshes\\Check.nif"),
        en_lang(),
    );
    let uncontested = match catalog.resolve(&req).expect("resolve single loose") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert_eq!(
        uncontested.policy_provenance,
        PolicyProvenance::SingleCandidateUncontested
    );

    let mut bad_immut = uncontested.clone();
    bad_immut.range.immutability = ImmutabilityGuarantee::MetadataOnlyUnproven {
        reason: UnprovenReason::HandleReleased,
    };
    assert_eq!(
        catalog
            .verify_resolution(&bad_immut, false)
            .expect_err("immutability mismatch must fail verify_resolution")
            .kind,
        ResourceErrorKind::RangeMismatch
    );
    assert_eq!(
        catalog
            .read_resolved(&bad_immut, ReadOptions::default(), None)
            .expect_err("immutability mismatch must fail read_resolved")
            .kind,
        ResourceErrorKind::RangeMismatch
    );

    catalog.attach_archive(
        open_mem_ba2(
            "Second - Main.ba2",
            2,
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            &[SyntheticBa2Entry {
                path: "Meshes\\Check.nif",
                payload: b"ARCHIVE-CHECK",
                compress: false,
            }],
        ),
        LanguageScope::Any,
        None,
    );
    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "loose-first",
            1,
            StandaloneSourceOrder::LooseBeforeArchives,
            ArchiveTieOrder::FirstAttachedWins,
        ),
    ));

    let mut stale_uncontested = uncontested;
    stale_uncontested.stamp = catalog.current_stamp();
    assert_eq!(
        catalog
            .verify_resolution(&stale_uncontested, false)
            .expect_err("SingleCandidateUncontested must fail when catalog now has 2 candidates")
            .kind,
        ResourceErrorKind::ProvenanceMismatch
    );
    assert_eq!(
        catalog
            .read_resolved(
                &stale_uncontested,
                ReadOptions {
                    strict_publication: false,
                    verify_stamp: false,
                },
                None,
            )
            .expect_err("read_resolved must reject unconfirmed SingleCandidateUncontested")
            .kind,
        ResourceErrorKind::ProvenanceMismatch
    );
}
