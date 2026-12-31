use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use ck_pal::{
    inspect_file_handle, inspect_path, open_read_only, read_at_once, PalErrorKind, ShareMode,
};

use crate::error::{SourceError, StaleReason, UnprovenReason};
use crate::identity::{
    compare_snapshots, validate_path_against_identity, CancelToken, FileObjectIdentity,
    ImmutabilityGuarantee, ReusePolicy, SnapshotCoherence, SourceGeneration, SourceIdentity,
};

pub const MAX_CONSECUTIVE_INTERRUPTS: u32 = 1024;
pub const SNAPSHOT_CHUNK_BYTES: usize = 256 * 1024;

struct MemorySourceProbe;

pub fn concrete_memory_source(source: &dyn ByteSource) -> Option<&MemorySource> {
    source.concrete_memory(MemorySourceProbe)
}

#[allow(private_interfaces)]
pub trait ByteSource {
    fn concrete_memory(&self, _: MemorySourceProbe) -> Option<&MemorySource> {
        None
    }
    fn len(&self) -> u64;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn identity(&self) -> &SourceIdentity;

    fn guarantee(&self) -> ImmutabilityGuarantee;

    fn ensure_open(&self) -> Result<(), SourceError> {
        Ok(())
    }

    fn validate_publication_coherence(&self) -> Result<(), SourceError> {
        match self.guarantee() {
            ImmutabilityGuarantee::OwnedImmutableMemory
            | ImmutabilityGuarantee::StableHandleExcludedWriters => Ok(()),
            ImmutabilityGuarantee::MetadataOnlyUnproven { reason } => {
                Err(SourceError::ImmutabilityUnproven {
                    reason,
                    generation: self.identity().generation(),
                })
            }
        }
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError>;

    fn validate_handle(&self) -> Result<(), SourceError>;

    fn validate_path_target(&self) -> Result<(), SourceError>;
}

pub fn read_exact_at<S: ByteSource + ?Sized>(
    source: &S,
    offset: u64,
    dst: &mut [u8],
    cancel: Option<&CancelToken>,
) -> Result<(), SourceError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(SourceError::Cancelled {
            offset,
            bytes_read: 0,
        });
    }

    source.ensure_open()?;

    let req_len = u64::try_from(dst.len()).map_err(|_| SourceError::OffsetOverflow {
        offset,
        len: u64::MAX,
    })?;
    let end = offset
        .checked_add(req_len)
        .ok_or(SourceError::OffsetOverflow {
            offset,
            len: req_len,
        })?;

    let source_len = source.len();
    if offset > source_len || end > source_len {
        return Err(SourceError::OutOfBounds {
            offset,
            len: req_len,
            source_len,
        });
    }

    let strong_guarantee = source.guarantee().is_strong_for_reuse();
    if !strong_guarantee {
        source.validate_handle()?;
    }

    if dst.is_empty() {
        return Ok(());
    }

    let mut total: usize = 0;
    let mut interrupts: u32 = 0;

    while total < dst.len() {
        let total_u64 = total as u64;
        let cur_offset = offset
            .checked_add(total_u64)
            .ok_or(SourceError::OffsetOverflow {
                offset,
                len: total_u64,
            })?;

        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(SourceError::Cancelled {
                offset: cur_offset,
                bytes_read: total_u64,
            });
        }

        let remaining = dst.len() - total;
        match source.read_some_at(cur_offset, &mut dst[total..]) {
            Ok(0) => {
                source.validate_handle()?;
                return Err(SourceError::UnexpectedEof {
                    offset,
                    expected: req_len,
                    read: total_u64,
                    source_len,
                });
            }
            Ok(n) => {
                if n > remaining {
                    return Err(SourceError::BackendProtocolViolation {
                        offset: cur_offset,
                        requested: remaining as u64,
                        returned: n as u64,
                    });
                }
                total += n;
                interrupts = 0;
            }
            Err(SourceError::Interrupted { .. }) => {
                interrupts = interrupts.saturating_add(1);
                if interrupts > MAX_CONSECUTIVE_INTERRUPTS {
                    return Err(SourceError::TooManyInterrupts {
                        offset: cur_offset,
                        retries: interrupts,
                    });
                }
            }
            Err(err) => return Err(err),
        }
    }

    if !strong_guarantee {
        source.validate_handle()?;
    }

    Ok(())
}

