mod common;

use std::fs::{self, File};
use std::io::Write;

use ck_io::{
    FileSource, ImmutabilityGuarantee, MemorySource, ShareMode, SourceError, SourceGeneration,
    StaleReason, UnprovenReason,
};
use ck_resources::{
    read_explicit_stream, resolve_explicit_stream, Ba2Archive, Ba2SupportPolicy, ConfigVersion,
    ExplicitStreamId, LanguageScope, LanguageTag, PathPolicyVersion, ReadOptions, ResourceCatalog,
    ResourceDomain, ResourceErrorKind, ResourceLimits, ResourceLookupOutcome, ResourceOperation,
    ResourcePath, ResourceRequest, TexturePolicy,
};
use common::{build_synthetic_ba2, ShortReadInterruptSource, SyntheticBa2Entry, TempTestDir};

fn en_lang() -> LanguageTag {
    LanguageTag::parse("en").expect("valid language")
}

fn path(raw: &str) -> ResourcePath {
    ResourcePath::parse(raw, PathPolicyVersion::AsciiCaseInsensitiveBackslashV1)
        .expect("valid path")
}

#[test]
fn disk_loose_file_and_ba2_freshness_detect_same_size_same_mtime_replacement_and_truncation() {
    let dir = TempTestDir::new("freshness");
    let loose_disk_path = dir.write_file("Meshes\\Box.nif", b"ORIGINAL-16-BYTE");
    let orig_mtime = fs::metadata(&loose_disk_path)
        .expect("meta")
        .modified()
        .expect("mtime");

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    catalog.add_loose_directory_root(
        dir.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );

    let req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::ReadPayload,
        path("Meshes\\Box.nif"),
        en_lang(),
    );
    let resolved = match catalog.resolve(&req).expect("resolve disk loose") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert_eq!(
        resolved.range.immutability,
        ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::HandleReleased,
        }
    );
    assert!(matches!(
        catalog.read_resolved(
            &resolved,
            ReadOptions {
                strict_publication: true,
                verify_stamp: true,
            },
            None,
        ),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::SourceIo(SourceError::ImmutabilityUnproven {
                reason: UnprovenReason::HandleReleased,
                ..
            })
        )
    ));
    assert_eq!(
        catalog
            .read_resolved(&resolved, ReadOptions::default(), None)
            .expect("read unmodified disk file"),
        b"ORIGINAL-16-BYTE"
    );

    let replacement_tmp = loose_disk_path.with_file_name("Box.nif.new");
    {
        let mut f = File::create(&replacement_tmp).expect("create replacement");
        f.write_all(b"REPLACED-16-BYTE").expect("write replacement");
        f.set_modified(orig_mtime).expect("set identical mtime");
    }
    fs::remove_file(&loose_disk_path).expect("remove old loose");
    fs::rename(&replacement_tmp, &loose_disk_path).expect("rename replacement");

    let verify_err = catalog
        .verify_resolution(&resolved, false)
        .expect_err("replacement with identical size and mtime must fail freshness");
    assert!(matches!(
        verify_err.kind,
        ResourceErrorKind::SourceIo(SourceError::StaleSource {
            reason: StaleReason::PathTargetReplaced,
            ..
        })
    ));

    let read_err = catalog
        .read_resolved(&resolved, ReadOptions::default(), None)
        .expect_err("read after replacement must fail closed");
    assert!(matches!(
        read_err.kind,
        ResourceErrorKind::SourceIo(SourceError::StaleSource {
            reason: StaleReason::PathTargetReplaced,
            ..
        })
    ));

    let fresh_after_replace = match catalog.resolve(&req).expect("re-resolve after replace") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert!(matches!(
        catalog.verify_resolution(&fresh_after_replace, true),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::SourceIo(SourceError::ImmutabilityUnproven { .. })
        )
    ));
    fs::remove_file(&loose_disk_path).expect("delete loose file");
    assert!(matches!(
        catalog.verify_resolution(&fresh_after_replace, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::SourceIo(SourceError::StaleSource {
                reason: StaleReason::PathMissing,
                ..
            })
        )
    ));

    let ba2_bytes = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "Scripts\\Test.pex",
            payload: b"BA2-DISK-DATA-0123456789",
            compress: true,
        }],
    );
    let ba2_path = dir.write_file("Shared - Main.ba2", &ba2_bytes);
    let shared_file = FileSource::open_with_share_mode(
        &ba2_path,
        ShareMode::SharedAll,
        SourceGeneration::new(20),
    )
    .expect("open shared ba2");
    let shared_ba2 = Ba2Archive::open(
        "Shared - Main.ba2",
        Box::new(shared_file),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open shared ba2 archive");

    let mut ba2_catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    ba2_catalog.attach_archive(shared_ba2, LanguageScope::Any, None);
    assert!(!ba2_catalog.is_negative_lookup_reusable());

    let ba2_req = ResourceRequest::new(
        ResourceDomain::Scripts,
        ResourceOperation::ReadPayload,
        path("Scripts\\Test.pex"),
        en_lang(),
    );
    let ba2_res = match ba2_catalog.resolve(&ba2_req).expect("resolve shared ba2") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert!(matches!(
        ba2_catalog.read_resolved(
            &ba2_res,
            ReadOptions {
                strict_publication: true,
                verify_stamp: true,
            },
            None,
        ),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::SourceIo(SourceError::ImmutabilityUnproven { .. })
        )
    ));

    {
        let f = fs::OpenOptions::new()
            .write(true)
            .open(&ba2_path)
            .expect("open shared ba2 for truncate");
        f.set_len(12).expect("truncate ba2");
    }
    let trunc_err = ba2_catalog
        .read_resolved(&ba2_res, ReadOptions::default(), None)
        .expect_err("truncated BA2 must fail closed as StaleSource");
    assert!(matches!(
        trunc_err.kind,
        ResourceErrorKind::SourceIo(SourceError::StaleSource {
            reason: StaleReason::Truncated { .. },
            ..
        })
    ));

    let auto_path = dir.write_file("Auto - Main.ba2", &ba2_bytes);
    let auto_file =
        FileSource::open_autonomous(&auto_path, SourceGeneration::new(21)).expect("open auto ba2");
    let auto_ba2 = Ba2Archive::open(
        "Auto - Main.ba2",
        Box::new(auto_file),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open auto ba2 archive");
    let mut auto_catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    auto_catalog.attach_archive(auto_ba2, LanguageScope::Any, None);
    let auto_res = match auto_catalog.resolve(&ba2_req).expect("resolve auto ba2") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    assert_eq!(
        auto_catalog
            .read_resolved(
                &auto_res,
                ReadOptions {
                    strict_publication: true,
                    verify_stamp: true,
                },
                None,
            )
            .expect("strict publication read succeeds on AutonomousReadOnly local fixed disk"),
        b"BA2-DISK-DATA-0123456789"
    );
}

