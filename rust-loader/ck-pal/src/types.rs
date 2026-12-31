#![forbid(unsafe_code)]

use std::fmt;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShareMode {
    AutonomousReadOnly,
    SharedAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageLocality {
    LocalFixedDisk,
    Remote,
    RemovableOrOther,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileTimestamp {
    WindowsFileTime100ns(u64),
    UnixNanos { secs: i64, nanos: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub volume_serial: u64,
    pub volume_serial_32: u32,
    pub file_index_64: u64,
    pub file_id_128: Option<[u8; 16]>,
}

impl FileIdentity {
    pub const fn same_object(&self, other: &Self) -> bool {
        if self.volume_serial != other.volume_serial
            || self.volume_serial_32 != other.volume_serial_32
            || self.file_index_64 != other.file_index_64
        {
            return false;
        }
        match (self.file_id_128, other.file_id_128) {
            (Some(a), Some(b)) => {
                let mut i = 0;
                while i < 16 {
                    if a[i] != b[i] {
                        return false;
                    }
                    i += 1;
                }
                true
            }
            (None, None) => true,
            _ => false,
        }
    }

    pub const fn has_strong_file_id(&self) -> bool {
        self.file_id_128.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DescriptorSnapshot {
    pub identity: FileIdentity,
    pub byte_len: u64,
    pub modified: FileTimestamp,
    pub file_attributes: u32,
    pub link_count: u32,
    pub is_regular_disk_file: bool,
    pub storage_locality: StorageLocality,
    pub is_reparse_point: bool,
    pub is_readonly_attr: bool,
}

impl DescriptorSnapshot {
    pub const fn same_object_and_metadata(&self, other: &Self) -> bool {
        self.identity.same_object(&other.identity)
            && self.byte_len == other.byte_len
            && self.same_modified_time(other.modified)
    }

    pub const fn same_modified_time(&self, other: FileTimestamp) -> bool {
        match (self.modified, other) {
            (FileTimestamp::WindowsFileTime100ns(a), FileTimestamp::WindowsFileTime100ns(b)) => {
                a == b
            }
            (
                FileTimestamp::UnixNanos {
                    secs: s1,
                    nanos: n1,
                },
                FileTimestamp::UnixNanos {
                    secs: s2,
                    nanos: n2,
                },
            ) => s1 == s2 && n1 == n2,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PalErrorKind {
    NotFound,
    PermissionDenied,
    SharingViolation,
    Interrupted,
    NotRegularDiskFile,
    DirectoryNotAllowed,
    InvalidHandle,
    IdentityUnavailable,
    UnexpectedOsError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalError {
    pub kind: PalErrorKind,
    pub os_code: Option<i32>,
}

impl PalError {
    pub const fn new(kind: PalErrorKind, os_code: Option<i32>) -> Self {
        Self { kind, os_code }
    }

    pub fn from_io_error(err: &io::Error) -> Self {
        let os_code = err.raw_os_error();
        let kind = match os_code {
            #[cfg(not(target_os = "linux"))]
            Some(32) | Some(33) => PalErrorKind::SharingViolation,
            _ => match err.kind() {
                io::ErrorKind::NotFound => PalErrorKind::NotFound,
                io::ErrorKind::PermissionDenied => PalErrorKind::PermissionDenied,
                io::ErrorKind::Interrupted => PalErrorKind::Interrupted,
                _ => PalErrorKind::UnexpectedOsError,
            },
        };
        Self { kind, os_code }
    }
}

impl fmt::Display for PalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.os_code {
            Some(code) => write!(f, "{:?} (os error {})", self.kind, code),
            None => write!(f, "{:?}", self.kind),
        }
    }
}

impl std::error::Error for PalError {}