pub fn read_available_at<S: ByteSource + ?Sized>(
    source: &S,
    offset: u64,
    dst: &mut [u8],
    cancel: Option<&CancelToken>,
) -> Result<usize, SourceError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(SourceError::Cancelled {
            offset,
            bytes_read: 0,
        });
    }

    source.ensure_open()?;

    let req_len = u64::try_from(dst.len()).map_err(|_| SourceError::OffsetOverflow {
        offset,
        len: u64::MAX,
    })?;
    let _ = offset
        .checked_add(req_len)
        .ok_or(SourceError::OffsetOverflow {
            offset,
            len: req_len,
        })?;

    let source_len = source.len();
    if offset > source_len {
        return Err(SourceError::OutOfBounds {
            offset,
            len: req_len,
            source_len,
        });
    }

    if dst.is_empty() || offset == source_len {
        return Ok(0);
    }

    let available = source_len - offset;
    let to_read_u64 = req_len.min(available);
    let to_read = usize::try_from(to_read_u64)
        .map_err(|_| SourceError::SizeConversionOverflow { value: to_read_u64 })?;

    read_exact_at(source, offset, &mut dst[..to_read], cancel)?;
    Ok(to_read)
}

pub(crate) fn validate_source_metadata<S: ByteSource + ?Sized>(
    source: &S,
) -> Result<ImmutabilityGuarantee, SourceError> {
    source.ensure_open()?;
    source.validate_handle()?;
    source.validate_path_target()?;
    Ok(source.guarantee())
}

pub fn validate_for_publication<S: ByteSource + ?Sized>(
    source: &S,
) -> Result<ImmutabilityGuarantee, SourceError> {
    let guarantee = validate_source_metadata(source)?;
    source.validate_publication_coherence()?;
    Ok(guarantee)
}

pub fn snapshot_source_within_budget<S: ByteSource + ?Sized>(
    source: &S,
    max_bytes: u64,
    snapshot_generation: SourceGeneration,
    cancel: Option<&CancelToken>,
) -> Result<MemorySource, SourceError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0,
        });
    }

    source.ensure_open()?;
    source.validate_handle()?;
    source.validate_path_target()?;

    let pre_guarantee = source.guarantee();
    let total_len = source.len();
    if total_len > max_bytes {
        return Err(SourceError::BudgetExceeded {
            requested: total_len,
            limit: max_bytes,
            offset: 0,
        });
    }

    let total_usize = usize::try_from(total_len)
        .map_err(|_| SourceError::SizeConversionOverflow { value: total_len })?;

    let mut data = Vec::new();
    data.try_reserve_exact(total_usize)
        .map_err(|_| SourceError::AllocationFailed {
            requested: total_usize,
        })?;
    let reserved_cap = data.capacity() as u64;
    if reserved_cap > max_bytes {
        return Err(SourceError::BudgetExceeded {
            requested: reserved_cap,
            limit: max_bytes,
            offset: 0,
        });
    }
    data.resize(total_usize, 0);

    let mut offset: usize = 0;
    while offset < total_usize {
        let chunk_end = offset
            .checked_add(SNAPSHOT_CHUNK_BYTES)
            .map_or(total_usize, |v| v.min(total_usize));
        read_exact_at(source, offset as u64, &mut data[offset..chunk_end], cancel)?;
        offset = chunk_end;
    }

    source.validate_handle()?;
    source.validate_path_target()?;
    let post_guarantee = source.guarantee();

    let coherence = match (pre_guarantee, post_guarantee) {
        (
            ImmutabilityGuarantee::OwnedImmutableMemory
            | ImmutabilityGuarantee::StableHandleExcludedWriters,
            ImmutabilityGuarantee::OwnedImmutableMemory
            | ImmutabilityGuarantee::StableHandleExcludedWriters,
        ) => match source.validate_publication_coherence() {
            Ok(()) => SnapshotCoherence::CoherentSource,
            Err(SourceError::ImmutabilityUnproven { reason, .. }) => {
                SnapshotCoherence::UnprovenOrigin { reason }
            }
            Err(err) => return Err(err),
        },
        (ImmutabilityGuarantee::MetadataOnlyUnproven { reason }, _)
        | (_, ImmutabilityGuarantee::MetadataOnlyUnproven { reason }) => {
            SnapshotCoherence::UnprovenOrigin { reason }
        }
    };

    let origin = source.identity().file_identity().cloned();
    Ok(MemorySource::from_vec_with_origin_and_coherence(
        data,
        snapshot_generation,
        origin,
        coherence,
    ))
}

