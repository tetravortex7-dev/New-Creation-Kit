#![forbid(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::types::{
    DescriptorSnapshot, FileIdentity, FileTimestamp, PalError, PalErrorKind, ShareMode,
    StorageLocality,
};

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

    Ok(DescriptorSnapshot {
        identity: FileIdentity {
            volume_serial: 0,
            volume_serial_32: 0,
            file_index_64: 0,
            file_id_128: None,
        },
        byte_len: meta.len(),
        modified,
        file_attributes: 0,
        link_count: 1,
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
