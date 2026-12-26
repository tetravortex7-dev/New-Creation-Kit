mod common;

use ck_io::{MemorySource, SourceGeneration};
use ck_resources::{
    read_explicit_stream, resolve_explicit_stream, AmbiguityReason, ArchiveTieOrder, Ba2Archive,
    Ba2SupportPolicy, Ba2VerificationStatus, Ba2Version, ConfigVersion, ExplicitStreamId,
    LanguageScope, LanguageTag, PathPolicyVersion, PolicyProvenance, PrecedencePolicy, ReadOptions,
    ResourceCatalog, ResourceDomain, ResourceErrorKind, ResourceLimits, ResourceLookupOutcome,
    ResourceOperation, ResourceOrigin, ResourcePath, ResourceRequest, StandalonePrecedencePolicy,
    StandaloneSourceOrder, TexturePolicy,
};
use common::{build_synthetic_ba2, SyntheticBa2Entry};

fn en_lang() -> LanguageTag {
    LanguageTag::parse("en").expect("valid language tag")
}

fn req(path: &str) -> ResourceRequest {
    ResourceRequest::new(
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        ResourcePath::parse(path, PathPolicyVersion::AsciiCaseInsensitiveBackslashV1)
            .expect("valid path"),
        en_lang(),
    )
}

fn open_mem_ba2(name: &str, gen: u64, entries: &[SyntheticBa2Entry<'_>]) -> Ba2Archive {
    let raw = build_synthetic_ba2(1, *b"GNRL", entries);
    let src = Box::new(MemorySource::from_vec(raw, SourceGeneration::new(gen)));
    Ba2Archive::open(
        name,
        src,
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open synthetic ba2")
}

#[test]
fn explicit_stream_direct_resolve_and_bounded_subrange_read() {
    let payload = b"HEADER--TARGET-BYTES--TAIL".to_vec();
    let source = MemorySource::from_vec(payload, SourceGeneration::new(10));
    let catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let path = ResourcePath::parse(
        "Strings/Example_en.STRINGS",
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
    )
    .expect("valid path");

    let resolved = resolve_explicit_stream(
        ExplicitStreamId(42),
        "explicit-test-stream",
        &source,
        path,
        ResourceDomain::Strings,
        ResourceOperation::ReadPayload,
        Some((8, 12)),
        catalog.current_stamp(),
        true,
    )
    .expect("resolve explicit stream");

    assert_eq!(
        resolved.policy_provenance,
        PolicyProvenance::ExplicitStreamDirect
    );
    assert_eq!(resolved.range.offset, 8);
    assert_eq!(resolved.range.stored_len, 12);
    assert_eq!(resolved.range.logical_len, 12);

    let bytes = read_explicit_stream(
        &source,
        &resolved.range,
        &ResourceLimits::default(),
        None,
        true,
    )
    .expect("read explicit subrange");
    assert_eq!(bytes, b"TARGET-BYTES");

    let other_source = MemorySource::from_vec(b"other".to_vec(), SourceGeneration::new(10));
    let mismatch = read_explicit_stream(
        &other_source,
        &resolved.range,
        &ResourceLimits::default(),
        None,
        false,
    )
    .expect_err("different source instance must fail range verification");
    assert_eq!(mismatch.kind, ResourceErrorKind::RangeMismatch);
}

#[test]
fn same_path_distinct_bytes_in_loose_and_two_ba2_unknown_policy_is_ambiguous() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let loose_path = ResourcePath::parse(
        "Meshes\\Weapons\\Conflict.nif",
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
    )
    .expect("valid path");
    catalog.register_loose_source(
        loose_path,
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"LOOSE-BYTES-ALPHA".to_vec(),
            SourceGeneration::new(1),
        )),
    );

    let ba2_first = open_mem_ba2(
        "ZZZ_FirstAttached - Main.ba2",
        2,
        &[SyntheticBa2Entry {
            path: "meshes/weapons/conflict.nif",
            payload: b"BA2-ONE-BYTES",
            compress: false,
        }],
    );
    let ba2_second = open_mem_ba2(
        "AAA_SecondAttached - Main.ba2",
        3,
        &[SyntheticBa2Entry {
            path: "MESHES\\WEAPONS\\CONFLICT.NIF",
            payload: b"BA2-TWO-COMPRESSED-BYTES",
            compress: true,
        }],
    );

    catalog.attach_archive(ba2_first, LanguageScope::Any, None);
    catalog.attach_archive(ba2_second, LanguageScope::Any, None);

    let outcome = catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve conflict");
    match outcome {
        ResourceLookupOutcome::Ambiguous(amb) => {
            assert_eq!(amb.reason, AmbiguityReason::UnknownNativeCkPrecedence);
            assert_eq!(amb.candidates.len(), 3);
            assert!(amb.candidates[0].origin.is_loose());
            assert_eq!(amb.candidates[1].origin.archive_attach_index(), Some(0));
            assert_eq!(amb.candidates[2].origin.archive_attach_index(), Some(1));
        }
        other => panic!(
            "expected Ambiguous under UnknownNativeCkOrder, got {:?}",
            other
        ),
    }
}