pub fn snapshot_coherent_within_budget<S: ByteSource + ?Sized>(
    source: &S,
    max_bytes: u64,
    snapshot_generation: SourceGeneration,
    cancel: Option<&CancelToken>,
) -> Result<MemorySource, SourceError> {
    let _ = validate_for_publication(source)?;
    let mem = snapshot_source_within_budget(source, max_bytes, snapshot_generation, cancel)?;
    mem.validate_publication_coherence()?;
    Ok(mem)
}

#[derive(Debug)]
pub enum ReusableSource<'a, S: ?Sized> {
    Borrowed(&'a S),
    OwnedSnapshot(MemorySource),
}

impl<'a, S: ByteSource + ?Sized> ByteSource for ReusableSource<'a, S> {
    fn len(&self) -> u64 {
        match self {
            Self::Borrowed(s) => s.len(),
            Self::OwnedSnapshot(m) => m.len(),
        }
    }

    fn identity(&self) -> &SourceIdentity {
        match self {
            Self::Borrowed(s) => s.identity(),
            Self::OwnedSnapshot(m) => m.identity(),
        }
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        match self {
            Self::Borrowed(s) => s.guarantee(),
            Self::OwnedSnapshot(m) => m.guarantee(),
        }
    }

    fn ensure_open(&self) -> Result<(), SourceError> {
        match self {
            Self::Borrowed(s) => s.ensure_open(),
            Self::OwnedSnapshot(m) => m.ensure_open(),
        }
    }

    fn validate_publication_coherence(&self) -> Result<(), SourceError> {
        match self {
            Self::Borrowed(s) => s.validate_publication_coherence(),
            Self::OwnedSnapshot(m) => m.validate_publication_coherence(),
        }
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        match self {
            Self::Borrowed(s) => s.read_some_at(offset, dst),
            Self::OwnedSnapshot(m) => m.read_some_at(offset, dst),
        }
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        match self {
            Self::Borrowed(s) => s.validate_handle(),
            Self::OwnedSnapshot(m) => m.validate_handle(),
        }
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        match self {
            Self::Borrowed(s) => s.validate_path_target(),
            Self::OwnedSnapshot(m) => m.validate_path_target(),
        }
    }
}

pub fn prepare_reusable_source<'a, S: ByteSource + ?Sized>(
    source: &'a S,
    policy: ReusePolicy,
    snapshot_generation: SourceGeneration,
    cancel: Option<&CancelToken>,
) -> Result<ReusableSource<'a, S>, SourceError> {
    let guarantee = validate_source_metadata(source)?;
    match policy {
        ReusePolicy::AlwaysBoundedSnapshot { max_snapshot_bytes } => {
            let mem = snapshot_source_within_budget(
                source,
                max_snapshot_bytes,
                snapshot_generation,
                cancel,
            )?;
            Ok(ReusableSource::OwnedSnapshot(mem))
        }
        ReusePolicy::RequireGuaranteeOrFailClosed => match guarantee {
            ImmutabilityGuarantee::OwnedImmutableMemory
            | ImmutabilityGuarantee::StableHandleExcludedWriters => {
                source.validate_publication_coherence()?;
                Ok(ReusableSource::Borrowed(source))
            }
            ImmutabilityGuarantee::MetadataOnlyUnproven { reason } => {
                Err(SourceError::ImmutabilityUnproven {
                    reason,
                    generation: source.identity().generation(),
                })
            }
        },
        ReusePolicy::RequireGuaranteeOrSnapshot { max_snapshot_bytes } => match guarantee {
            ImmutabilityGuarantee::OwnedImmutableMemory
            | ImmutabilityGuarantee::StableHandleExcludedWriters => {
                source.validate_publication_coherence()?;
                Ok(ReusableSource::Borrowed(source))
            }
            ImmutabilityGuarantee::MetadataOnlyUnproven { .. } => {
                let mem = snapshot_source_within_budget(
                    source,
                    max_snapshot_bytes,
                    snapshot_generation,
                    cancel,
                )?;
                Ok(ReusableSource::OwnedSnapshot(mem))
            }
        },
    }
}

#[derive(Debug)]
enum MemoryBacking {
    Vec(Vec<u8>),
    Arc(Arc<[u8]>),
}

impl MemoryBacking {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Vec(v) => v.as_slice(),
            Self::Arc(a) => a.as_ref(),
        }
    }

    fn capacity(&self) -> usize {
        match self {
            Self::Vec(v) => v.capacity(),
            Self::Arc(a) => a.len(),
        }
    }
}

