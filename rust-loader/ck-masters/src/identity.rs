use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use crate::policy::MastNulPolicy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NamePolicyVersion {
    AsciiCaseInsensitiveV1,
    ExactAsciiV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PluginExtension {
    Esm,
    Esp,
    Esl,
    Other,
}

impl PluginExtension {
    pub fn from_extension_str(ext: &str) -> Self {
        if ext.eq_ignore_ascii_case("esm") {
            Self::Esm
        } else if ext.eq_ignore_ascii_case("esp") {
            Self::Esp
        } else if ext.eq_ignore_ascii_case("esl") {
            Self::Esl
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceRevision(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMasterName {
    raw_bytes: Vec<u8>,
}

impl RawMasterName {
    pub fn new(raw_bytes: Vec<u8>) -> Self {
        Self { raw_bytes }
    }

    pub fn from_slice(raw_bytes: &[u8]) -> Self {
        Self {
            raw_bytes: raw_bytes.to_vec(),
        }
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw_bytes
    }

    pub fn has_trailing_nul(&self) -> bool {
        self.raw_bytes.last().copied() == Some(0)
    }

    pub fn first_nul_offset(&self) -> Option<usize> {
        self.raw_bytes.iter().position(|&b| b == 0)
    }

    pub fn has_interior_nul(&self) -> bool {
        match self.first_nul_offset() {
            Some(pos) => pos + 1 < self.raw_bytes.len(),
            None => false,
        }
    }

    pub fn without_single_trailing_nul(&self) -> Option<&[u8]> {
        let len = self.raw_bytes.len();
        if len > 0 && self.raw_bytes[len - 1] == 0 {
            Some(&self.raw_bytes[..len - 1])
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    EmptyName,
    MissingTrailingNul,
    InteriorNul { offset: usize },
    ExtraBytesAfterNul { nul_offset: usize },
    PathSeparator { byte: u8, offset: usize },
    NonAsciiByte { byte: u8, offset: usize },
    ControlByte { byte: u8, offset: usize },
    MissingExtension,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "empty plugin name"),
            Self::MissingTrailingNul => write!(f, "MAST name missing trailing NUL byte"),
            Self::InteriorNul { offset } => write!(f, "interior NUL byte at offset {}", offset),
            Self::ExtraBytesAfterNul { nul_offset } => {
                write!(
                    f,
                    "extra bytes after NUL terminator at offset {}",
                    nul_offset
                )
            }
            Self::PathSeparator { byte, offset } => {
                write!(f, "path separator 0x{:02X} at offset {}", byte, offset)
            }
            Self::NonAsciiByte { byte, offset } => {
                write!(
                    f,
                    "non-ASCII byte 0x{:02X} at offset {} (unclear encoding)",
                    byte, offset
                )
            }
            Self::ControlByte { byte, offset } => {
                write!(f, "ASCII control byte 0x{:02X} at offset {}", byte, offset)
            }
            Self::MissingExtension => write!(f, "plugin name must include a non-empty extension"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginKey {
    raw_name: String,
    canonical_name: String,
    policy: NamePolicyVersion,
    extension: PluginExtension,
}

impl PluginKey {
    pub fn raw_name(&self) -> &str {
        &self.raw_name
    }

    pub fn canonical_name(&self) -> &str {
        &self.canonical_name
    }

    pub const fn policy(&self) -> NamePolicyVersion {
        self.policy
    }

    pub const fn extension(&self) -> PluginExtension {
        self.extension
    }

    pub fn exact_raw_eq(&self, other: &Self) -> bool {
        self.policy == other.policy && self.raw_name == other.raw_name
    }

    pub fn ascii_folded(&self) -> Cow<'_, str> {
        match self.policy {
            NamePolicyVersion::AsciiCaseInsensitiveV1 => Cow::Borrowed(&self.canonical_name),
            NamePolicyVersion::ExactAsciiV1 => Cow::Owned(self.raw_name.to_ascii_lowercase()),
        }
    }
}

impl PartialEq for PluginKey {
    fn eq(&self, other: &Self) -> bool {
        self.policy == other.policy && self.canonical_name == other.canonical_name
    }
}

impl Eq for PluginKey {}

impl Hash for PluginKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.policy.hash(state);
        self.canonical_name.hash(state);
    }
}

impl PartialOrd for PluginKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PluginKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.policy
            .cmp(&other.policy)
            .then_with(|| self.canonical_name.cmp(&other.canonical_name))
    }
}

impl fmt::Display for PluginKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw_name)
    }
}

pub fn parse_plugin_key(
    raw_bytes: &[u8],
    policy: NamePolicyVersion,
) -> Result<PluginKey, NameError> {
    if raw_bytes.is_empty() {
        return Err(NameError::EmptyName);
    }

    let mut raw_name = String::with_capacity(raw_bytes.len());
    let mut canonical_name = String::with_capacity(raw_bytes.len());
    let mut last_dot: Option<usize> = None;

    for (idx, &b) in raw_bytes.iter().enumerate() {
        if b == 0 {
            return Err(NameError::InteriorNul { offset: idx });
        }
        if b >= 0x80 {
            return Err(NameError::NonAsciiByte {
                byte: b,
                offset: idx,
            });
        }
        if b < 0x20 || b == 0x7F {
            return Err(NameError::ControlByte {
                byte: b,
                offset: idx,
            });
        }
        if b == b'/' || b == b'\\' || b == b':' {
            return Err(NameError::PathSeparator {
                byte: b,
                offset: idx,
            });
        }
        if b == b'.' {
            last_dot = Some(idx);
        }
        let ch = b as char;
        raw_name.push(ch);
        match policy {
            NamePolicyVersion::AsciiCaseInsensitiveV1 => {
                canonical_name.push(b.to_ascii_lowercase() as char);
            }
            NamePolicyVersion::ExactAsciiV1 => {
                canonical_name.push(ch);
            }
        }
    }

    let dot = match last_dot {
        Some(pos) if pos > 0 && pos + 1 < raw_bytes.len() => pos,
        _ => return Err(NameError::MissingExtension),
    };

    let extension = PluginExtension::from_extension_str(&raw_name[dot + 1..]);

    Ok(PluginKey {
        raw_name,
        canonical_name,
        policy,
        extension,
    })
}

pub fn parse_master_key(
    raw_name: &RawMasterName,
    policy: NamePolicyVersion,
    nul_policy: MastNulPolicy,
) -> Result<(PluginKey, bool), NameError> {
    let bytes = raw_name.raw_bytes();
    if bytes.is_empty() {
        return Err(NameError::EmptyName);
    }

    if let Some(first_nul) = raw_name.first_nul_offset() {
        if first_nul + 1 < bytes.len() {
            return Err(NameError::ExtraBytesAfterNul {
                nul_offset: first_nul,
            });
        }
        let name_bytes = &bytes[..first_nul];
        let key = parse_plugin_key(name_bytes, policy)?;
        return Ok((key, false));
    }

    match nul_policy {
        MastNulPolicy::RequireSingleTrailingNul => Err(NameError::MissingTrailingNul),
        MastNulPolicy::AllowOptionalTrailingNul => {
            let key = parse_plugin_key(bytes, policy)?;
            Ok((key, true))
        }
    }
}
