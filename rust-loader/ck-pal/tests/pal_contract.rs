use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ck_pal::{
    inspect_file_handle, inspect_path, open_read_only, read_at_once, PalErrorKind, ShareMode,
    StorageLocality,
};

static NEXT_DIR_ID: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_DIR_ID.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ck_pal_test_{}_{}_{}", label, pid, id));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn file_path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write_file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.file_path(name);
        let mut f = File::create(&p).expect("create fixture");
        f.write_all(bytes).expect("write fixture");
        f.sync_all().expect("sync fixture");
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn open_autonomous_records_identity_and_excludes_writers_and_delete() {
    let dir = TempDir::new("autonomous");
    let data = b"TES4_SAMPLE_CONTENT_FOR_CK_PAL_TESTS";
    let path = dir.write_file("sample.esm", data);

    let (file, snap) = open_read_only(&path, ShareMode::AutonomousReadOnly).expect("open");
    assert!(snap.is_regular_disk_file);
    assert!(!snap.is_reparse_point);
    assert_eq!(snap.byte_len, data.len() as u64);
    assert!(snap.link_count >= 1);

    let handle_snap = inspect_file_handle(&file).expect("inspect handle");
    assert_eq!(snap, handle_snap);

    let path_snap = inspect_path(&path).expect("inspect path while open");
    assert_eq!(snap, path_snap);

    let (second_reader, second_snap) =
        open_read_only(&path, ShareMode::AutonomousReadOnly).expect("concurrent reader");
    assert_eq!(snap, second_snap);

    #[cfg(windows)]
    {
        assert_eq!(snap.storage_locality, StorageLocality::LocalFixedDisk);
        assert!(snap.identity.volume_serial != 0);
        assert!(snap.identity.has_strong_file_id());

        let write_attempt = OpenOptions::new().write(true).open(&path);
        assert!(write_attempt.is_err());
        let err = ck_pal::PalError::from_io_error(&write_attempt.unwrap_err());
        assert_eq!(err.kind, PalErrorKind::SharingViolation);

        let remove_attempt = fs::remove_file(&path);
        assert!(remove_attempt.is_err());

        let rename_attempt = fs::rename(&path, dir.file_path("renamed.esm"));
        assert!(rename_attempt.is_err());
    }

    let mut buf = [0u8; 10];
    let n = read_at_once(&file, 5, &mut buf).expect("positional read");
    assert_eq!(n, 10);
    assert_eq!(&buf, &data[5..15]);

    assert_eq!(read_at_once(&file, 0, &mut []).expect("zero read"), 0);
    assert_eq!(
        read_at_once(&file, data.len() as u64, &mut buf).expect("eof read"),
        0
    );

    drop(second_reader);
    drop(file);

    let mut reopened_write = OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("write after handle release");
    reopened_write.write_all(b"OK").expect("write");
    drop(reopened_write);
    fs::remove_file(&path).expect("delete after handle release");
}

#[test]
fn inspect_path_does_not_hold_handle_and_detects_same_len_same_mtime_replacement() {
    let dir = TempDir::new("replace");
    let path = dir.write_file("target.esp", &[0xAAu8; 128]);
    let orig_mtime = fs::metadata(&path)
        .expect("meta")
        .modified()
        .expect("mtime");

    let snap_a = inspect_path(&path).expect("inspect A");

    let moved_a = dir.file_path("moved_a.esp");
    fs::rename(&path, &moved_a).expect("rename A immediately after inspect_path");

    let mut file_b = File::create(&path).expect("create B");
    file_b.write_all(&[0xBBu8; 128]).expect("write B");
    file_b.set_modified(orig_mtime).expect("match exact mtime");
    file_b.sync_all().expect("sync B");
    drop(file_b);

    let snap_b = inspect_path(&path).expect("inspect B");
    assert_eq!(snap_a.byte_len, snap_b.byte_len);
    assert!(snap_a.same_modified_time(snap_b.modified));

    #[cfg(any(unix, windows))]
    {
        assert!(!snap_a.identity.same_object(&snap_b.identity));
        assert!(!snap_a.same_object_and_metadata(&snap_b));
    }

    let _ = fs::remove_file(&moved_a);
}

#[test]
fn missing_and_directory_paths_fail_closed() {
    let dir = TempDir::new("errors");
    let missing = dir.file_path("does_not_exist.esp");

    let open_err = open_read_only(&missing, ShareMode::AutonomousReadOnly).unwrap_err();
    assert_eq!(open_err.kind, PalErrorKind::NotFound);

    let inspect_err = inspect_path(&missing).unwrap_err();
    assert_eq!(inspect_err.kind, PalErrorKind::NotFound);

    let dir_err = open_read_only(Path::new(&dir.path), ShareMode::AutonomousReadOnly).unwrap_err();
    assert!(matches!(
        dir_err.kind,
        PalErrorKind::DirectoryNotAllowed | PalErrorKind::PermissionDenied
    ));
}

#[cfg(unix)]
#[test]
fn unix_descriptor_observes_device_inode_and_live_link_count_without_promoting_trust() {
    use std::os::unix::fs::MetadataExt;

    let dir = TempDir::new("unix_links");
    let path = dir.write_file("first.esp", b"preview");
    let alias = dir.file_path("second.esp");
    let (file, first) = open_read_only(&path, ShareMode::AutonomousReadOnly).unwrap();
    let meta = file.metadata().unwrap();
    assert_eq!(first.identity.volume_serial, meta.dev());
    assert_eq!(first.identity.file_index_64, meta.ino());
    assert_eq!(first.identity.volume_serial_32, 0);
    assert_eq!(first.identity.file_id_128, None);
    assert_eq!(first.storage_locality, StorageLocality::Unknown);
    assert_eq!(first.link_count, 1);
    fs::hard_link(&path, &alias).unwrap();
    let via_alias = inspect_path(&alias).unwrap();
    assert!(first.identity.same_object(&via_alias.identity));
    assert_eq!(via_alias.link_count, 2);
    fs::remove_file(&path).unwrap();
    assert_eq!(inspect_file_handle(&file).unwrap().link_count, 1);
    fs::remove_file(&alias).unwrap();
    let detached = inspect_file_handle(&file).unwrap();
    assert!(first.identity.same_object(&detached.identity));
    assert_eq!(detached.link_count, 0);
}
