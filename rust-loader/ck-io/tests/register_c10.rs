#![cfg(target_os = "linux")]

use ck_io::{
    prepare_reusable_source, snapshot_coherent_within_budget, snapshot_source_within_budget,
    validate_for_publication, ByteSource, CancelToken, FileSource, ImmutabilityGuarantee,
    MemorySource, PalError, PalErrorKind, ReusePolicy, ShareMode, SnapshotCoherence, SourceError,
    SourceGeneration, SourceIdentity, StaleReason, StorageLocality, UnprovenReason,
    SNAPSHOT_CHUNK_BYTES,
};
use std::cell::Cell;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{symlink, DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

const OPEN: SourceGeneration = SourceGeneration::new(13);
const COPY: SourceGeneration = SourceGeneration::new(17);
const SIZE: usize = SNAPSHOT_CHUNK_BYTES + 37;
const LIMIT: u64 = SIZE as u64;
const UNKNOWN: UnprovenReason = UnprovenReason::NonLocalOrUnknownStorage {
    locality: StorageLocality::Unknown,
};

struct Fixture(PathBuf);

impl Fixture {
    fn new(base: &Path, label: &str) -> Self {
        let dir = base.join(format!("nck-c10-{}-{label}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let fixture = Self(dir);
        let mut file = File::create_new(fixture.path()).unwrap();
        file.write_all(&vec![0x41; SIZE]).unwrap();
        file.sync_all().unwrap();
        fixture
    }

    fn local(label: &str) -> Self {
        Self::new(&std::env::temp_dir(), label)
    }
    fn path(&self) -> PathBuf {
        self.0.join("source.esp")
    }
    fn open(&self) -> FileSource {
        FileSource::open_autonomous(self.path(), OPEN).unwrap()
    }
    fn unchanged(&self) {
        assert_eq!(fs::read(self.path()).unwrap(), vec![0x41; SIZE]);
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 1);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}

fn refusal(generation: SourceGeneration) -> SourceError {
    SourceError::ImmutabilityUnproven {
        reason: UNKNOWN,
        generation,
    }
}

fn strict(source: &impl ByteSource) -> SourceError {
    snapshot_coherent_within_budget(source, LIMIT, COPY, None).unwrap_err()
}

struct DuringRead<'a, F> {
    file: &'a FileSource,
    action: Cell<Option<F>>,
    calls: Cell<usize>,
}

impl<'a, F: FnOnce()> DuringRead<'a, F> {
    fn new(file: &'a FileSource, action: F) -> Self {
        Self {
            file,
            action: Cell::new(Some(action)),
            calls: Cell::new(0),
        }
    }

    fn preview(&self) -> Result<MemorySource, SourceError> {
        assert_eq!(strict(self), refusal(OPEN));
        assert_eq!(self.calls.get(), 0);
        let result = snapshot_source_within_budget(self, LIMIT, COPY, None);
        assert!(self.calls.get() > 0);
        assert!(self.action.take().is_none());
        result
    }
}

impl<F: FnOnce()> ByteSource for DuringRead<'_, F> {
    fn len(&self) -> u64 {
        self.file.len()
    }
    fn identity(&self) -> &SourceIdentity {
        self.file.identity()
    }
    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.file.guarantee()
    }
    fn ensure_open(&self) -> Result<(), SourceError> {
        self.file.ensure_open()
    }
    fn validate_handle(&self) -> Result<(), SourceError> {
        self.file.validate_handle()
    }
    fn validate_path_target(&self) -> Result<(), SourceError> {
        self.file.validate_path_target()
    }
    fn validate_publication_coherence(&self) -> Result<(), SourceError> {
        self.file.validate_publication_coherence()
    }
    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let n = self.file.read_some_at(offset, dst)?;
        self.calls.set(self.calls.get() + 1);
        if let Some(action) = self.action.take() {
            action()
        }
        Ok(n)
    }
}

fn stale(reason: StaleReason) -> SourceError {
    SourceError::StaleSource {
        reason,
        generation: OPEN,
    }
}

