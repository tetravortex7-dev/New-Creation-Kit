mod common;

use ck_io::{CancelToken, MemorySource, SourceError, SourceGeneration};
use ck_resources::{
    Ba2Archive, Ba2SupportPolicy, Ba2VerificationStatus, Ba2Version, MalformedArchiveKind,
    PathError, PathPolicyVersion, ResourceErrorKind, ResourceLimits, ResourcePath,
    UnsupportedFeatureKind,
};
use common::{build_synthetic_ba2, zlib_compress, SyntheticBa2Entry};

#[test]
fn ba2_versions_variants_and_format_boundaries_fail_closed() {
    let limits = ResourceLimits::default();

    let v8_bytes = build_synthetic_ba2(
        8,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "Strings\\V8_en.STRINGS",
            payload: b"V8-PAYLOAD",
            compress: false,
        }],
    );
    let v8_ok = Ba2Archive::open(
        "V8 - Main.ba2",
        Box::new(MemorySource::from_vec(
            v8_bytes.clone(),
            SourceGeneration::new(1),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("v8 gnrl opens under GnrlV1AndV8");
    assert_eq!(v8_ok.header().version, Ba2Version::V8);
    assert_eq!(
        v8_ok.verification_status(),
        Ba2VerificationStatus::UnverifiedAgainstRealLocalSamples
    );
    assert_eq!(
        v8_ok
            .read_entry_payload(0, &limits, None, false)
            .expect("read v8"),
        b"V8-PAYLOAD"
    );

    let v8_rejected = Ba2Archive::open(
        "V8 - Main.ba2",
        Box::new(MemorySource::from_vec(v8_bytes, SourceGeneration::new(2))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1Only,
        &limits,
        None,
    )
    .expect_err("v8 rejected under GnrlV1Only");
    assert_eq!(
        v8_rejected.kind,
        ResourceErrorKind::UnsupportedArchiveVersion {
            archive_name: "V8 - Main.ba2".to_string(),
            version: 8,
        }
    );

    for bad_ver in [0u32, 2, 3, 7, 9] {
        let bytes = build_synthetic_ba2(bad_ver, *b"GNRL", &[]);
        let err = Ba2Archive::open(
            "BadVer.ba2",
            Box::new(MemorySource::from_vec(bytes, SourceGeneration::new(3))),
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            Ba2SupportPolicy::GnrlV1AndV8,
            &limits,
            None,
        )
        .expect_err("unsupported version");
        assert_eq!(
            err.kind,
            ResourceErrorKind::UnsupportedArchiveVersion {
                archive_name: "BadVer.ba2".to_string(),
                version: bad_ver,
            }
        );
    }

    for variant in [*b"DX10", *b"GNMF", *b"XXXX"] {
        let bytes = build_synthetic_ba2(1, variant, &[]);
        let err = Ba2Archive::open(
            "Variant.ba2",
            Box::new(MemorySource::from_vec(bytes, SourceGeneration::new(4))),
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            Ba2SupportPolicy::GnrlV1AndV8,
            &limits,
            None,
        )
        .expect_err("unsupported variant");
        assert_eq!(
            err.kind,
            ResourceErrorKind::UnsupportedArchiveVariant {
                archive_name: "Variant.ba2".to_string(),
                format_tag: variant,
            }
        );
    }

    let empty_ba2 = build_synthetic_ba2(1, *b"GNRL", &[]);
    let empty_arch = Ba2Archive::open(
        "Empty.ba2",
        Box::new(MemorySource::from_vec(empty_ba2, SourceGeneration::new(5))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("empty archive opens");
    assert_eq!(empty_arch.entry_count(), 0);

    let trunc_err = Ba2Archive::open(
        "Trunc.ba2",
        Box::new(MemorySource::from_vec(
            b"BTDX\x01\x00".to_vec(),
            SourceGeneration::new(6),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("truncated header");
    assert!(matches!(
        trunc_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::TruncatedHeader { actual_len: 6 },
            ..
        }
    ));

    let mut bad_magic = build_synthetic_ba2(1, *b"GNRL", &[]);
    bad_magic[0..4].copy_from_slice(b"BSA\0");
    let magic_err = Ba2Archive::open(
        "BadMagic.ba2",
        Box::new(MemorySource::from_vec(bad_magic, SourceGeneration::new(7))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("bad magic");
    assert!(matches!(
        magic_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::InvalidMagic { .. },
            ..
        }
    ));

    let mut no_name_table = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "a.bin",
            payload: b"x",
            compress: false,
        }],
    );
    no_name_table[16..24].copy_from_slice(&0u64.to_le_bytes());
    let no_names_err = Ba2Archive::open(
        "NoNames.ba2",
        Box::new(MemorySource::from_vec(
            no_name_table,
            SourceGeneration::new(8),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("missing name table");
    assert_eq!(
        no_names_err.kind,
        ResourceErrorKind::UnsupportedArchiveFeature {
            archive_name: "NoNames.ba2".to_string(),
            feature: UnsupportedFeatureKind::MissingNameTable,
        }
    );

    let mut data_in_header = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "a.bin",
            payload: b"hello",
            compress: false,
        }],
    );
    data_in_header[24 + 16..24 + 24].copy_from_slice(&10u64.to_le_bytes());
    let in_hdr_err = Ba2Archive::open(
        "InHeader.ba2",
        Box::new(MemorySource::from_vec(
            data_in_header,
            SourceGeneration::new(9),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("data inside entry table");
    assert!(matches!(
        in_hdr_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::EntryDataInsideEntryTable { .. },
            ..
        }
    ));

    let mut data_overlaps_names = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "a.bin",
            payload: b"hello",
            compress: false,
        }],
    );
    data_overlaps_names[24 + 28..24 + 32].copy_from_slice(&7u32.to_le_bytes());
    let overlap_err = Ba2Archive::open(
        "Overlap.ba2",
        Box::new(MemorySource::from_vec(
            data_overlaps_names,
            SourceGeneration::new(10),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("data overlapping name table");
    assert!(matches!(
        overlap_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::EntryDataOverlapsNameTable { .. },
            ..
        }
    ));

    let traversal_ba2 = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "..\\evil.bin",
            payload: b"x",
            compress: false,
        }],
    );
    let trav_err = Ba2Archive::open(
        "Traversal.ba2",
        Box::new(MemorySource::from_vec(
            traversal_ba2,
            SourceGeneration::new(11),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("path traversal rejected");
    assert!(matches!(
        trav_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::InvalidEntryPath {
                error: PathError::ParentTraversalNotAllowed { .. },
                ..
            },
            ..
        }
    ));

    let small_limits = ResourceLimits {
        max_archive_entries: 1,
        max_read_bytes: 4,
        ..ResourceLimits::default()
    };
    let two_entries = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[
            SyntheticBa2Entry {
                path: "a.bin",
                payload: b"1",
                compress: false,
            },
            SyntheticBa2Entry {
                path: "b.bin",
                payload: b"2",
                compress: false,
            },
        ],
    );
    let lim_err = Ba2Archive::open(
        "TooMany.ba2",
        Box::new(MemorySource::from_vec(
            two_entries,
            SourceGeneration::new(12),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &small_limits,
        None,
    )
    .expect_err("entry limit enforced");
    assert!(matches!(
        lim_err.kind,
        ResourceErrorKind::ArchiveLimitExceeded {
            entries: 2,
            max_entries: 1,
            ..
        }
    ));

    let cancel = CancelToken::new();
    cancel.cancel();
    let ok_bytes = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "a.bin",
            payload: b"123456",
            compress: false,
        }],
    );
    let cancel_err = Ba2Archive::open(
        "Cancelled.ba2",
        Box::new(MemorySource::from_vec(
            ok_bytes.clone(),
            SourceGeneration::new(13),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        Some(&cancel),
    )
    .expect_err("pre-cancelled open must fail");
    assert!(matches!(
        cancel_err.kind,
        ResourceErrorKind::SourceIo(SourceError::Cancelled { .. })
    ));

    let arch_for_budget = Ba2Archive::open(
        "Budget.ba2",
        Box::new(MemorySource::from_vec(ok_bytes, SourceGeneration::new(14))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("open for budget test");
    let budget_err = arch_for_budget
        .read_entry_payload(0, &small_limits, None, false)
        .expect_err("max_read_bytes enforced");
    assert_eq!(
        budget_err.kind,
        ResourceErrorKind::BudgetExceeded {
            requested: 6,
            limit: 4,
        }
    );
}

#[test]
fn ba2_zlib_boundaries_reject_corruption_truncation_trailing_and_size_mismatch() {
    let limits = ResourceLimits::default();
    let payload = b"THE-QUICK-BROWN-FOX-JUMPS-OVER-THE-LAZY-DOG";
    let valid_packed = zlib_compress(payload);

    let make_custom_packed = |packed: Vec<u8>, declared_unpacked: u32| -> Ba2Archive {
        let entry_table_end: u64 = 24 + 36;
        let name = b"data\\z.bin";
        let name_table_offset = entry_table_end + packed.len() as u64;
        let mut raw = Vec::new();
        raw.extend_from_slice(b"BTDX");
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(b"GNRL");
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&name_table_offset.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(b"bin\0");
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&entry_table_end.to_le_bytes());
        raw.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        raw.extend_from_slice(&declared_unpacked.to_le_bytes());
        raw.extend_from_slice(&0xBAAD_F00Du32.to_le_bytes());
        raw.extend_from_slice(&packed);
        raw.extend_from_slice(&(name.len() as u16).to_le_bytes());
        raw.extend_from_slice(name);

        Ba2Archive::open(
            "ZlibTest.ba2",
            Box::new(MemorySource::from_vec(raw, SourceGeneration::new(30))),
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
            Ba2SupportPolicy::GnrlV1AndV8,
            &limits,
            None,
        )
        .expect("open custom zlib archive")
    };

    let mut trailing = valid_packed.clone();
    trailing.push(0xAA);
    let trail_err = make_custom_packed(trailing, payload.len() as u32)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("trailing compressed bytes must fail");
    assert!(matches!(
        trail_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::TrailingCompressedBytes { .. },
            ..
        }
    ));

    let truncated = valid_packed[..valid_packed.len() - 3].to_vec();
    let trunc_err = make_custom_packed(truncated, payload.len() as u32)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("truncated zlib stream must fail");
    assert!(matches!(
        trunc_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::TruncatedZlibStream { .. },
            ..
        }
    ));

    let mut bad_adler = valid_packed.clone();
    let last = bad_adler.len() - 1;
    bad_adler[last] ^= 0xFF;
    let csum_err = make_custom_packed(bad_adler, payload.len() as u32)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("corrupted adler32 must fail");
    assert!(matches!(
        csum_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::ZlibChecksumMismatch { .. }
                | MalformedArchiveKind::CorruptZlibStream { .. },
            ..
        }
    ));

    let too_small_err = make_custom_packed(valid_packed.clone(), (payload.len() - 1) as u32)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("output larger than declared unpacked_size must fail");
    assert!(matches!(
        too_small_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::OutputSizeExceeded { .. },
            ..
        }
    ));

    let too_large_err = make_custom_packed(valid_packed, (payload.len() + 5) as u32)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("output smaller than declared unpacked_size must fail");
    assert!(matches!(
        too_large_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::OutputSizeMismatch { .. },
            ..
        }
    ));

    let bad_hdr_err = make_custom_packed(vec![0xFF, 0x00, 0x01, 0x02], 4)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("invalid zlib header must fail");
    assert!(matches!(
        bad_hdr_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::InvalidZlibHeader { .. },
            ..
        }
    ));

    let dict_err = make_custom_packed(vec![0x78, 0xBB, 0x00, 0x00], 4)
        .read_entry_payload(0, &limits, None, false)
        .expect_err("preset dictionary must fail");
    assert!(matches!(
        dict_err.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::PresetDictionaryNotSupported { .. },
            ..
        }
    ));
}

