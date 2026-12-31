mod common;

use std::path::Path;

use ck_io::{MemorySource, ShareMode, SourceError, SourceGeneration, UnprovenReason};
use ck_resources::{
    AmbiguityReason, ConfigVersion, LanguageScope, LanguageTag, PathError, PathPolicyVersion,
    ReadOptions, ResourceCatalog, ResourceDomain, ResourceErrorKind, ResourceLimits,
    ResourceLookupOutcome, ResourceOperation, ResourceOrigin, ResourcePath, ResourceRequest,
    TexturePolicy,
};
use common::TempTestDir;

const EXACT: PathPolicyVersion = PathPolicyVersion::ExactAsciiBackslashV1;
const FOLDED: PathPolicyVersion = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;

fn catalog(policy: PathPolicyVersion) -> ResourceCatalog {
    ResourceCatalog::new(
        policy,
        LanguageTag::parse("en").unwrap(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    )
}

fn request(raw: &str, policy: PathPolicyVersion) -> ResourceRequest {
    ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::ReadPayload,
        ResourcePath::parse(raw, policy).unwrap(),
        LanguageTag::parse("en").unwrap(),
    )
}

#[test]
fn logical_resource_spelling_is_separate_from_host_components() {
    let raw = r"Meshes/Props\MyBox.nif";
    let expected = Path::new("Meshes").join("Props").join("MyBox.nif");
    for (policy, canonical) in [
        (EXACT, r"Meshes\Props\MyBox.nif"),
        (FOLDED, r"meshes\props\mybox.nif"),
    ] {
        let path = ResourcePath::parse(raw, policy).unwrap();
        assert_eq!(path.raw(), raw);
        assert_eq!(path.canonical(), canonical);
        assert_eq!(path.to_relative_path_buf(), expected);
    }
    let dir = TempTestDir::new("mixed_components");
    assert_eq!(dir.write_file(raw, b"X"), dir.path().join(expected));
    assert!(dir.path().join("Meshes").join("Props").is_dir());
}

#[test]
fn invalid_basename_and_traversal_are_rejected_before_host_conversion() {
    for policy in [EXACT, FOLDED] {
        for (raw, reason) in [
            (
                b"Meshes/\xff.nif".as_slice(),
                PathError::NonAsciiByte {
                    byte: 255,
                    offset: 7,
                },
            ),
            (
                b"Meshes/..",
                PathError::ParentTraversalNotAllowed { offset: 7 },
            ),
            (
                br"Meshes\./x",
                PathError::DotSegmentNotAllowed { offset: 7 },
            ),
            (
                br"Meshes/C:\x",
                PathError::DriveOrColonNotAllowed { offset: 8 },
            ),
            (br"Meshes/data/", PathError::TrailingSeparator),
        ] {
            assert_eq!(ResourcePath::parse_bytes(raw, policy), Err(reason));
        }
    }
}

#[test]
fn unicode_host_parent_does_not_change_logical_name_or_read_policy() {
    let dir = TempTestDir::new("родитель");
    let host = dir.write_file(r"Meshes/Props\MyBox.nif", b"synthetic");
    let mut catalog = catalog(EXACT);
    catalog.add_loose_directory_root(
        dir.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );
    let spelling = r"Meshes\Props/MyBox.nif";
    let req = request(spelling, EXACT);
    let ResourceLookupOutcome::Found(found) = catalog.resolve(&req).unwrap() else {
        panic!("expected exact loose file under Unicode parent");
    };
    assert_eq!(found.request_path.raw(), spelling);
    assert!(
        matches!(&found.origin, ResourceOrigin::LooseDiskFile { fs_path, .. } if *fs_path == host)
    );
    assert_eq!(
        catalog
            .read_resolved(&found, ReadOptions::default(), None)
            .unwrap(),
        b"synthetic"
    );
    for verify_stamp in [false, true] {
        let opts = ReadOptions {
            strict_publication: true,
            verify_stamp,
        };
        assert!(matches!(
            catalog.read_resolved(&found, opts, None).unwrap_err().kind,
            ResourceErrorKind::SourceIo(SourceError::ImmutabilityUnproven {
                reason: UnprovenReason::HandleReleased,
                ..
            })
        ));
    }
    assert!(matches!(
        catalog
            .resolve(&request("meshes/Props/MyBox.nif", EXACT))
            .unwrap(),
        ResourceLookupOutcome::NotFound(_)
    ));
}