#[test]
fn autonomous_reader_does_not_exclude_writers_or_certify_a_matching_digest() {
    let f = Fixture::local("writers");
    let writer = || OpenOptions::new().write(true).open(f.path()).unwrap();
    let prior = writer();
    let source = f.open();
    let after = writer();
    let snapshot = source.file_identity().snapshot;
    for handle in [prior, after] {
        let meta = handle.metadata().unwrap();
        assert_eq!(
            (meta.dev(), meta.ino()),
            (
                snapshot.identity.volume_serial,
                snapshot.identity.file_index_64
            )
        );
    }
    assert_eq!(snapshot.link_count, 1);
    assert_eq!(snapshot.storage_locality, StorageLocality::Unknown);
    assert!(!snapshot.identity.has_strong_file_id());
    assert_eq!(validate_for_publication(&source), Err(refusal(OPEN)));
    assert_eq!(strict(&source), refusal(OPEN));
    assert_eq!(
        prepare_reusable_source(
            &source,
            ReusePolicy::RequireGuaranteeOrFailClosed,
            COPY,
            None
        )
        .unwrap_err(),
        refusal(OPEN)
    );
    let preview = snapshot_source_within_budget(&source, LIMIT, COPY, None).unwrap();
    assert_eq!(preview.as_slice(), vec![0x41; SIZE]);
    assert_eq!(
        preview.identity().file_identity(),
        Some(source.file_identity())
    );
    assert_ne!(
        preview.identity().instance_id(),
        source.identity().instance_id()
    );
    assert_eq!(
        preview.snapshot_coherence(),
        SnapshotCoherence::UnprovenOrigin { reason: UNKNOWN }
    );
    assert_eq!(strict(&preview), refusal(COPY));
    let again =
        snapshot_source_within_budget(&preview, LIMIT, SourceGeneration::new(18), None).unwrap();
    assert_eq!(
        validate_for_publication(&again),
        Err(refusal(SourceGeneration::new(18)))
    );
    #[cfg(target_env = "gnu")]
    {
        let digest = ck_io::sha256(preview.as_slice()).unwrap();
        assert_eq!(Some(digest), ck_io::sha256(&fs::read(f.path()).unwrap()));
        let hex = digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert_eq!(
            hex,
            "f68f452036a9b070d68a7976071f18beec52469b980a3e909c3a258958dae0ab"
        );
        println!("preview bytes={SIZE} sha256={hex}");
    }
    let shared = FileSource::open_with_share_mode(f.path(), ShareMode::SharedAll, OPEN).unwrap();
    assert_eq!(
        strict(&shared),
        SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            generation: OPEN
        }
    );
    f.unchanged();
}

#[test]
fn replacement_same_length_and_timestamp_during_copy_is_stale() {
    let f = Fixture::local("replace");
    let source = f.open();
    let original = f.0.join("original");
    let mtime = fs::metadata(f.path()).unwrap().modified().unwrap();
    let attempt = DuringRead::new(&source, || {
        fs::rename(f.path(), &original).unwrap();
        let mut fresh = File::create_new(f.path()).unwrap();
        fresh.write_all(&vec![0x42; SIZE]).unwrap();
        fresh.set_modified(mtime).unwrap();
        fresh.sync_all().unwrap();
    });
    assert_eq!(
        attempt.preview().unwrap_err(),
        stale(StaleReason::PathTargetReplaced)
    );
    source.validate_handle().unwrap();
    assert_eq!(strict(&source), stale(StaleReason::PathTargetReplaced));
    assert_eq!(fs::metadata(f.path()).unwrap().modified().unwrap(), mtime);
    assert_eq!(fs::read(original).unwrap(), vec![0x41; SIZE]);
    assert_eq!(fs::read(f.path()).unwrap(), vec![0x42; SIZE]);
    assert_eq!(strict(&f.open()), refusal(OPEN));
}

