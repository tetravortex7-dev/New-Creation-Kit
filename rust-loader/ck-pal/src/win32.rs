#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::mem::{size_of, zeroed};
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use crate::types::{
    DescriptorSnapshot, FileIdentity, FileTimestamp, PalError, PalErrorKind, ShareMode,
};

const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_SHARE_WRITE: u32 = 0x0000_0002;
const FILE_SHARE_DELETE: u32 = 0x0000_0004;
const FILE_READ_ATTRIBUTES: u32 = 0x0000_0080;

const FILE_TYPE_UNKNOWN: u32 = 0x0000;
const FILE_TYPE_DISK: u32 = 0x0001;

const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0000_0010;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;

const FILE_ID_INFO_CLASS: u32 = 18;

const ERROR_INVALID_FUNCTION: u32 = 1;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_SHARING_VIOLATION: u32 = 32;
const ERROR_LOCK_VIOLATION: u32 = 33;
const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_INVALID_PARAMETER: u32 = 87;

const MAX_READ_CHUNK: usize = 0x7FFF_FFFF;

#[repr(C)]
#[derive(Clone, Copy)]
struct FileTime {
    low_date_time: u32,
    high_date_time: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ByHandleFileInformation {
    file_attributes: u32,
    creation_time: FileTime,
    last_access_time: FileTime,
    last_write_time: FileTime,
    volume_serial_number: u32,
    file_size_high: u32,
    file_size_low: u32,
    number_of_links: u32,
    file_index_high: u32,
    file_index_low: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FileIdInfo {
    volume_serial_number: u64,
    file_id: [u8; 16],
}

const _: () = assert!(size_of::<FileTime>() == 8);
const _: () = assert!(size_of::<ByHandleFileInformation>() == 52);
const _: () = assert!(size_of::<FileIdInfo>() == 24);

#[link(name = "kernel32")]
extern "system" {
    fn GetFileType(file: *mut c_void) -> u32;
    fn GetFileInformationByHandle(file: *mut c_void, info: *mut ByHandleFileInformation) -> i32;
    fn GetFileInformationByHandleEx(
        file: *mut c_void,
        info_class: u32,
        info: *mut c_void,
        buffer_size: u32,
    ) -> i32;
    fn GetLastError() -> u32;
    fn SetLastError(err: u32);
}

fn map_win32_error(code: u32) -> PalError {
    let kind = match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => PalErrorKind::NotFound,
        ERROR_ACCESS_DENIED => PalErrorKind::PermissionDenied,
        ERROR_INVALID_HANDLE => PalErrorKind::InvalidHandle,
        ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION => PalErrorKind::SharingViolation,
        _ => PalErrorKind::UnexpectedOsError,
    };
    PalError::new(kind, i32::try_from(code).ok())
}

fn combine_u64(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | (low as u64)
}

fn share_flags(mode: ShareMode) -> u32 {
    match mode {
        ShareMode::AutonomousReadOnly => FILE_SHARE_READ,
        ShareMode::SharedAll => FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    }
}

pub fn inspect_file_handle(file: &File) -> Result<DescriptorSnapshot, PalError> {
    let raw = file.as_raw_handle();
    let invalid_handle = (-1isize) as *mut c_void;
    if raw.is_null() || raw == invalid_handle {
        return Err(PalError::new(PalErrorKind::InvalidHandle, None));
    }

    let file_type = unsafe {
        SetLastError(0);
        GetFileType(raw)
    };
    if file_type == FILE_TYPE_UNKNOWN {
        let err = unsafe { GetLastError() };
        if err != 0 {
            return Err(map_win32_error(err));
        }
        return Err(PalError::new(PalErrorKind::NotRegularDiskFile, None));
    }
    if file_type != FILE_TYPE_DISK {
        return Err(PalError::new(PalErrorKind::NotRegularDiskFile, None));
    }

    let mut by_handle: ByHandleFileInformation = unsafe { zeroed() };
    let ok = unsafe { GetFileInformationByHandle(raw, &mut by_handle) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        return Err(map_win32_error(err));
    }

    if (by_handle.file_attributes & FILE_ATTRIBUTE_DIRECTORY) != 0 {
        return Err(PalError::new(PalErrorKind::DirectoryNotAllowed, None));
    }

    let mut id_info: FileIdInfo = unsafe { zeroed() };
    let id_ok = unsafe {
        GetFileInformationByHandleEx(
            raw,
            FILE_ID_INFO_CLASS,
            (&mut id_info as *mut FileIdInfo).cast::<c_void>(),
            size_of::<FileIdInfo>() as u32,
        )
    };

    let (volume_serial, file_id_128) = if id_ok != 0 {
        (id_info.volume_serial_number, Some(id_info.file_id))
    } else {
        let err = unsafe { GetLastError() };
        match err {
            ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED | ERROR_INVALID_PARAMETER => {
                (by_handle.volume_serial_number as u64, None)
            }
            _ => return Err(map_win32_error(err)),
        }
    };

    let byte_len = combine_u64(by_handle.file_size_high, by_handle.file_size_low);
    let file_index_64 = combine_u64(by_handle.file_index_high, by_handle.file_index_low);
    let mtime_100ns = combine_u64(
        by_handle.last_write_time.high_date_time,
        by_handle.last_write_time.low_date_time,
    );

    Ok(DescriptorSnapshot {
        identity: FileIdentity {
            volume_serial,
            volume_serial_32: by_handle.volume_serial_number,
            file_index_64,
            file_id_128,
        },
        byte_len,
        modified: FileTimestamp::WindowsFileTime100ns(mtime_100ns),
        file_attributes: by_handle.file_attributes,
        link_count: by_handle.number_of_links,
        is_regular_disk_file: true,
        is_reparse_point: (by_handle.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0,
        is_readonly_attr: (by_handle.file_attributes & FILE_ATTRIBUTE_READONLY) != 0,
    })
}

pub fn open_read_only(
    path: &Path,
    share_mode: ShareMode,
) -> Result<(File, DescriptorSnapshot), PalError> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(share_flags(share_mode))
        .open(path)
        .map_err(|e| PalError::from_io_error(&e))?;
    let snapshot = inspect_file_handle(&file)?;
    Ok((file, snapshot))
}

pub fn inspect_path(path: &Path) -> Result<DescriptorSnapshot, PalError> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(path)
        .map_err(|e| PalError::from_io_error(&e))?;
    let snapshot = inspect_file_handle(&file)?;
    drop(file);
    Ok(snapshot)
}

pub fn read_at_once(file: &File, offset: u64, dst: &mut [u8]) -> Result<usize, PalError> {
    if dst.is_empty() {
        return Ok(0);
    }
    let chunk_len = dst.len().min(MAX_READ_CHUNK);
    file.seek_read(&mut dst[..chunk_len], offset)
        .map_err(|e| PalError::from_io_error(&e))
}
