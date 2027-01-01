#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::mem::{size_of, zeroed};
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use crate::types::{
    DescriptorSnapshot, FileIdentity, FileTimestamp, PalError, PalErrorKind, ShareMode,
    StorageLocality,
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
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

const CLOUD_OR_OFFLINE_ATTR_MASK: u32 =
    FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

const FILE_REMOTE_PROTOCOL_INFO_CLASS: u32 = 13;
const FILE_ID_INFO_CLASS: u32 = 18;

const VOLUME_NAME_GUID: u32 = 0x0000_0001;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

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
const INITIAL_FINAL_PATH_U16: usize = 512;
const MAX_FINAL_PATH_U16: usize = 32_768;
const MAX_VOLUME_ROOT_U16: usize = 128;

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

#[repr(C)]
#[derive(Clone, Copy)]
struct FileRemoteProtocolInfo {
    structure_version: u16,
    structure_size: u16,
    protocol: u32,
    protocol_major_version: u16,
    protocol_minor_version: u16,
    protocol_revision: u16,
    reserved: u16,
    flags: u32,
    generic_reserved: [u32; 8],
    protocol_specific: [u32; 16],
}

const _: () = assert!(size_of::<FileTime>() == 8);
const _: () = assert!(size_of::<ByHandleFileInformation>() == 52);
const _: () = assert!(size_of::<FileIdInfo>() == 24);
const _: () = assert!(size_of::<FileRemoteProtocolInfo>() == 116);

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
    fn GetFinalPathNameByHandleW(
        file: *mut c_void,
        file_path: *mut u16,
        file_path_len: u32,
        flags: u32,
    ) -> u32;
    fn GetDriveTypeW(root_path_name: *const u16) -> u32;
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

fn ascii_eq_ignore_case_u16(slice: &[u16], ascii: &[u8]) -> bool {
    if slice.len() < ascii.len() {
        return false;
    }
    for (i, &b) in ascii.iter().enumerate() {
        let ch = slice[i];
        if ch > 0x7F {
            return false;
        }
        if (ch as u8).to_ascii_lowercase() != b.to_ascii_lowercase() {
            return false;
        }
    }
    true
}

fn extract_volume_guid_root(
    final_path: &[u16],
    out: &mut [u16; MAX_VOLUME_ROOT_U16],
) -> Option<usize> {
    if !ascii_eq_ignore_case_u16(final_path, b"\\\\?\\Volume{") {
        return None;
    }
    let slash_rel = final_path[11..].iter().position(|&c| c == b'\\' as u16)?;
    let slash_idx = 11 + slash_rel;
    if slash_idx < 12 || final_path[slash_idx - 1] != b'}' as u16 {
        return None;
    }
    let root_len = slash_idx + 1;
    if root_len + 1 > MAX_VOLUME_ROOT_U16 {
        return None;
    }
    out[..root_len].copy_from_slice(&final_path[..root_len]);
    out[root_len] = 0;
    Some(root_len)
}

fn probe_storage_locality(raw: *mut c_void, file_attributes: u32) -> StorageLocality {
    if (file_attributes & CLOUD_OR_OFFLINE_ATTR_MASK) != 0 {
        return StorageLocality::Remote;
    }

    let mut remote_info: FileRemoteProtocolInfo = unsafe { zeroed() };
    let remote_ok = unsafe {
        GetFileInformationByHandleEx(
            raw,
            FILE_REMOTE_PROTOCOL_INFO_CLASS,
            (&mut remote_info as *mut FileRemoteProtocolInfo).cast::<c_void>(),
            size_of::<FileRemoteProtocolInfo>() as u32,
        )
    };
    if remote_ok != 0 && remote_info.protocol != 0 {
        return StorageLocality::Remote;
    }

    let mut stack_buf = [0u16; INITIAL_FINAL_PATH_U16];
    let first_len = unsafe {
        GetFinalPathNameByHandleW(
            raw,
            stack_buf.as_mut_ptr(),
            stack_buf.len() as u32,
            VOLUME_NAME_GUID,
        )
    };
    if first_len == 0 {
        return StorageLocality::Unknown;
    }

    let mut heap_buf = Vec::new();
    let final_slice: &[u16] = if (first_len as usize) < stack_buf.len() {
        &stack_buf[..first_len as usize]
    } else {
        let needed = first_len as usize;
        if needed > MAX_FINAL_PATH_U16 {
            return StorageLocality::Unknown;
        }
        if heap_buf.try_reserve_exact(needed).is_err() {
            return StorageLocality::Unknown;
        }
        heap_buf.resize(needed, 0);
        let second_len = unsafe {
            GetFinalPathNameByHandleW(
                raw,
                heap_buf.as_mut_ptr(),
                heap_buf.len() as u32,
                VOLUME_NAME_GUID,
            )
        };
        if second_len == 0 || (second_len as usize) >= heap_buf.len() {
            return StorageLocality::Unknown;
        }
        &heap_buf[..second_len as usize]
    };

    if ascii_eq_ignore_case_u16(final_slice, b"\\\\?\\UNC\\") {
        return StorageLocality::Remote;
    }

    let mut root_buf = [0u16; MAX_VOLUME_ROOT_U16];
    if extract_volume_guid_root(final_slice, &mut root_buf).is_none() {
        return StorageLocality::Unknown;
    }

    let drive_type = unsafe { GetDriveTypeW(root_buf.as_ptr()) };
    match drive_type {
        DRIVE_FIXED => StorageLocality::LocalFixedDisk,
        DRIVE_REMOTE => StorageLocality::Remote,
        DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK => StorageLocality::RemovableOrOther,
        _ => StorageLocality::Unknown,
    }
}

fn handle_identity(
    raw: *mut c_void,
    info: &ByHandleFileInformation,
) -> Result<FileIdentity, PalError> {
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
                (info.volume_serial_number as u64, None)
            }
            _ => return Err(map_win32_error(err)),
        }
    };

    Ok(FileIdentity {
        volume_serial,
        volume_serial_32: info.volume_serial_number,
        file_index_64: combine_u64(info.file_index_high, info.file_index_low),
        file_id_128,
    })
}