#[test]
fn registered_case_collisions_keep_distinct_origins_without_host_case_assumptions() {
    for policy in [EXACT, FOLDED] {
        let mut cat = catalog(policy);
        let one = cat.register_loose_source(
            ResourcePath::parse("Meshes/Item.nif", EXACT).unwrap(),
            LanguageScope::Any,
            Box::new(MemorySource::from_vec(vec![1], SourceGeneration::new(1))),
        );
        let two = cat.register_loose_source(
            ResourcePath::parse(r"meshes\item.nif", EXACT).unwrap(),
            LanguageScope::Any,
            Box::new(MemorySource::from_vec(vec![2], SourceGeneration::new(2))),
        );
        let query = request(r"Meshes\Item.nif", policy);
        match (policy, cat.resolve(&query).unwrap()) {
            (EXACT, ResourceLookupOutcome::Found(found)) => {
                assert_eq!(found.candidate_count, 1);
                assert!(
                    matches!(found.origin, ResourceOrigin::LooseSource { entry_id, .. } if entry_id == one)
                );
                assert_eq!(
                    cat.read_resolved(&found, ReadOptions::default(), None)
                        .unwrap(),
                    [1]
                );
            }
            (FOLDED, ResourceLookupOutcome::Ambiguous(result)) => {
                assert_eq!(result.reason, AmbiguityReason::UnknownNativeCkPrecedence);
                assert_eq!(result.candidates.len(), 2);
                for (id, spelling) in [(one, "Meshes/Item.nif"), (two, r"meshes\item.nif")] {
                    assert!(result.candidates.iter().any(|c| matches!(&c.origin,
                        ResourceOrigin::LooseSource { entry_id, relative_path, .. }
                        if *entry_id == id && relative_path.raw() == spelling)));
                }
            }
            other => panic!("unexpected lookup result: {other:?}"),
        }
    }
}

#[test]
fn exact_case_lookup_distinguishes_disk_variants_when_the_volume_can_store_both() {
    use std::fs::OpenOptions;
    use std::io::{ErrorKind, Write};

    let dir = TempTestDir::new("case_variants");
    let upper = dir.write_file("Meshes/Item.nif", b"upper");
    let lower = upper.with_file_name("item.nif");
    let lower_bytes: Option<&[u8]> =
        match OpenOptions::new().write(true).create_new(true).open(&lower) {
            Ok(mut file) => {
                file.write_all(b"lower").unwrap();
                Some(b"lower")
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => None,
            Err(error) => panic!("could not create case variant: {error}"),
        };

    let mut cat = catalog(EXACT);
    cat.add_loose_directory_root(
        dir.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );
    for (name, bytes) in [
        ("Meshes/Item.nif", Some(b"upper".as_slice())),
        ("Meshes/item.nif", lower_bytes),
        ("Meshes/ITEM.nif", None),
    ] {
        let outcome = cat.resolve(&request(name, EXACT)).unwrap();
        match (outcome, bytes) {
            (ResourceLookupOutcome::Found(found), Some(bytes)) => {
                assert_eq!(found.candidate_count, 1);
                assert_eq!(
                    cat.read_resolved(&found, ReadOptions::default(), None)
                        .unwrap(),
                    bytes
                );
            }
            (ResourceLookupOutcome::NotFound(_), None) => (),
            (outcome, _) => panic!("unexpected exact-case lookup for {name}: {outcome:?}"),
        }
    }
}

#[cfg(unix)]
#[test]
fn preview_distinguishes_replaced_loose_files_and_reresolves_the_new_bytes() {
    use ck_io::StaleReason;
    use std::fs::{self, File};

    let dir = TempTestDir::new("preview_identity");
    let path = dir.write_file("Meshes/Item.nif", b"one");
    let next = dir.write_file("Meshes/Next.nif", b"two");
    let old_time = fs::metadata(&path).unwrap().modified().unwrap();
    File::options()
        .write(true)
        .open(&next)
        .unwrap()
        .set_modified(old_time)
        .unwrap();
    assert_eq!(fs::metadata(&next).unwrap().modified().unwrap(), old_time);

    let mut cat = catalog(EXACT);
    cat.add_loose_directory_root(
        dir.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );
    let req = request("Meshes/Item.nif", EXACT);
    let ResourceLookupOutcome::Found(old) = cat.resolve(&req).unwrap() else {
        panic!("missing original")
    };
    cat.verify_resolution(&old, false).unwrap();
    assert_eq!(
        cat.read_resolved(&old, ReadOptions::default(), None)
            .unwrap(),
        b"one"
    );
    fs::rename(next, &path).unwrap();
    let replaced = |error| {
        matches!(
            error,
            ResourceErrorKind::SourceIo(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                ..
            })
        )
    };
    assert!(replaced(
        cat.verify_resolution(&old, false).unwrap_err().kind
    ));
    for verify_stamp in [true, false] {
        let options = ReadOptions {
            strict_publication: false,
            verify_stamp,
        };
        assert!(replaced(
            cat.read_resolved(&old, options, None).unwrap_err().kind
        ));
    }
    let ResourceLookupOutcome::Found(new) = cat.resolve(&req).unwrap() else {
        panic!("missing replacement")
    };
    assert_eq!(
        cat.read_resolved(&new, ReadOptions::default(), None)
            .unwrap(),
        b"two"
    );
    assert!(matches!(
        cat.verify_resolution(&new, true).unwrap_err().kind,
        ResourceErrorKind::SourceIo(SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::HandleReleased,
            ..
        })
    ));
}