#[test]
fn truncate_during_copy_discards_partial_bytes() {
    let f = Fixture::local("short");
    let source = f.open();
    let attempt = DuringRead::new(&source, || {
        OpenOptions::new()
            .write(true)
            .open(f.path())
            .unwrap()
            .set_len(29)
            .unwrap();
    });
    let expected = stale(StaleReason::Truncated {
        recorded_len: LIMIT,
        actual_len: 29,
    });
    assert_eq!(attempt.preview().unwrap_err(), expected);
    assert_eq!(strict(&source), expected);
    assert_eq!(fs::read(f.path()).unwrap(), vec![0x41; 29]);
    assert_eq!(strict(&f.open()), refusal(OPEN));
}

#[test]
fn link_count_transition_at_fixed_target_rejects_preview_in_both_directions() {
    let f = Fixture::local("links");
    let alias = f.0.join("alias.esp");
    let one = f.open();
    let add = DuringRead::new(&one, || fs::hard_link(f.path(), &alias).unwrap());
    let added = stale(StaleReason::LinkCountChanged {
        recorded: 1,
        actual: 2,
    });
    assert_eq!(add.preview().unwrap_err(), added);
    assert_eq!(strict(&one), added);
    let two = f.open();
    assert_eq!(two.file_identity().snapshot.link_count, 2);
    assert_eq!(strict(&two), refusal(OPEN));
    let remove = DuringRead::new(&two, || fs::remove_file(&alias).unwrap());
    let removed = stale(StaleReason::LinkCountChanged {
        recorded: 2,
        actual: 1,
    });
    assert_eq!(remove.preview().unwrap_err(), removed);
    assert_eq!(strict(&two), removed);
    assert_eq!(strict(&one), refusal(OPEN));
    f.unchanged();
}

#[test]
fn torn_preview_with_restored_mtime_and_same_inode_never_publishes() {
    let f = Fixture::local("torn");
    let source = f.open();
    let mtime = fs::metadata(f.path()).unwrap().modified().unwrap();
    let attempt = DuringRead::new(&source, || {
        let mut file = OpenOptions::new().write(true).open(f.path()).unwrap();
        file.write_all(&vec![0x42; SIZE]).unwrap();
        file.set_modified(mtime).unwrap();
        file.sync_all().unwrap();
    });
    let preview = attempt.preview().unwrap();
    assert!(attempt.calls.get() >= 2);
    assert_eq!(preview.as_slice()[0], 0x41);
    assert_eq!(preview.as_slice()[SIZE - 1], 0x42);
    assert_eq!(fs::read(f.path()).unwrap(), vec![0x42; SIZE]);
    assert_eq!(strict(&source), refusal(OPEN));
    assert_eq!(validate_for_publication(&preview), Err(refusal(COPY)));
    assert_eq!(strict(&preview.try_clone().unwrap()), refusal(COPY));
}

#[test]
fn changed_ancestor_with_matching_target_cannot_supply_mount_binding() {
    let f = Fixture::local("ancestor");
    let dir = f.0.join("parent");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Test.esp");
    fs::rename(f.path(), &path).unwrap();
    let source = FileSource::open_autonomous(&path, OPEN).unwrap();
    let moved = f.0.join("moved");
    let attempt = DuringRead::new(&source, || {
        fs::rename(&dir, &moved).unwrap();
        symlink(&moved, &dir).unwrap();
    });
    let preview = attempt.preview().unwrap();
    assert_eq!(preview.as_slice(), vec![0x41; SIZE]);
    assert_eq!(strict(&preview), refusal(COPY));
    assert_eq!(strict(&source), refusal(OPEN));
    assert_eq!(
        strict(&FileSource::open_autonomous(&path, OPEN).unwrap()),
        refusal(OPEN)
    );
    assert_eq!(fs::read(path).unwrap(), vec![0x41; SIZE]);
}