#[test]
fn resource_path_validation_rejects_invalid_inputs() {
    let pol = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
    assert_eq!(ResourcePath::parse("", pol), Err(PathError::EmptyPath));
    assert!(matches!(
        ResourcePath::parse("a\0b", pol),
        Err(PathError::InteriorNul { offset: 1 })
    ));
    assert!(matches!(
        ResourcePath::parse("C:\\foo.bin", pol),
        Err(PathError::DriveOrColonNotAllowed { offset: 1 })
    ));
    assert_eq!(
        ResourcePath::parse("\\leading.bin", pol),
        Err(PathError::LeadingSeparator)
    );
    assert_eq!(
        ResourcePath::parse("trailing\\", pol),
        Err(PathError::TrailingSeparator)
    );
    assert!(matches!(
        ResourcePath::parse("a\\\\b.bin", pol),
        Err(PathError::EmptySegment { .. })
    ));
    assert!(matches!(
        ResourcePath::parse("a\\.\\b.bin", pol),
        Err(PathError::DotSegmentNotAllowed { .. })
    ));
    assert!(matches!(
        ResourcePath::parse("a\\..\\b.bin", pol),
        Err(PathError::ParentTraversalNotAllowed { .. })
    ));
    assert!(matches!(
        ResourcePath::parse_bytes(&[b'a', 0x80, b'b'], pol),
        Err(PathError::NonAsciiByte {
            byte: 0x80,
            offset: 1
        })
    ));

    let exact = PathPolicyVersion::ExactAsciiBackslashV1;
    let p_upper = ResourcePath::parse("Meshes/Foo.nif", exact).expect("exact upper");
    let p_lower = ResourcePath::parse("meshes\\foo.nif", exact).expect("exact lower");
    assert_ne!(p_upper, p_lower);
    assert_eq!(p_upper.canonical(), "Meshes\\Foo.nif");
}

