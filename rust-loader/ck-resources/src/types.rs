use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use crate::error::{PathError, ResourceError, ResourceErrorKind};

static NEXT_CATALOG_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CatalogInstanceId(u64);

impl CatalogInstanceId {
    pub fn allocate() -> Self {
        Self(NEXT_CATALOG_INSTANCE_ID.fetch_add(1, AtomicOrdering::Relaxed))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

pub const DEFAULT_MAX_PATH_BYTES: usize = 512;
pub const DEFAULT_MAX_ARCHIVE_ENTRIES: u32 = 500_000;
pub const DEFAULT_MAX_READ_BYTES: u64 = 64 * 1024 * 1024;
pub const DEFAULT_INDEX_WINDOW_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathPolicyVersion {
    AsciiCaseInsensitiveBackslashV1,
    ExactAsciiBackslashV1,
}

#[derive(Debug, Clone)]
pub struct ResourcePath {
    raw: String,
    canonical: String,
    policy: PathPolicyVersion,
}

impl ResourcePath {
    pub fn parse(raw: &str, policy: PathPolicyVersion) -> Result<Self, PathError> {
        Self::parse_bytes_with_limit(raw.as_bytes(), policy, DEFAULT_MAX_PATH_BYTES)
    }

    pub fn parse_bytes(raw_bytes: &[u8], policy: PathPolicyVersion) -> Result<Self, PathError> {
        Self::parse_bytes_with_limit(raw_bytes, policy, DEFAULT_MAX_PATH_BYTES)
    }

    pub fn parse_bytes_with_limit(
        raw_bytes: &[u8],
        policy: PathPolicyVersion,
        max_len: usize,
    ) -> Result<Self, PathError> {
        if raw_bytes.is_empty() {
            return Err(PathError::EmptyPath);
        }
        if raw_bytes.len() > max_len {
            return Err(PathError::PathTooLong {
                len: raw_bytes.len(),
                max_len,
            });
        }

        let mut raw = String::with_capacity(raw_bytes.len());
        let mut canonical = String::with_capacity(raw_bytes.len());
        let mut segment_start: usize = 0;

        for (idx, &b) in raw_bytes.iter().enumerate() {
            if b == 0 {
                return Err(PathError::InteriorNul { offset: idx });
            }
            if b >= 0x80 {
                return Err(PathError::NonAsciiByte {
                    byte: b,
                    offset: idx,
                });
            }
            if b < 0x20 || b == 0x7F {
                return Err(PathError::ControlByte {
                    byte: b,
                    offset: idx,
                });
            }
            if b == b':' {
                return Err(PathError::DriveOrColonNotAllowed { offset: idx });
            }

            let is_sep = b == b'\\' || b == b'/';
            if is_sep {
                if idx == 0 {
                    return Err(PathError::LeadingSeparator);
                }
                if idx == segment_start {
                    return Err(PathError::EmptySegment { offset: idx });
                }
                validate_segment(&raw_bytes[segment_start..idx], segment_start)?;
                if idx + 1 == raw_bytes.len() {
                    return Err(PathError::TrailingSeparator);
                }
                segment_start = idx + 1;
                raw.push(b as char);
                canonical.push('\\');
            } else {
                raw.push(b as char);
                match policy {
                    PathPolicyVersion::AsciiCaseInsensitiveBackslashV1 => {
                        canonical.push(b.to_ascii_lowercase() as char);
                    }
                    PathPolicyVersion::ExactAsciiBackslashV1 => {
                        canonical.push(b as char);
                    }
                }
            }
        }

        validate_segment(&raw_bytes[segment_start..], segment_start)?;

        Ok(Self {
            raw,
            canonical,
            policy,
        })
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    pub const fn policy(&self) -> PathPolicyVersion {
        self.policy
    }

    pub fn to_relative_path_buf(&self) -> PathBuf {
        let mut buf = PathBuf::new();
        for segment in self.raw.split(['\\', '/']) {
            buf.push(segment);
        }
        buf
    }

    pub fn renormalize(&self, policy: PathPolicyVersion) -> Self {
        if self.policy == policy {
            return self.clone();
        }
        let canonical = match policy {
            PathPolicyVersion::AsciiCaseInsensitiveBackslashV1 => {
                self.canonical.to_ascii_lowercase()
            }
            PathPolicyVersion::ExactAsciiBackslashV1 => self.raw.replace('/', "\\"),
        };
        Self {
            raw: self.raw.clone(),
            canonical,
            policy,
        }
    }
}

fn validate_segment(segment: &[u8], start_offset: usize) -> Result<(), PathError> {
    if segment == b"." {
        return Err(PathError::DotSegmentNotAllowed {
            offset: start_offset,
        });
    }
    if segment == b".." {
        return Err(PathError::ParentTraversalNotAllowed {
            offset: start_offset,
        });
    }
    Ok(())
}

impl PartialEq for ResourcePath {
    fn eq(&self, other: &Self) -> bool {
        self.policy == other.policy && self.canonical == other.canonical
    }
}

impl Eq for ResourcePath {}

impl Hash for ResourcePath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.policy.hash(state);
        self.canonical.hash(state);
    }
}

impl PartialOrd for ResourcePath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ResourcePath {
    fn cmp(&self, other: &Self) -> Ordering {
        self.policy
            .cmp(&other.policy)
            .then_with(|| self.canonical.cmp(&other.canonical))
    }
}

impl fmt::Display for ResourcePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ResourceDomain {
    General,
    Strings,
    Textures,
    Meshes,
    Materials,
    Scripts,
    Sound,
    Interface,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceOperation {
    Exists,
    ProbeRange,
    ReadPayload,
}

#[derive(Debug, Clone, Eq)]
pub struct LanguageTag {
    raw: String,
    canonical: String,
}

impl LanguageTag {
    pub fn parse(raw: &str) -> Result<Self, ResourceError> {
        let bytes = raw.as_bytes();
        if bytes.is_empty() || bytes.len() > 32 {
            return Err(ResourceError::new(ResourceErrorKind::InvalidLanguage {
                raw: raw.to_string(),
            }));
        }
        for &b in bytes {
            let valid = b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
            if !valid {
                return Err(ResourceError::new(ResourceErrorKind::InvalidLanguage {
                    raw: raw.to_string(),
                }));
            }
        }
        Ok(Self {
            raw: raw.to_string(),
            canonical: raw.to_ascii_lowercase(),
        })
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn canonical(&self) -> &str {
        &self.canonical
    }
}

impl PartialEq for LanguageTag {
    fn eq(&self, other: &Self) -> bool {
        self.canonical == other.canonical
    }
}

impl Hash for LanguageTag {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.canonical.hash(state);
    }
}

impl fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LanguageScope {
    Any,
    Only(LanguageTag),
}

impl LanguageScope {
    pub fn matches(&self, active: &LanguageTag) -> bool {
        match self {
            Self::Any => true,
            Self::Only(tag) => tag == active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConfigVersion(pub u64);

impl ConfigVersion {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileEpoch(pub u64);

impl FileEpoch {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TexturePolicy {
    AllowAll,
    NoTextureArchives,
    DisableTexturesDomain,
}

impl TexturePolicy {
    pub const fn blocks_texture_archives(self) -> bool {
        matches!(self, Self::NoTextureArchives | Self::DisableTexturesDomain)
    }

    pub const fn blocks_textures_domain(self) -> bool {
        matches!(self, Self::DisableTexturesDomain)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StandaloneSourceOrder {
    LooseBeforeArchives,
    ArchivesBeforeLoose,
    RequireSingleSourceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArchiveTieOrder {
    FirstAttachedWins,
    LastAttachedWins,
    AmbiguousOnMultipleArchives,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StandalonePrecedencePolicy {
    pub policy_name: String,
    pub policy_version: u32,
    pub source_order: StandaloneSourceOrder,
    pub archive_tie_order: ArchiveTieOrder,
}

impl StandalonePrecedencePolicy {
    pub fn new(
        policy_name: impl Into<String>,
        policy_version: u32,
        source_order: StandaloneSourceOrder,
        archive_tie_order: ArchiveTieOrder,
    ) -> Self {
        Self {
            policy_name: policy_name.into(),
            policy_version,
            source_order,
            archive_tie_order,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PrecedencePolicy {
    UnknownNativeCkOrder,
    StandaloneNonCk(StandalonePrecedencePolicy),
}

impl Default for PrecedencePolicy {
    fn default() -> Self {
        Self::UnknownNativeCkOrder
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyProvenance {
    ExplicitStreamDirect,
    SingleCandidateUncontested,
    StandaloneNonCk {
        policy_name: String,
        policy_version: u32,
        source_order: StandaloneSourceOrder,
        archive_tie_order: ArchiveTieOrder,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AbsenceReason {
    NotFoundInActiveSources,
    TexturesDisabledByPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupStamp {
    pub catalog_instance_id: CatalogInstanceId,
    pub catalog_epoch: u64,
    pub unknown_mutation_epoch: u64,
    pub file_epoch: FileEpoch,
    pub config_version: ConfigVersion,
    pub language: LanguageTag,
    pub texture_policy: TexturePolicy,
    pub archive_order_revision: u64,
    pub plugin_order_revision: u64,
    pub precedence_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    pub max_path_bytes: usize,
    pub max_archive_entries: u32,
    pub max_read_bytes: u64,
    pub index_window_bytes: usize,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_path_bytes: DEFAULT_MAX_PATH_BYTES,
            max_archive_entries: DEFAULT_MAX_ARCHIVE_ENTRIES,
            max_read_bytes: DEFAULT_MAX_READ_BYTES,
            index_window_bytes: DEFAULT_INDEX_WINDOW_BYTES,
        }
    }
}
