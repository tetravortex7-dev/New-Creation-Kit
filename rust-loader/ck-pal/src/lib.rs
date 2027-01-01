#![deny(unsafe_code)]

pub mod types;

#[cfg(windows)]
mod win32;

#[cfg(not(windows))]
mod fallback;

pub use types::{
    DescriptorSnapshot, FileIdentity, FileTimestamp, PalError, PalErrorKind, ShareMode,
    StorageLocality,
};

#[cfg(windows)]
pub use win32::{
    inspect_file_handle, inspect_path, open_directory_identity, open_read_only, read_at_once,
};

#[cfg(not(windows))]
pub use fallback::{
    inspect_file_handle, inspect_path, open_directory_identity, open_read_only, read_at_once,
};

#[cfg(windows)]
pub use win32::sha256;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod linux_digest;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub use linux_digest::sha256;

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
pub fn sha256(_: &[u8]) -> Option<[u8; 32]> {
    None
}