#[derive(Debug)]
pub struct MemorySource {
    backing: MemoryBacking,
    identity: SourceIdentity,
    coherence: SnapshotCoherence,
}

impl MemorySource {
    pub fn from_vec(data: Vec<u8>, generation: SourceGeneration) -> Self {
        let len = data.len() as u64;
        Self {
            backing: MemoryBacking::Vec(data),
            identity: SourceIdentity::memory(generation, len),
            coherence: SnapshotCoherence::CoherentSource,
        }
    }

    pub fn from_arc(bytes: Arc<[u8]>, generation: SourceGeneration) -> Self {
        let len = bytes.len() as u64;
        Self {
            backing: MemoryBacking::Arc(bytes),
            identity: SourceIdentity::memory(generation, len),
            coherence: SnapshotCoherence::CoherentSource,
        }
    }

    pub fn from_slice(data: &[u8], generation: SourceGeneration) -> Result<Self, SourceError> {
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(data.len())
            .map_err(|_| SourceError::AllocationFailed {
                requested: data.len(),
            })?;
        owned.extend_from_slice(data);
        Ok(Self::from_vec(owned, generation))
    }

    fn from_vec_with_origin_and_coherence(
        data: Vec<u8>,
        generation: SourceGeneration,
        origin: Option<FileObjectIdentity>,
        coherence: SnapshotCoherence,
    ) -> Self {
        let len = data.len() as u64;
        Self {
            backing: MemoryBacking::Vec(data),
            identity: SourceIdentity::memory_snapshot(generation, len, origin),
            coherence,
        }
    }

    pub fn try_clone(&self) -> Result<Self, SourceError> {
        let backing = match &self.backing {
            MemoryBacking::Arc(a) => MemoryBacking::Arc(Arc::clone(a)),
            MemoryBacking::Vec(v) => {
                let mut copy = Vec::new();
                copy.try_reserve_exact(v.len())
                    .map_err(|_| SourceError::AllocationFailed { requested: v.len() })?;
                copy.extend_from_slice(v);
                MemoryBacking::Vec(copy)
            }
        };
        Ok(Self {
            backing,
            identity: self.identity.with_fresh_instance_id(),
            coherence: self.coherence,
        })
    }

    pub fn as_slice(&self) -> &[u8] {
        self.backing.as_slice()
    }

    pub fn backing_capacity(&self) -> usize {
        self.backing.capacity()
    }

    pub const fn snapshot_coherence(&self) -> SnapshotCoherence {
        self.coherence
    }

    pub fn validate_origin_path(&self) -> Result<Option<ImmutabilityGuarantee>, SourceError> {
        match self.identity.file_identity() {
            Some(file_id) => match file_id.path.as_deref() {
                Some(path) => validate_path_against_identity(file_id, path).map(Some),
                None => Ok(None),
            },
            None => Ok(None),
        }
    }
}

#[allow(private_interfaces)]
impl ByteSource for MemorySource {
    fn concrete_memory(&self, _: MemorySourceProbe) -> Option<&MemorySource> {
        Some(self)
    }
    fn len(&self) -> u64 {
        self.backing.as_slice().len() as u64
    }

    fn identity(&self) -> &SourceIdentity {
        &self.identity
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        ImmutabilityGuarantee::OwnedImmutableMemory
    }

