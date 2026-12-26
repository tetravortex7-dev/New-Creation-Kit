mod common;

use ck_io::{
    CancelToken, FileSource, ImmutabilityGuarantee, MemorySource, PalErrorKind, ShareMode,
    SourceError, SourceGeneration, UnprovenReason,
};
use ck_resources::{
    read_explicit_stream, resolve_explicit_stream, Ba2Archive, Ba2SupportPolicy, ConfigVersion,
    EntryCompression, ExplicitStreamId, LanguageScope, LanguageTag, LooseDirectoryRoot,
    MalformedArchiveKind, PathPolicyVersion, PolicyProvenance, ReadOptions, ResourceCatalog,
    ResourceDomain, ResourceErrorKind, ResourceLimits, ResourceLookupOutcome, ResourceOperation,
    ResourcePath, ResourceRequest, TexturePolicy,
};
use common::{
    build_synthetic_ba2, zlib_compress, ShortReadInterruptSource, SyntheticBa2Entry, TempTestDir,
};

fn en_lang() -> LanguageTag {
    LanguageTag::parse("en").expect("valid language")
}

fn path_ci(raw: &str) -> ResourcePath {
    ResourcePath::parse(raw, PathPolicyVersion::AsciiCaseInsensitiveBackslashV1)
        .expect("valid path")
}

fn path_exact(raw: &str) -> ResourcePath {
    ResourcePath::parse(raw, PathPolicyVersion::ExactAsciiBackslashV1).expect("valid path")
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

fn incompressible_bytes(len: usize) -> Vec<u8> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push((state & 0xFF) as u8);
    }
    out
}

