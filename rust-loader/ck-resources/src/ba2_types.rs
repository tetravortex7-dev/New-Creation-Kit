use ck_io::SourceIdentity;

use crate::provider::EntryCompression;
use crate::types::PathPolicyVersion;

pub const BA2_MAGIC: [u8; 4] = *b"BTDX";
pub const BA2_HEADER_SIZE: u64 = 24;
pub const BA2_GNRL_ENTRY_SIZE: u64 = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ba2Version {
    V1,
    V8,
}

impl Ba2Version {
    pub const fn raw(self) -> u32 {
        match self {
            Self::V1 => 1,
            Self::V8 => 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ba2FormatType {
    General,
}

impl Ba2FormatType {
    pub const fn tag(self) -> [u8; 4] {
        match self {
            Self::General => *b"GNRL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ba2SupportPolicy {
    GnrlV1Only,
    GnrlV1AndV8,
}

impl Default for Ba2SupportPolicy {
    fn default() -> Self {
        Self::GnrlV1AndV8
    }
}

impl Ba2SupportPolicy {
    pub const fn accepts_version(self, raw_version: u32) -> Option<Ba2Version> {
        match (self, raw_version) {
            (Self::GnrlV1Only, 1) => Some(Ba2Version::V1),
            (Self::GnrlV1AndV8, 1) => Some(Ba2Version::V1),
            (Self::GnrlV1AndV8, 8) => Some(Ba2Version::V8),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ba2VerificationStatus {
    UnverifiedAgainstRealLocalSamples,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ba2ArchiveHeader {
    pub version: Ba2Version,
    pub format: Ba2FormatType,
    pub file_count: u32,
    pub name_table_offset: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ba2EntryMeta {
    pub entry_index: u32,
    pub name_hash: u32,
    pub ext: [u8; 4],
    pub dir_hash: u32,
    pub flags: u32,
    pub data_offset: u64,
    pub packed_size: u32,
    pub unpacked_size: u32,
    pub sentinel: u32,
    pub canonical_name_offset: u32,
    pub canonical_name_len: u16,
    pub raw_name_offset: u32,
    pub raw_name_len: u16,
}

impl Ba2EntryMeta {
    pub const fn stored_len(&self) -> u64 {
        if self.packed_size == 0 {
            self.unpacked_size as u64
        } else {
            self.packed_size as u64
        }
    }

    pub const fn logical_len(&self) -> u64 {
        self.unpacked_size as u64
    }

    pub const fn compression(&self) -> EntryCompression {
        if self.packed_size == 0 {
            EntryCompression::Uncompressed
        } else {
            EntryCompression::Zlib {
                unpacked_len: self.unpacked_size as u64,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ba2ArchiveInfo {
    pub archive_name: String,
    pub header: Ba2ArchiveHeader,
    pub verification_status: Ba2VerificationStatus,
    pub path_policy: PathPolicyVersion,
    pub entry_count: u32,
    pub source_identity: SourceIdentity,
}