#[test]
fn standalone_non_ck_policies_resolve_explicitly_and_never_by_archive_name() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let path = ResourcePath::parse(
        "meshes\\weapons\\conflict.nif",
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
    )
    .expect("valid path");
    let loose_id = catalog.register_loose_source(
        path,
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"LOOSE-PAYLOAD".to_vec(),
            SourceGeneration::new(1),
        )),
    );

    let ba2_zzz = open_mem_ba2(
        "ZZZ_Mod - Main.ba2",
        2,
        &[SyntheticBa2Entry {
            path: "meshes\\weapons\\conflict.nif",
            payload: b"BA2-ZZZ-FIRST-ATTACHED",
            compress: false,
        }],
    );
    let ba2_aaa = open_mem_ba2(
        "AAA_Mod - Main.ba2",
        3,
        &[SyntheticBa2Entry {
            path: "meshes\\weapons\\conflict.nif",
            payload: b"BA2-AAA-SECOND-ATTACHED",
            compress: true,
        }],
    );

    let id_zzz = catalog.attach_archive(ba2_zzz, LanguageScope::Any, None);
    let id_aaa = catalog.attach_archive(ba2_aaa, LanguageScope::Any, None);

    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "standalone-loose-first",
            1,
            StandaloneSourceOrder::LooseBeforeArchives,
            ArchiveTieOrder::FirstAttachedWins,
        ),
    ));

    let res_loose = match catalog
        .resolve(&req("meshes/weapons/conflict.nif"))
        .expect("resolve loose first")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert!(matches!(
        res_loose.policy_provenance,
        PolicyProvenance::StandaloneNonCk {
            source_order: StandaloneSourceOrder::LooseBeforeArchives,
            ..
        }
    ));
    assert_eq!(res_loose.candidate_count, 3);
    assert_eq!(
        catalog
            .read_resolved(&res_loose, ReadOptions::default(), None)
            .expect("read loose"),
        b"LOOSE-PAYLOAD"
    );

    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "standalone-archives-first",
            1,
            StandaloneSourceOrder::ArchivesBeforeLoose,
            ArchiveTieOrder::FirstAttachedWins,
        ),
    ));

    let res_first_ba2 = match catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve first attached archive")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    match &res_first_ba2.origin {
        ResourceOrigin::ArchiveEntry {
            archive_name,
            attach_index,
            version,
            verification_status,
            ..
        } => {
            assert_eq!(archive_name, "ZZZ_Mod - Main.ba2");
            assert_eq!(*attach_index, 0);
            assert_eq!(*version, Ba2Version::V1);
            assert_eq!(
                *verification_status,
                Ba2VerificationStatus::UnverifiedAgainstRealLocalSamples
            );
        }
        other => panic!("expected ArchiveEntry, got {:?}", other),
    }
    assert_eq!(
        catalog
            .read_resolved(&res_first_ba2, ReadOptions::default(), None)
            .expect("read first ba2"),
        b"BA2-ZZZ-FIRST-ATTACHED"
    );

    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "standalone-archives-last",
            1,
            StandaloneSourceOrder::ArchivesBeforeLoose,
            ArchiveTieOrder::LastAttachedWins,
        ),
    ));

    let res_last_ba2 = match catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve last attached archive")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&res_last_ba2, ReadOptions::default(), None)
            .expect("read last ba2"),
        b"BA2-AAA-SECOND-ATTACHED"
    );

    catalog
        .reorder_archives(&[id_aaa, id_zzz])
        .expect("reorder attached archives");
    assert_eq!(
        catalog.attached_archive_names(),
        vec!["AAA_Mod - Main.ba2", "ZZZ_Mod - Main.ba2"]
    );

    let res_after_reorder = match catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve after reorder")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&res_after_reorder, ReadOptions::default(), None)
            .expect("read after reorder"),
        b"BA2-ZZZ-FIRST-ATTACHED"
    );

    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "require-single-kind",
            1,
            StandaloneSourceOrder::RequireSingleSourceKind,
            ArchiveTieOrder::FirstAttachedWins,
        ),
    ));
    match catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve mixed kind")
    {
        ResourceLookupOutcome::Ambiguous(amb) => {
            assert_eq!(amb.reason, AmbiguityReason::UnrankedSourceKinds);
        }
        other => panic!("expected UnrankedSourceKinds ambiguity, got {:?}", other),
    }

    assert!(catalog.remove_loose_source(loose_id));
    let res_archives_only = match catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve archives only")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found after removing loose, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&res_archives_only, ReadOptions::default(), None)
            .expect("read winner after removing loose"),
        b"BA2-AAA-SECOND-ATTACHED"
    );

    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "ambiguous-multi-archive",
            1,
            StandaloneSourceOrder::ArchivesBeforeLoose,
            ArchiveTieOrder::AmbiguousOnMultipleArchives,
        ),
    ));
    match catalog
        .resolve(&req("meshes\\weapons\\conflict.nif"))
        .expect("resolve multi archive ambiguous")
    {
        ResourceLookupOutcome::Ambiguous(amb) => {
            assert_eq!(amb.reason, AmbiguityReason::MultipleArchivesNotRanked);
            assert_eq!(amb.candidates.len(), 2);
        }
        other => panic!("expected MultipleArchivesNotRanked, got {:?}", other),
    }
}