#[test]
#[ignore = "requires TMPDIR and NCK_C10_SECOND_ROOT on different writable filesystems"]
fn cross_filesystem_ancestor_retarget_during_copy() {
    let first = Fixture::local("first");
    let other = Fixture::new(
        &PathBuf::from(std::env::var_os("NCK_C10_SECOND_ROOT").unwrap()),
        "second",
    );
    let a = fs::metadata(first.path()).unwrap().dev();
    let b = fs::metadata(other.path()).unwrap().dev();
    assert_ne!(a, b);
    println!("distinct devices {a} and {b}");
    let route = first.0.join("route");
    symlink(&first.0, &route).unwrap();
    let path = route.join("source.esp");
    let source = FileSource::open_autonomous(&path, OPEN).unwrap();
    let attempt = DuringRead::new(&source, || {
        let next = first.0.join("next");
        symlink(&other.0, &next).unwrap();
        fs::rename(next, &route).unwrap();
    });
    assert_eq!(
        attempt.preview().unwrap_err(),
        stale(StaleReason::PathTargetReplaced)
    );
    assert_eq!(strict(&source), stale(StaleReason::PathTargetReplaced));
    let current = FileSource::open_autonomous(&path, OPEN).unwrap();
    assert_eq!(current.file_identity().snapshot.identity.volume_serial, b);
    assert_eq!(strict(&current), refusal(OPEN));
    fs::remove_file(route).unwrap();
    first.unchanged();
    other.unchanged();
}

#[test]
fn owned_memory_verified_copy_is_bounded_cancellable_and_independent() {
    let source = MemorySource::from_vec(vec![0x41; SIZE], OPEN);
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        snapshot_coherent_within_budget(&source, LIMIT, COPY, Some(&cancel)),
        Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0
        })
    ));
    assert!(matches!(
        snapshot_coherent_within_budget(&source, LIMIT - 1, COPY, None),
        Err(SourceError::BudgetExceeded {
            requested: LIMIT,
            ..
        })
    ));
    let copy = snapshot_coherent_within_budget(&source, LIMIT, COPY, None).unwrap();
    assert_eq!(copy.as_slice(), source.as_slice());
    assert_eq!(copy.backing_capacity(), SIZE);
    assert_eq!(copy.identity().generation(), COPY);
    assert_ne!(
        copy.identity().instance_id(),
        source.identity().instance_id()
    );
    assert!(copy.identity().file_identity().is_none());
    assert_eq!(
        validate_for_publication(&copy),
        Ok(ImmutabilityGuarantee::OwnedImmutableMemory)
    );
}

#[test]
fn linux_errno_does_not_report_windows_sharing_violations() {
    for code in [32, 33] {
        let error = PalError::from_io_error(&std::io::Error::from_raw_os_error(code));
        assert_eq!(error.os_code, Some(code));
        assert_eq!(error.kind, PalErrorKind::UnexpectedOsError);
    }
}

#[test]
fn unlink_during_copy_rejects_a_live_unnamed_descriptor() {
    let f = Fixture::local("detached");
    let source = f.open();
    let attempt = DuringRead::new(&source, || fs::remove_file(f.path()).unwrap());
    assert_eq!(
        attempt.preview().unwrap_err(),
        stale(StaleReason::PathMissing)
    );
    assert_eq!(strict(&source), stale(StaleReason::PathMissing));
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
    let mut bytes = vec![0; SIZE];
    ck_io::read_exact_at(&source, 0, &mut bytes, None).unwrap();
    assert_eq!(bytes, vec![0x41; SIZE]);
}

#[test]
fn preview_budget_and_mid_copy_cancellation_never_issue_a_snapshot() {
    let f = Fixture::local("cancel");
    let source = f.open();
    let cancel = CancelToken::new();
    let attempt = DuringRead::new(&source, || cancel.cancel());
    assert!(matches!(
        snapshot_source_within_budget(&attempt, LIMIT - 1, COPY, None),
        Err(SourceError::BudgetExceeded {
            requested: LIMIT,
            ..
        })
    ));
    assert_eq!(attempt.calls.get(), 0);
    assert!(matches!(
        snapshot_source_within_budget(&attempt, LIMIT, COPY, Some(&cancel)),
        Err(SourceError::Cancelled { .. })
    ));
    assert_eq!(attempt.calls.get(), 1);
    assert_eq!(strict(&source), refusal(OPEN));
    f.unchanged();
}
