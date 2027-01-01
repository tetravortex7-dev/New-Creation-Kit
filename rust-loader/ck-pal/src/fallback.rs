#![forbid(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::types::{
    DescriptorSnapshot, FileIdentity, FileTimestamp, PalError, PalErrorKind, ShareMode,
    StorageLocality,
};

#[cfg(unix)]
fn descriptor_identity(meta: &std::fs::Metadata) -> Result<(FileIdentity, u32), PalError> {
    use std::os::unix::fs::MetadataExt;
    unix_identity(meta.dev(), meta.ino(), meta.nlink())
}

#[cfg(unix)]
fn unix_identity(device: u64, inode: u64, links: u64) -> Result<(FileIdentity, u32), PalError> {
    let unavailable = || PalError::new(PalErrorKind::IdentityUnavailable, None);
    if inode == 0 {
        return Err(unavailable());
    }
    let link_count = u32::try_from(links).map_err(|_| unavailable())?;
    Ok((
        FileIdentity {
            volume_serial: device,
            volume_serial_32: 0,
            file_index_64: inode,
            file_id_128: None,
        },
        link_count,
    ))
}

#[cfg(not(unix))]
fn descriptor_identity(_: &std::fs::Metadata) -> Result<(FileIdentity, u32), PalError> {
    Err(PalError::new(PalErrorKind::IdentityUnavailable, None))
}

pub fn open_directory_identity(path: &Path) -> Result<(File, FileIdentity), PalError> {
    if !std::fs::symlink_metadata(path)
        .map_err(|e| PalError::from_io_error(&e))?
        .is_dir()
    {
        return Err(PalError::new(PalErrorKind::IdentityUnavailable, None));
    }
    let file = File::open(path).map_err(|e| PalError::from_io_error(&e))?;
    let meta = file.metadata().map_err(|e| PalError::from_io_error(&e))?;
    if !meta.is_dir() {
        return Err(PalError::new(PalErrorKind::IdentityUnavailable, None));
    }
    let (identity, _) = descriptor_identity(&meta)?;
    Ok((file, identity))
}

pub fn inspect_file_handle(file: &File) -> Result<DescriptorSnapshot, PalError> {
    let meta = file.metadata().map_err(|e| PalError::from_io_error(&e))?;
    if meta.is_dir() {
        return Err(PalError::new(PalErrorKind::DirectoryNotAllowed, None));
    }
    if !meta.is_file() {
        return Err(PalError::new(PalErrorKind::NotRegularDiskFile, None));
    }
    let modified = match meta.modified() {
        Ok(ts) => match ts.duration_since(UNIX_EPOCH) {
            Ok(d) => FileTimestamp::UnixNanos {
                secs: i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                nanos: d.subsec_nanos(),
            },
            Err(e) => {
                let d = e.duration();
                FileTimestamp::UnixNanos {
                    secs: -(i64::try_from(d.as_secs()).unwrap_or(i64::MAX)),
                    nanos: d.subsec_nanos(),
                }
            }
        },
        Err(_) => return Err(PalError::new(PalErrorKind::IdentityUnavailable, None)),
    };

    let (identity, link_count) = descriptor_identity(&meta)?;
    Ok(DescriptorSnapshot {
        identity,
        byte_len: meta.len(),
        modified,
        file_attributes: 0,
        link_count,
        is_regular_disk_file: true,
        storage_locality: StorageLocality::Unknown,
        is_reparse_point: false,
        is_readonly_attr: meta.permissions().readonly(),
    })
}

pub fn open_read_only(
    path: &Path,
    _share_mode: ShareMode,
) -> Result<(File, DescriptorSnapshot), PalError> {
    let file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| PalError::from_io_error(&e))?;
    let snapshot = inspect_file_handle(&file)?;
    Ok((file, snapshot))
}

pub fn inspect_path(path: &Path) -> Result<DescriptorSnapshot, PalError> {
    let file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| PalError::from_io_error(&e))?;
    let snapshot = inspect_file_handle(&file)?;
    drop(file);
    Ok(snapshot)
}

#[cfg(unix)]
pub fn read_at_once(file: &File, offset: u64, dst: &mut [u8]) -> Result<usize, PalError> {
    use std::os::unix::fs::FileExt;
    if dst.is_empty() {
        return Ok(0);
    }
    file.read_at(dst, offset)
        .map_err(|e| PalError::from_io_error(&e))
}

#[cfg(not(unix))]
pub fn read_at_once(_file: &File, _offset: u64, _dst: &mut [u8]) -> Result<usize, PalError> {
    Err(PalError::new(PalErrorKind::UnexpectedOsError, None))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn unix_observation_requires_a_nonzero_inode_and_a_representable_link_count() {
        assert_eq!(
            unix_identity(0, 0, 1).unwrap_err().kind,
            PalErrorKind::IdentityUnavailable
        );
        assert_eq!(
            unix_identity(0, 1, u64::from(u32::MAX) + 1)
                .unwrap_err()
                .kind,
            PalErrorKind::IdentityUnavailable
        );
        let (first, links) = unix_identity(0, 1, 0).unwrap();
        assert_eq!(links, 0);
        let (second, links) = unix_identity(1 << 32, 1, u64::from(u32::MAX)).unwrap();
        assert_eq!(links, u32::MAX);
        assert!(!first.same_object(&second));
        assert!(!second.has_strong_file_id());
    }
}