#[test]
fn ba2_truncated_tables_overflow_and_zero_byte_compressed_stream() {
    let limits = ResourceLimits::default();

    let mut entry_oob = build_synthetic_ba2(1, *b"GNRL", &[]);
    entry_oob[12..16].copy_from_slice(&2u32.to_le_bytes());
    let err_entry_oob = Ba2Archive::open(
        "EntryOob.ba2",
        Box::new(MemorySource::from_vec(entry_oob, SourceGeneration::new(40))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("entry table out of bounds");
    assert!(matches!(
        err_entry_oob.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::EntryTableOutOfBounds { .. },
            ..
        }
    ));

    let valid_one = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "meshes\\abc.nif",
            payload: b"1234",
            compress: false,
        }],
    );
    let truncated_names = valid_one[..valid_one.len() - 3].to_vec();
    let err_trunc_names = Ba2Archive::open(
        "TruncNames.ba2",
        Box::new(MemorySource::from_vec(
            truncated_names,
            SourceGeneration::new(41),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("truncated name table");
    assert!(matches!(
        err_trunc_names.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::TruncatedNameTable { .. },
            ..
        }
    ));

    let mut overflow_entry = valid_one.clone();
    overflow_entry[24 + 16..24 + 24].copy_from_slice(&(u64::MAX - 2).to_le_bytes());
    let err_overflow = Ba2Archive::open(
        "Overflow.ba2",
        Box::new(MemorySource::from_vec(
            overflow_entry,
            SourceGeneration::new(42),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("data offset overflow");
    assert!(matches!(
        err_overflow.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::EntryDataOverflow { .. },
            ..
        }
    ));

    let mut data_oob = valid_one;
    data_oob[24 + 16..24 + 24].copy_from_slice(&(500_000u64).to_le_bytes());
    let err_data_oob = Ba2Archive::open(
        "DataOob.ba2",
        Box::new(MemorySource::from_vec(data_oob, SourceGeneration::new(43))),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect_err("data out of bounds");
    assert!(matches!(
        err_data_oob.kind,
        ResourceErrorKind::MalformedArchive {
            kind: MalformedArchiveKind::EntryDataOutOfBounds { .. },
            ..
        }
    ));

    let zero_compressed = build_synthetic_ba2(
        1,
        *b"GNRL",
        &[SyntheticBa2Entry {
            path: "data\\empty_z.bin",
            payload: b"",
            compress: true,
        }],
    );
    let arch_zero = Ba2Archive::open(
        "ZeroZlib.ba2",
        Box::new(MemorySource::from_vec(
            zero_compressed,
            SourceGeneration::new(44),
        )),
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &limits,
        None,
    )
    .expect("zero-byte compressed entry opens");
    assert_eq!(
        arch_zero
            .read_entry_payload(0, &limits, None, false)
            .expect("zero-byte compressed entry inflates to empty"),
        Vec::<u8>::new()
    );
}