#[test]
fn short_read_and_interrupted_sources_match_memory_and_file_byte_for_byte() {
    let big_payload: Vec<u8> = (0..25_000u32)
        .map(|i| (i.wrapping_mul(31) & 0xFF) as u8)
        .collect();
    let plain_payload = b"PLAIN-PAYLOAD-CHECK-1234567890".to_vec();

    let ba2_v1 = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[
            SyntheticBa2Entry {
                path: "Data\\LargeCompressed.bin",
                payload: &big_payload,
                compress: true,
            },
            SyntheticBa2Entry {
                path: "Data\\SmallPlain.bin",
                payload: &plain_payload,
                compress: false,
            },
            SyntheticBa2Entry {
                path: "Data\\Empty.bin",
                payload: b"",
                compress: false,
            },
        ],
    );

    let dir = TempTestDir::new("short_reads");
    let disk_ba2_path = dir.write_file("Parity - Main.ba2", &ba2_v1);

    let mem_ba2 = Ba2Archive::open(
        "Parity - Main.ba2",
        Box::new(MemorySource::from_vec(
            ba2_v1.clone(),
            SourceGeneration::new(1),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open mem ba2");

    let file_ba2 = Ba2Archive::open(
        "Parity - Main.ba2",
        Box::new(
            FileSource::open_autonomous(&disk_ba2_path, SourceGeneration::new(2))
                .expect("open file"),
        ),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open file ba2");

    let short_ba2 = Ba2Archive::open(
        "Parity - Main.ba2",
        Box::new(ShortReadInterruptSource::new(
            ba2_v1,
            SourceGeneration::new(3),
            7,
            3,
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open short-read ba2");

    let limits = ResourceLimits::default();
    for entry_idx in 0..3u32 {
        let a = mem_ba2
            .read_entry_payload(entry_idx, &limits, None, false)
            .expect("mem read");
        let b = file_ba2
            .read_entry_payload(entry_idx, &limits, None, false)
            .expect("file read");
        let c = short_ba2
            .read_entry_payload(entry_idx, &limits, None, false)
            .expect("short-read read");
        assert_eq!(a, b);
        assert_eq!(a, c);
    }

    let short_explicit =
        ShortReadInterruptSource::new(plain_payload.clone(), SourceGeneration::new(4), 1, 2);
    let catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        limits,
    );
    let resolved = resolve_explicit_stream(
        ExplicitStreamId(1),
        "one-byte-stream",
        &short_explicit,
        path("Data\\SmallPlain.bin"),
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        None,
        catalog.current_stamp(),
        true,
    )
    .expect("resolve 1-byte stream");
    let got = read_explicit_stream(&short_explicit, &resolved.range, &limits, None, true)
        .expect("read 1-byte stream");
    assert_eq!(got, plain_payload);
}