#[test]
fn path_policy_provenance_range_and_empty_read_cancellation_are_strictly_enforced() {
    let dir = TempTestDir::new("strict_checks");
    let empty_disk = dir.write_file("Data\\EmptyDisk.bin", b"");
    let held_disk = dir.write_file("Data\\Held.bin", b"HELD-AUTONOMOUS");

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::ExactAsciiBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let wrong_policy_arch = open_mem_ba2(
        "WrongPolicy - Main.ba2",
        1,
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        &[SyntheticBa2Entry {
            path: "Data\\File.bin",
            payload: b"DATA",
            compress: false,
        }],
    );
    let attach_err = catalog
        .try_attach_archive(wrong_policy_arch, LanguageScope::Any, None)
        .expect_err("mismatched archive path policy must fail");
    assert_eq!(
        attach_err.kind,
        ResourceErrorKind::PathPolicyMismatch {
            expected: PathPolicyVersion::ExactAsciiBackslashV1,
            actual: PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        }
    );

    let exact_arch = open_mem_ba2(
        "Exact - Main.ba2",
        2,
        PathPolicyVersion::ExactAsciiBackslashV1,
        &[
            SyntheticBa2Entry {
                path: "Data\\File.bin",
                payload: b"EXACT-DATA",
                compress: false,
            },
            SyntheticBa2Entry {
                path: "Data\\Empty.bin",
                payload: b"",
                compress: false,
            },
        ],
    );
    catalog
        .try_attach_archive(exact_arch, LanguageScope::Any, None)
        .expect("matching archive path policy attaches");

    let wrong_req = ResourceRequest::new(
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        path_ci("Data\\File.bin"),
        en_lang(),
    );
    assert_eq!(
        catalog
            .resolve(&wrong_req)
            .expect_err("mismatched request path policy must fail")
            .kind,
        ResourceErrorKind::PathPolicyMismatch {
            expected: PathPolicyVersion::ExactAsciiBackslashV1,
            actual: PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        }
    );

    let ok_req = ResourceRequest::new(
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        path_exact("Data\\File.bin"),
        en_lang(),
    );
    let mut resolved = match catalog.resolve(&ok_req).expect("resolve exact") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };

    let mut bad_range = resolved.clone();
    bad_range.range.offset = bad_range.range.offset.saturating_add(1);
    assert_eq!(
        catalog
            .read_resolved(&bad_range, ReadOptions::default(), None)
            .expect_err("tampered offset must fail RangeMismatch")
            .kind,
        ResourceErrorKind::RangeMismatch
    );

    let mut bad_compression = resolved.clone();
    bad_compression.range.compression = EntryCompression::Zlib { unpacked_len: 10 };
    assert_eq!(
        catalog
            .verify_resolution(&bad_compression, false)
            .expect_err("mismatched compression must fail RangeMismatch")
            .kind,
        ResourceErrorKind::RangeMismatch
    );

    resolved.policy_provenance = PolicyProvenance::ExplicitStreamDirect;
    assert_eq!(
        catalog
            .verify_resolution(&resolved, false)
            .expect_err("mismatched provenance must fail ProvenanceMismatch")
            .kind,
        ResourceErrorKind::ProvenanceMismatch
    );

    let cancel = CancelToken::new();
    cancel.cancel();

    let empty_req = ResourceRequest::new(
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        path_exact("Data\\Empty.bin"),
        en_lang(),
    );
    let empty_ba2_res = match catalog.resolve(&empty_req).expect("resolve empty ba2") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found empty ba2, got {:?}", other),
    };
    assert!(matches!(
        catalog.read_resolved(&empty_ba2_res, ReadOptions::default(), Some(&cancel)),
        Err(err) if matches!(err.kind, ResourceErrorKind::SourceIo(SourceError::Cancelled { .. }))
    ));

    let empty_mem = MemorySource::from_vec(Vec::new(), SourceGeneration::new(9));
    let empty_stream = resolve_explicit_stream(
        ExplicitStreamId(7),
        "empty",
        &empty_mem,
        path_exact("Data\\EmptyStream.bin"),
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        None,
        catalog.current_stamp(),
        true,
    )
    .expect("resolve empty explicit stream");
    assert!(matches!(
        read_explicit_stream(
            &empty_mem,
            &empty_stream.range,
            &ResourceLimits::default(),
            Some(&cancel),
            true,
        ),
        Err(err) if matches!(err.kind, ResourceErrorKind::SourceIo(SourceError::Cancelled { .. }))
    ));

    let held_source =
        FileSource::open_autonomous(&held_disk, SourceGeneration::new(10)).expect("open held");
    let mut held_cat = ResourceCatalog::new(
        PathPolicyVersion::ExactAsciiBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    held_cat.register_loose_source(
        path_exact("Data\\Held.bin"),
        LanguageScope::Any,
        Box::new(held_source),
    );
    let held_res = match held_cat
        .resolve(&ResourceRequest::new(
            ResourceDomain::General,
            ResourceOperation::ReadPayload,
            path_exact("Data\\Held.bin"),
            en_lang(),
        ))
        .expect("resolve held loose")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found held loose, got {:?}", other),
    };
    assert_eq!(
        held_res.range.immutability,
        ImmutabilityGuarantee::StableHandleExcludedWriters
    );
    assert_eq!(
        held_cat
            .read_resolved(
                &held_res,
                ReadOptions {
                    strict_publication: true,
                    verify_stamp: true,
                },
                None,
            )
            .expect("held autonomous loose file passes strict_publication"),
        b"HELD-AUTONOMOUS"
    );

    let mut disk_cat = ResourceCatalog::new(
        PathPolicyVersion::ExactAsciiBackslashV1,
        en_lang(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    disk_cat.add_loose_directory_root(
        dir.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );
    let empty_disk_res = match disk_cat
        .resolve(&ResourceRequest::new(
            ResourceDomain::General,
            ResourceOperation::ReadPayload,
            path_exact("Data\\EmptyDisk.bin"),
            en_lang(),
        ))
        .expect("resolve empty disk file")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found empty disk file, got {:?}", other),
    };
    assert_eq!(
        empty_disk_res.range.immutability,
        ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::HandleReleased,
        }
    );
    assert!(matches!(
        disk_cat.read_resolved(&empty_disk_res, ReadOptions::default(), Some(&cancel)),
        Err(err) if matches!(err.kind, ResourceErrorKind::SourceIo(SourceError::Cancelled { .. }))
    ));
    let _ = empty_disk;
}