#[test]
fn single_candidate_succeeds_even_under_unknown_native_ck_policy() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let ba2 = open_mem_ba2(
        "Solo - Main.ba2",
        1,
        &[SyntheticBa2Entry {
            path: "Scripts\\Solo.pex",
            payload: b"SOLO-SCRIPT",
            compress: true,
        }],
    );
    catalog.attach_archive(ba2, LanguageScope::Any, None);

    let res = match catalog
        .resolve(&req("scripts/solo.pex"))
        .expect("resolve solo")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found for single candidate, got {:?}", other),
    };
    assert_eq!(
        res.policy_provenance,
        PolicyProvenance::SingleCandidateUncontested
    );
    assert_eq!(
        catalog
            .read_resolved(&res, ReadOptions::default(), None)
            .expect("read solo"),
        b"SOLO-SCRIPT"
    );
}

#[test]
fn duplicate_canonical_entries_inside_same_ba2_report_ambiguity() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let ba2 = open_mem_ba2(
        "DupArchive - Main.ba2",
        5,
        &[
            SyntheticBa2Entry {
                path: "Meshes\\Dup.nif",
                payload: b"FIRST-ENTRY",
                compress: false,
            },
            SyntheticBa2Entry {
                path: "meshes/dup.nif",
                payload: b"SECOND-ENTRY",
                compress: false,
            },
        ],
    );
    catalog.attach_archive(ba2, LanguageScope::Any, None);
    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(
            "standalone",
            1,
            StandaloneSourceOrder::LooseBeforeArchives,
            ArchiveTieOrder::FirstAttachedWins,
        ),
    ));

    match catalog
        .resolve(&req("meshes\\dup.nif"))
        .expect("resolve intra-archive duplicate")
    {
        ResourceLookupOutcome::Ambiguous(amb) => {
            assert_eq!(
                amb.reason,
                AmbiguityReason::DuplicateEntryInSameArchive {
                    archive_name: "DupArchive - Main.ba2".to_string()
                }
            );
            assert_eq!(amb.candidates.len(), 2);
        }
        other => panic!("expected DuplicateEntryInSameArchive, got {:?}", other),
    }
}

#[test]
fn registered_explicit_stream_takes_direct_provenance_over_catalog_sources() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let path = ResourcePath::parse(
        "Strings\\Mod_en.STRINGS",
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
    )
    .expect("valid path");

    let ba2 = open_mem_ba2(
        "Mod - Main.ba2",
        1,
        &[SyntheticBa2Entry {
            path: "Strings\\Mod_en.STRINGS",
            payload: b"ARCHIVE-STRINGS",
            compress: false,
        }],
    );
    catalog.attach_archive(ba2, LanguageScope::Any, None);
    let stream_id = catalog.register_explicit_stream(
        "override-stream",
        path,
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"EXPLICIT-STREAM-STRINGS".to_vec(),
            SourceGeneration::new(2),
        )),
    );

    let res = match catalog
        .resolve(&req("strings/mod_en.strings"))
        .expect("resolve explicit stream")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found explicit stream, got {:?}", other),
    };
    assert_eq!(
        res.policy_provenance,
        PolicyProvenance::ExplicitStreamDirect
    );
    assert_eq!(
        catalog
            .read_resolved(&res, ReadOptions::default(), None)
            .expect("read explicit stream"),
        b"EXPLICIT-STREAM-STRINGS"
    );

    assert!(catalog.remove_explicit_stream(stream_id));
    let stale = catalog.read_resolved(&res, ReadOptions::default(), None);
    assert!(matches!(
        stale,
        Err(err) if matches!(err.kind, ResourceErrorKind::StaleResult { .. })
    ));
}