    fn validate_publication_coherence(&self) -> Result<(), SourceError> {
        match self.coherence {
            SnapshotCoherence::CoherentSource => Ok(()),
            SnapshotCoherence::UnprovenOrigin { reason } => {
                Err(SourceError::ImmutabilityUnproven {
                    reason,
                    generation: self.identity.generation(),
                })
            }
        }
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let bytes = self.backing.as_slice();
        let source_len = bytes.len() as u64;
        if offset > source_len {
            return Err(SourceError::OutOfBounds {
                offset,
                len: dst.len() as u64,
                source_len,
            });
        }
        if dst.is_empty() || offset == source_len {
            return Ok(0);
        }
        let start = usize::try_from(offset)
            .map_err(|_| SourceError::SizeConversionOverflow { value: offset })?;
        let available = bytes.len() - start;
        let to_copy = available.min(dst.len());
        dst[..to_copy].copy_from_slice(&bytes[start..start + to_copy]);
        Ok(to_copy)
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        Ok(())
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct FileSource {
    file: Option<File>,
    identity: SourceIdentity,
    file_identity: FileObjectIdentity,
    guarantee: ImmutabilityGuarantee,
}

impl FileSource {
    pub fn open_autonomous(
        path: impl AsRef<Path>,
        generation: SourceGeneration,
    ) -> Result<Self, SourceError> {
        Self::open_with_share_mode(path, ShareMode::AutonomousReadOnly, generation)
    }

    pub fn open_with_share_mode(
        path: impl AsRef<Path>,
        share_mode: ShareMode,
        generation: SourceGeneration,
    ) -> Result<Self, SourceError> {
        let path_ref = path.as_ref();
        let (file, snapshot) = open_read_only(path_ref, share_mode)?;
        let guarantee = ImmutabilityGuarantee::classify_open_file(&snapshot, share_mode);
        #[cfg(target_os = "linux")]
        let guarantee = guarantee.for_linux_file();
        let file_identity = FileObjectIdentity {
            snapshot,
            share_mode,
            path: Some(path_ref.to_path_buf()),
            generation,
        };
        let identity = SourceIdentity::file(file_identity.clone());
        Ok(Self {
            file: Some(file),
            identity,
            file_identity,
            guarantee,
        })
    }

    pub fn open_bounded_snapshot(
        path: impl AsRef<Path>,
        share_mode: ShareMode,
        max_bytes: u64,
        open_generation: SourceGeneration,
        snapshot_generation: SourceGeneration,
        cancel: Option<&CancelToken>,
    ) -> Result<MemorySource, SourceError> {
        let mut file_source = Self::open_with_share_mode(path, share_mode, open_generation)?;
        let result =
            snapshot_source_within_budget(&file_source, max_bytes, snapshot_generation, cancel);
        file_source.close();
        result
    }

    pub fn close(&mut self) {
        let _ = self.file.take();
        self.guarantee = ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::HandleReleased,
        };
    }

    pub const fn is_open(&self) -> bool {
        self.file.is_some()
    }

    pub const fn share_mode(&self) -> ShareMode {
        self.file_identity.share_mode
    }

    pub fn file_identity(&self) -> &FileObjectIdentity {
        &self.file_identity
    }
}

impl ByteSource for FileSource {
    fn len(&self) -> u64 {
        self.file_identity.snapshot.byte_len
    }

    fn identity(&self) -> &SourceIdentity {
        &self.identity
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        if self.file.is_none() {
            return ImmutabilityGuarantee::MetadataOnlyUnproven {
                reason: UnprovenReason::HandleReleased,
            };
        }
        self.guarantee
    }

    fn ensure_open(&self) -> Result<(), SourceError> {
        if self.file.is_some() {
            Ok(())
        } else {
            Err(SourceError::HandleClosed {
                generation: self.identity.generation,
            })
        }
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let file = self.file.as_ref().ok_or(SourceError::HandleClosed {
            generation: self.identity.generation,
        })?;
        match read_at_once(file, offset, dst) {
            Ok(n) => Ok(n),
            Err(err) if err.kind == PalErrorKind::Interrupted => {
                Err(SourceError::Interrupted { offset })
            }
            Err(err) => Err(SourceError::Pal(err)),
        }
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        let file = self.file.as_ref().ok_or(SourceError::HandleClosed {
            generation: self.identity.generation,
        })?;
        let actual = inspect_file_handle(file)?;
        compare_snapshots(
            &self.file_identity.snapshot,
            &actual,
            false,
            self.identity.generation,
        )
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        self.ensure_open()?;
        let path = match self.file_identity.path.as_deref() {
            Some(p) => p,
            None => return Ok(()),
        };
        let actual = match inspect_path(path) {
            Ok(snap) => snap,
            Err(err) if err.kind == PalErrorKind::NotFound => {
                return Err(SourceError::StaleSource {
                    reason: StaleReason::PathMissing,
                    generation: self.identity.generation,
                });
            }
            Err(err) => return Err(SourceError::Pal(err)),
        };
        compare_snapshots(
            &self.file_identity.snapshot,
            &actual,
            true,
            self.identity.generation,
        )?;
        #[cfg(target_os = "linux")]
        if actual.link_count != self.file_identity.snapshot.link_count {
            return Err(SourceError::StaleSource {
                reason: StaleReason::LinkCountChanged {
                    recorded: self.file_identity.snapshot.link_count,
                    actual: actual.link_count,
                },
                generation: self.identity.generation,
            });
        }
        Ok(())
    }
}