#[test]
fn multi_chunk_zlib_stream_over_8192_compressed_bytes_decodes_and_detects_errors() {
    let payload = incompressible_bytes(20_000);
    let compressed = zlib_compress(&payload);
    assert!(
        compressed.len() > 16_384,
        "compressed stream must span multiple 8192-byte chunks"
    );

    let ba2_bytes = build_synthetic_ba2(
        8,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "Data\\MultiChunk.bin",
            payload: &payload,
            compress: true,
        }],
    );

    let dir = TempTestDir::new("multichunk_zlib");
    let disk_path = dir.write_file("Multi - Main.ba2", &ba2_bytes);
    let limits = ResourceLimits::default();

    let mem_arch = Ba2Archive::open(
        "Multi - Main.ba2",
        Box::new(MemorySource::from_vec(
            ba2_bytes.clone(),
            SourceGeneration::new(1),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("open mem multi-chunk ba2");
    assert!(mem_arch.entry_meta(0).expect("meta").packed_size > 8192);

    let file_arch = Ba2Archive::open(
        "Multi - Main.ba2",
        Box::new(FileSource::open_autonomous(&disk_path, SourceGeneration::new(2)).expect("open")),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("open file multi-chunk ba2");

    let short_arch = Ba2Archive::open(
        "Multi - Main.ba2",
        Box::new(ShortReadInterruptSource::new(
            ba2_bytes,
            SourceGeneration::new(3),
            1021,
            5,
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("open short-read multi-chunk ba2");

    let got_mem = mem_arch
        .read_entry_payload(0, &limits, None, true)
        .expect("mem multi-chunk inflate");
    let got_file = file_arch
        .read_entry_payload(0, &limits, None, true)
        .expect("file multi-chunk inflate");
    let got_short = short_arch
        .read_entry_payload(0, &limits, None, true)
        .expect("short-read multi-chunk inflate");

    assert_eq!(got_mem, payload);
    assert_eq!(got_file, payload);
    assert_eq!(got_short, payload);

    let mut trailing_packed = compressed;
    trailing_packed.push(0x42);
    let entry_table_end: u64 = 24 + 36;
    let name = b"data\\trail.bin";
    let name_table_offset = entry_table_end + trailing_packed.len() as u64;
    let mut raw_trail = Vec::new();
    raw_trail.extend_from_slice(b"BTDX");
    raw_trail.extend_from_slice(&8u32.to_le_bytes());
    raw_trail.extend_from_slice(b"GNRL");
    raw_trail.extend_from_slice(&1u32.to_le_bytes());
    raw_trail.extend_from_slice(&name_table_offset.to_le_bytes());
    raw_trail.extend_from_slice(&1u32.to_le_bytes());
    raw_trail.extend_from_slice(b"bin\0");
    raw_trail.extend_from_slice(&0u32.to_le_bytes());
    raw_trail.extend_from_slice(&0u32.to_le_bytes());
    raw_trail.extend_from_slice(&entry_table_end.to_le_bytes());
    raw_trail.extend_from_slice(&(trailing_packed.len() as u32).to_le_bytes());
    raw_trail.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    raw_trail.extend_from_slice(&0xBAAD_F00Du32.to_le_bytes());
    raw_trail.extend_from_slice(&trailing_packed);
    raw_trail.extend_from_slice(&(name.len() as u16).to_le_bytes());
    raw_trail.extend_from_slice(name);

    let trail_arch = Ba2Archive::open(
        "TrailMulti.ba2",
        Box::new(MemorySource::from_vec(raw_trail, SourceGeneration::new(4))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("open trailing multi-chunk");
    assert!(matches!(
        trail_arch.read_entry_payload(0, &limits, None, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::MalformedArchive {
                kind: MalformedArchiveKind::TrailingCompressedBytes { .. },
                ..
            }
        )
    ));
}

#[test]
fn exact_ascii_disk_loose_root_distinguishes_on_disk_case() {
    let dir = TempTestDir::new("exact_case_disk");
    dir.write_file("Data\\CaseCheck.bin", b"EXACT-CASE-BYTES");

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::ExactAsciiBackslashV1,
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

    let exact_req = ResourceRequest::new(
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        path_exact("Data\\CaseCheck.bin"),
        en_lang(),
    );
    let found = match catalog.resolve(&exact_req).expect("resolve exact case") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found for exact case, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&found, ReadOptions::default(), None)
            .expect("read exact case file"),
        b"EXACT-CASE-BYTES"
    );

    let wrong_case_req = ResourceRequest::new(
        ResourceDomain::General,
        ResourceOperation::ReadPayload,
        path_exact("data\\casecheck.bin"),
        en_lang(),
    );
    assert!(matches!(
        catalog
            .resolve(&wrong_case_req)
            .expect("resolve mismatched case"),
        ResourceLookupOutcome::NotFound(_)
    ));
}

#[test]
fn exact_ascii_case_check_propagates_canonicalize_error_distinct_from_mismatch() {
    let dir = TempTestDir::new("exact_case_canonicalize_err");
    let existing = dir.write_file("Data\\Present.bin", b"OK");

    assert_eq!(
        LooseDirectoryRoot::check_exact_disk_path_case(&existing, &path_exact("Data\\Present.bin"))
            .expect("exact match returns Ok(true)"),
        true
    );
    assert_eq!(
        LooseDirectoryRoot::check_exact_disk_path_case(&existing, &path_exact("data\\present.bin"))
            .expect("confirmed case mismatch returns Ok(false)"),
        false
    );

    let missing_path = dir.path().join("Data").join("Missing.bin");
    let err = LooseDirectoryRoot::check_exact_disk_path_case(
        &missing_path,
        &path_exact("Data\\Missing.bin"),
    )
    .expect_err("canonicalize failure must return Err, not Ok(false)");
    assert!(matches!(
        err.kind,
        ResourceErrorKind::SourceIo(SourceError::Pal(pal)) if pal.kind == PalErrorKind::NotFound
    ));
}
