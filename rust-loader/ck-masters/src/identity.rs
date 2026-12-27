use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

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

#[derive(Debug)]
struct PluginNames {
    raw_name: String,
    canonical_name: String,
}

#[derive(Clone)]
pub struct PluginKey {
    names: Arc<PluginNames>,
    policy: NamePolicyVersion,
    extension: PluginExtension,
}

impl fmt::Debug for PluginKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginKey")
            .field("raw_name", &self.names.raw_name)
            .field("canonical_name", &self.names.canonical_name)
            .field("policy", &self.policy)
            .field("extension", &self.extension)
            .finish()
    }
}

impl PluginKey {
    pub fn logical_backing_bytes(&self) -> u64 {
        (std::mem::size_of::<PluginNames>() as u64)
            .saturating_add((4 * std::mem::size_of::<usize>()) as u64)
            .saturating_add(self.names.raw_name.capacity() as u64)
            .saturating_add(self.names.canonical_name.capacity() as u64)
    }

    pub fn raw_name(&self) -> &str {
        &self.names.raw_name
    }

    pub fn canonical_name(&self) -> &str {
        &self.names.canonical_name
    }

    pub const fn policy(&self) -> NamePolicyVersion {
        self.policy
    }

    pub const fn extension(&self) -> PluginExtension {
        self.extension
    }

    pub fn exact_raw_eq(&self, other: &Self) -> bool {
        self.policy == other.policy && self.names.raw_name == other.names.raw_name
    }

    pub fn ascii_folded(&self) -> Cow<'_, str> {
        match self.policy {
            NamePolicyVersion::AsciiCaseInsensitiveV1 => Cow::Borrowed(&self.names.canonical_name),
            NamePolicyVersion::ExactAsciiV1 => Cow::Owned(self.names.raw_name.to_ascii_lowercase()),
        }
    }
}

impl PartialEq for PluginKey {
    fn eq(&self, other: &Self) -> bool {
        self.policy == other.policy && self.names.canonical_name == other.names.canonical_name
    }
}

impl Eq for PluginKey {}

impl Hash for PluginKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.policy.hash(state);
        self.names.canonical_name.hash(state);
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
            .then_with(|| self.names.canonical_name.cmp(&other.names.canonical_name))
    }
}

impl fmt::Display for PluginKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.names.raw_name)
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
        names: Arc::new(PluginNames {
            raw_name,
            canonical_name,
        }),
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

#[cfg(test)]
mod shared_name_tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};
    use std::mem::size_of;

    #[allow(dead_code)]
    struct LegacyPluginKey {
        raw_name: String,
        canonical_name: String,
        policy: NamePolicyVersion,
        extension: PluginExtension,
    }

    #[test]
    fn clones_share_names_but_canonical_aliases_retain_original_spelling() {
        let policy = NamePolicyVersion::AsciiCaseInsensitiveV1;
        let first = parse_plugin_key(b"Fallout4.ESM", policy).unwrap();
        let cloned = first.clone();
        let alias = parse_plugin_key(b"FALLOUT4.esm", policy).unwrap();
        assert!(Arc::ptr_eq(&first.names, &cloned.names));
        assert!(!Arc::ptr_eq(&first.names, &alias.names));
        assert_eq!(first, alias);
        assert_eq!(first.cmp(&alias), Ordering::Equal);
        assert_eq!(first.canonical_name(), "fallout4.esm");
        assert_eq!(first.raw_name(), "Fallout4.ESM");
        assert_eq!(alias.raw_name(), "FALLOUT4.esm");
        assert!(first.exact_raw_eq(&cloned));
        assert!(!first.exact_raw_eq(&alias));
        assert_eq!(first.extension(), PluginExtension::Esm);
        assert_eq!(first.policy(), policy);
        assert!(matches!(
            first.ascii_folded(),
            Cow::Borrowed("fallout4.esm")
        ));
        assert_eq!(HashSet::from([first.clone(), alias.clone()]).len(), 1);
        assert_eq!(BTreeSet::from([first.clone(), alias.clone()]).len(), 1);
        let exact = parse_plugin_key(b"Fallout4.ESM", NamePolicyVersion::ExactAsciiV1).unwrap();
        let exact_alias =
            parse_plugin_key(b"FALLOUT4.esm", NamePolicyVersion::ExactAsciiV1).unwrap();
        assert_ne!(first, exact);
        assert_ne!(exact, exact_alias);
        assert!(matches!(exact.ascii_folded(), Cow::Owned(s) if s=="fallout4.esm"));

        println!("legacy_plugin_key={} shared_plugin_key={} names_pair={} raw_capacity={} canonical_capacity={}",
            size_of::<LegacyPluginKey>(), size_of::<PluginKey>(), size_of::<PluginNames>(),
            first.names.raw_name.capacity(), first.names.canonical_name.capacity());
        assert!(size_of::<PluginKey>() < size_of::<LegacyPluginKey>());
        let actual_minimum = size_of::<PluginNames>()
            + 2 * size_of::<usize>()
            + first.names.raw_name.capacity()
            + first.names.canonical_name.capacity();
        assert!(first.logical_backing_bytes() >= actual_minimum as u64);
        assert_eq!(
            first.logical_backing_bytes(),
            cloned.logical_backing_bytes()
        );
        assert_eq!(first.logical_backing_bytes(), alias.logical_backing_bytes());
    }

    #[test]
    fn shared_name_storage_survives_concurrent_clone_and_original_drop() {
        let key =
            parse_plugin_key(b"MixedCase.esp", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
        let weak = Arc::downgrade(&key.names);
        let mut workers = Vec::new();
        for _ in 0..4 {
            let cloned = key.clone();
            workers.push(std::thread::spawn(move || {
                for _ in 0..512 {
                    let next = cloned.clone();
                    assert_eq!(next.raw_name(), "MixedCase.esp");
                    assert_eq!(next.canonical_name(), "mixedcase.esp");
                    assert!(Arc::ptr_eq(&next.names, &cloned.names));
                }
                cloned
            }));
        }
        drop(key);
        let restored: Vec<_> = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect();
        assert!(weak.upgrade().is_some());
        assert!(restored
            .iter()
            .all(|item| Arc::ptr_eq(&item.names, &restored[0].names)));
        drop(restored);
        assert!(weak.upgrade().is_none());
    }
}
