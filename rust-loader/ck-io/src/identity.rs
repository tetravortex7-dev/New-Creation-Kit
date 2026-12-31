use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use ck_pal::{inspect_path, DescriptorSnapshot, PalErrorKind, ShareMode, StorageLocality};

use crate::error::{SourceError, StaleReason, UnprovenReason};

static NEXT_SOURCE_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceInstanceId(u64);

impl SourceInstanceId {
    pub fn allocate() -> Self {
        let id = NEXT_SOURCE_INSTANCE_ID.fetch_add(1, Ordering::Relaxed);
        Self(id)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceGeneration(u64);

impl SourceGeneration {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    pub fn checked_next(self) -> Result<Self, SourceError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(SourceError::GenerationExhausted)
    }
}

#[derive(Debug)]
pub struct SourceGenerationCounter {
    next: AtomicU64,
}

impl SourceGenerationCounter {
    pub const fn new(start: u64) -> Self {
        Self {
            next: AtomicU64::new(start),
        }
    }

    pub fn allocate(&self) -> Result<SourceGeneration, SourceError> {
        let mut current = self.next.load(Ordering::Relaxed);
        loop {
            let next_val = current
                .checked_add(1)
                .ok_or(SourceError::GenerationExhausted)?;
            match self.next.compare_exchange_weak(
                current,
                next_val,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Ok(SourceGeneration::new(current)),
                Err(observed) => current = observed,
            }
        }
    }
}

impl Default for SourceGenerationCounter {
    fn default() -> Self {
        Self::new(1)
    }
}

#[derive(Debug, Clone)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

impl Default for CancelToken {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileObjectIdentity {
    pub snapshot: DescriptorSnapshot,
    pub share_mode: ShareMode,
    pub path: Option<PathBuf>,
    pub generation: SourceGeneration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectIdentity {
    Memory {
        origin: Option<Box<FileObjectIdentity>>,
    },
    File(Box<FileObjectIdentity>),
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceIdentity {
    pub generation: SourceGeneration,
    pub instance_id: SourceInstanceId,
    pub byte_len: u64,
    pub object: ObjectIdentity,
}

impl SourceIdentity {
    pub fn memory(generation: SourceGeneration, byte_len: u64) -> Self {
        Self {
            generation,
            instance_id: SourceInstanceId::allocate(),
            byte_len,
            object: ObjectIdentity::Memory { origin: None },
        }
    }

    pub fn memory_snapshot(
        generation: SourceGeneration,
        byte_len: u64,
        origin: Option<FileObjectIdentity>,
    ) -> Self {
        Self {
            generation,
            instance_id: SourceInstanceId::allocate(),
            byte_len,
            object: ObjectIdentity::Memory {
                origin: origin.map(Box::new),
            },
        }
    }

    pub fn file(identity: FileObjectIdentity) -> Self {
        Self {
            generation: identity.generation,
            instance_id: SourceInstanceId::allocate(),
            byte_len: identity.snapshot.byte_len,
            object: ObjectIdentity::File(Box::new(identity)),
        }
    }

    pub fn custom(generation: SourceGeneration, byte_len: u64) -> Self {
        Self {
            generation,
            instance_id: SourceInstanceId::allocate(),
            byte_len,
            object: ObjectIdentity::Custom,
        }
    }

    pub fn with_fresh_instance_id(&self) -> Self {
        Self {
            generation: self.generation,
            instance_id: SourceInstanceId::allocate(),
            byte_len: self.byte_len,
            object: self.object.clone(),
        }
    }

    pub const fn generation(&self) -> SourceGeneration {
        self.generation
    }

    pub const fn instance_id(&self) -> SourceInstanceId {
        self.instance_id
    }

    pub const fn byte_len(&self) -> u64 {
        self.byte_len
    }

    pub fn file_identity(&self) -> Option<&FileObjectIdentity> {
        match &self.object {
            ObjectIdentity::File(file_id) => Some(file_id.as_ref()),
            ObjectIdentity::Memory { origin } => origin.as_deref(),
            ObjectIdentity::Custom => None,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.file_identity().and_then(|f| f.path.as_deref())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapshotCoherence {
    CoherentSource,
    UnprovenOrigin { reason: UnprovenReason },
}

impl SnapshotCoherence {
    pub const fn is_coherent(self) -> bool {
        matches!(self, Self::CoherentSource)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImmutabilityGuarantee {
    OwnedImmutableMemory,
    StableHandleExcludedWriters,
    MetadataOnlyUnproven { reason: UnprovenReason },
}

impl ImmutabilityGuarantee {
    pub const fn is_strong_for_reuse(self) -> bool {
        matches!(
            self,
            Self::OwnedImmutableMemory | Self::StableHandleExcludedWriters
        )
    }

    pub fn classify_open_file(snapshot: &DescriptorSnapshot, share_mode: ShareMode) -> Self {
        if share_mode != ShareMode::AutonomousReadOnly {
            return Self::MetadataOnlyUnproven {
                reason: UnprovenReason::NonExclusiveSharing,
            };
        }
        if !snapshot.is_regular_disk_file {
            return Self::MetadataOnlyUnproven {
                reason: UnprovenReason::NotRegularDiskFile,
            };
        }
        if snapshot.storage_locality != StorageLocality::LocalFixedDisk {
            return Self::MetadataOnlyUnproven {
                reason: UnprovenReason::NonLocalOrUnknownStorage {
                    locality: snapshot.storage_locality,
                },
            };
        }
        if snapshot.is_reparse_point {
            return Self::MetadataOnlyUnproven {
                reason: UnprovenReason::ReparsePointTarget,
            };
        }
        if snapshot.link_count > 1 {
            return Self::MetadataOnlyUnproven {
                reason: UnprovenReason::MultipleHardLinks {
                    link_count: snapshot.link_count,
                },
            };
        }
        if !snapshot.identity.has_strong_file_id() {
            return Self::MetadataOnlyUnproven {
                reason: UnprovenReason::MissingStrongFileId,
            };
        }
        Self::StableHandleExcludedWriters
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReusePolicy {
    RequireGuaranteeOrFailClosed,
    RequireGuaranteeOrSnapshot { max_snapshot_bytes: u64 },
    AlwaysBoundedSnapshot { max_snapshot_bytes: u64 },
}

pub fn compare_snapshots(
    recorded: &DescriptorSnapshot,
    actual: &DescriptorSnapshot,
    is_path_probe: bool,
    generation: SourceGeneration,
) -> Result<(), SourceError> {
    if !recorded.identity.same_object(&actual.identity) {
        let reason = if is_path_probe {
            StaleReason::PathTargetReplaced
        } else {
            StaleReason::ObjectIdentityChanged
        };
        return Err(SourceError::StaleSource { reason, generation });
    }
    if actual.byte_len < recorded.byte_len {
        return Err(SourceError::StaleSource {
            reason: StaleReason::Truncated {
                recorded_len: recorded.byte_len,
                actual_len: actual.byte_len,
            },
            generation,
        });
    }
    if actual.byte_len > recorded.byte_len {
        return Err(SourceError::StaleSource {
            reason: StaleReason::Extended {
                recorded_len: recorded.byte_len,
                actual_len: actual.byte_len,
            },
            generation,
        });
    }
    if !recorded.same_modified_time(actual.modified) {
        return Err(SourceError::StaleSource {
            reason: StaleReason::ModifiedTimeChanged {
                recorded: recorded.modified,
                actual: actual.modified,
            },
            generation,
        });
    }
    Ok(())
}

pub fn validate_path_against_identity(
    expected: &FileObjectIdentity,
    path: &Path,
) -> Result<ImmutabilityGuarantee, SourceError> {
    let actual = match inspect_path(path) {
        Ok(snap) => snap,
        Err(err) if err.kind == PalErrorKind::NotFound => {
            return Err(SourceError::StaleSource {
                reason: StaleReason::PathMissing,
                generation: expected.generation,
            });
        }
        Err(err) => return Err(SourceError::Pal(err)),
    };
    compare_snapshots(&expected.snapshot, &actual, true, expected.generation)?;
    Ok(ImmutabilityGuarantee::MetadataOnlyUnproven {
        reason: UnprovenReason::HandleReleased,
    })
}

#[cfg(target_os = "linux")]
impl ImmutabilityGuarantee {
    pub(crate) fn for_linux_file(self) -> Self {
        match self {
            Self::MetadataOnlyUnproven { .. } => self,
            Self::OwnedImmutableMemory | Self::StableHandleExcludedWriters => {
                Self::MetadataOnlyUnproven {
                    reason: UnprovenReason::NonExclusiveSharing,
                }
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn register_c10_metadata_policy_cannot_supply_linux_writer_exclusion() {
    use ImmutabilityGuarantee::*;
    for strong in [StableHandleExcludedWriters, OwnedImmutableMemory] {
        assert_eq!(
            strong.for_linux_file(),
            MetadataOnlyUnproven {
                reason: UnprovenReason::NonExclusiveSharing
            }
        );
    }
}