pub fn open_directory_identity(path: &Path) -> Result<(File, FileIdentity), PalError> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(0x0200_0000 | 0x0020_0000)
        .open(path)
        .map_err(|e| PalError::from_io_error(&e))?;
    let raw = file.as_raw_handle();
    let mut info: ByHandleFileInformation = unsafe { zeroed() };
    if unsafe { GetFileInformationByHandle(raw, &mut info) } == 0 {
        return Err(map_win32_error(unsafe { GetLastError() }));
    }
    if info.file_attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(PalError::new(PalErrorKind::IdentityUnavailable, None));
    }
    let identity = handle_identity(raw, &info)?;
    if !identity.has_strong_file_id() {
        return Err(PalError::new(PalErrorKind::IdentityUnavailable, None));
    }
    Ok((file, identity))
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

    let identity = handle_identity(raw, &by_handle)?;

    let storage_locality = probe_storage_locality(raw, by_handle.file_attributes);
    let byte_len = combine_u64(by_handle.file_size_high, by_handle.file_size_low);
    let mtime_100ns = combine_u64(
        by_handle.last_write_time.high_date_time,
        by_handle.last_write_time.low_date_time,
    );

    Ok(DescriptorSnapshot {
        identity,
        byte_len,
        modified: FileTimestamp::WindowsFileTime100ns(mtime_100ns),
        file_attributes: by_handle.file_attributes,
        link_count: by_handle.number_of_links,
        is_regular_disk_file: true,
        storage_locality,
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

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptHash(
        algorithm: *mut c_void,
        secret: *const u8,
        secret_len: u32,
        input: *const u8,
        input_len: u32,
        output: *mut u8,
        output_len: u32,
    ) -> i32;
}

pub fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let len = bytes.len().try_into().ok()?;
    let mut digest = [0u8; 32];
    let status = unsafe {
        BCryptHash(
            0x41usize as *mut c_void,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            len,
            digest.as_mut_ptr(),
            32,
        )
    };
    (status >= 0).then_some(digest)
}
