use std::path::{Path, PathBuf};
use std::sync::Arc;

use ck_io::{
    compare_snapshots, read_exact_at, validate_for_publication, validate_path_against_identity,
    ByteSource, CancelToken, FileObjectIdentity, FileSource, ImmutabilityGuarantee, PalError,
    PalErrorKind, ShareMode, SourceError, SourceGeneration, SourceGenerationCounter,
    SourceIdentity, SourceInstanceId,
};

use crate::ba2_types::{Ba2FormatType, Ba2VerificationStatus, Ba2Version};
use crate::error::{ResourceError, ResourceErrorKind};
use crate::resolve::ResolvedResource;
use crate::types::{
    LanguageScope, LookupStamp, PathPolicyVersion, PolicyProvenance, ResourceDomain,
    ResourceLimits, ResourceOperation, ResourcePath,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExplicitStreamId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LooseRootId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LooseEntryId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArchiveId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryCompression {
    Uncompressed,
    Zlib { unpacked_len: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedByteRange {
    pub source_generation: SourceGeneration,
    pub source_instance_id: SourceInstanceId,
    pub offset: u64,
    pub stored_len: u64,
    pub logical_len: u64,
    pub compression: EntryCompression,
    pub immutability: ImmutabilityGuarantee,
}

impl VerifiedByteRange {
    pub const fn matches_source_identity(&self, identity: &SourceIdentity) -> bool {
        self.source_generation.raw() == identity.generation().raw()
            && self.source_instance_id.raw() == identity.instance_id().raw()
    }

    pub fn verify_bounds_against(&self, source_len: u64) -> Result<(), SourceError> {
        let end = self
            .offset
            .checked_add(self.stored_len)
            .ok_or(SourceError::OffsetOverflow {
                offset: self.offset,
                len: self.stored_len,
            })?;
        if self.offset > source_len || end > source_len {
            return Err(SourceError::OutOfBounds {
                offset: self.offset,
                len: self.stored_len,
                source_len,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceOrigin {
    ExplicitStream {
        stream_id: ExplicitStreamId,
        label: String,
        identity: SourceIdentity,
    },
    LooseSource {
        entry_id: LooseEntryId,
        relative_path: ResourcePath,
        identity: SourceIdentity,
    },
    LooseDiskFile {
        root_id: LooseRootId,
        relative_path: ResourcePath,
        fs_path: PathBuf,
        file_identity: FileObjectIdentity,
        identity: SourceIdentity,
    },
    ArchiveEntry {
        archive_id: ArchiveId,
        archive_name: String,
        attach_index: usize,
        version: Ba2Version,
        format: Ba2FormatType,
        verification_status: Ba2VerificationStatus,
        entry_index: u32,
        entry_raw_name: String,
        identity: SourceIdentity,
    },
}

impl ResourceOrigin {
    pub fn source_identity(&self) -> &SourceIdentity {
        match self {
            Self::ExplicitStream { identity, .. }
            | Self::LooseSource { identity, .. }
            | Self::LooseDiskFile { identity, .. }
            | Self::ArchiveEntry { identity, .. } => identity,
        }
    }

    pub const fn is_loose(&self) -> bool {
        matches!(self, Self::LooseSource { .. } | Self::LooseDiskFile { .. })
    }

    pub const fn archive_attach_index(&self) -> Option<usize> {
        match self {
            Self::ArchiveEntry { attach_index, .. } => Some(*attach_index),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateDescriptor {
    pub origin: ResourceOrigin,
    pub range: VerifiedByteRange,
}

#[derive(Debug, Clone)]
pub struct LooseDirectoryRoot {
    root_id: LooseRootId,
    root_path: PathBuf,
    share_mode: ShareMode,
    language_scope: LanguageScope,
    generation_counter: Arc<SourceGenerationCounter>,
}

impl LooseDirectoryRoot {
    pub fn new(
        root_id: LooseRootId,
        root_path: impl Into<PathBuf>,
        share_mode: ShareMode,
        language_scope: LanguageScope,
        generation_counter: Arc<SourceGenerationCounter>,
    ) -> Self {
        Self {
            root_id,
            root_path: root_path.into(),
            share_mode,
            language_scope,
            generation_counter,
        }
    }

    pub const fn root_id(&self) -> LooseRootId {
        self.root_id
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    pub const fn share_mode(&self) -> ShareMode {
        self.share_mode
    }

    pub fn language_scope(&self) -> &LanguageScope {
        &self.language_scope
    }

    pub fn probe(&self, path: &ResourcePath) -> Result<Option<CandidateDescriptor>, ResourceError> {
        let full_path = self.root_path.join(path.to_relative_path_buf());
        let gen = self.generation_counter.allocate()?;
        let mut file_source =
            match FileSource::open_with_share_mode(&full_path, self.share_mode, gen) {
                Ok(fs) => fs,
                Err(SourceError::Pal(err)) if err.kind == PalErrorKind::NotFound => {
                    return Ok(None)
                }
                Err(err) => return Err(ResourceError::from(err)),
            };

        let len = file_source.len();
        let identity = file_source.identity().clone();
        let file_identity = file_source.file_identity().clone();
        let exact_match = if path.policy() == PathPolicyVersion::ExactAsciiBackslashV1 {
            Some(Self::check_exact_disk_path_case(&full_path, path))
        } else {
            None
        };
        file_source.close();
        let immutability = file_source.guarantee();

        if let Some(res) = exact_match {
            if !res? {
                return Ok(None);
            }
        }

        let range = VerifiedByteRange {
            source_generation: identity.generation(),
            source_instance_id: identity.instance_id(),
            offset: 0,
            stored_len: len,
            logical_len: len,
            compression: EntryCompression::Uncompressed,
            immutability,
        };
        let origin = ResourceOrigin::LooseDiskFile {
            root_id: self.root_id,
            relative_path: path.clone(),
            fs_path: full_path,
            file_identity,
            identity,
        };
        Ok(Some(CandidateDescriptor { origin, range }))
    }

    pub fn verify_disk_file(
        fs_path: &Path,
        expected: &FileObjectIdentity,
    ) -> Result<(), ResourceError> {
        let _ = validate_path_against_identity(expected, fs_path)?;
        Ok(())
    }

    pub fn check_exact_disk_path_case(
        full_path: &Path,
        expected: &ResourcePath,
    ) -> Result<bool, ResourceError> {
        let canonical = std::fs::canonicalize(full_path)
            .map_err(|err| ResourceError::from(SourceError::Pal(PalError::from_io_error(&err))))?;
        let expected_segments: Vec<&str> = expected.canonical().split('\\').collect();
        let mut actual_segments = Vec::with_capacity(expected_segments.len());
        for comp in canonical.components().rev().take(expected_segments.len()) {
            match comp.as_os_str().to_str() {
                Some(s) => actual_segments.push(s),
                None => return Ok(false),
            }
        }
        if actual_segments.len() != expected_segments.len() {
            return Ok(false);
        }
        actual_segments.reverse();
        Ok(actual_segments == expected_segments)
    }

    pub fn read_disk_file(
        &self,
        fs_path: &Path,
        expected: &FileObjectIdentity,
        range: &VerifiedByteRange,
        limits: &ResourceLimits,
        cancel: Option<&CancelToken>,
        strict_publication: bool,
    ) -> Result<Vec<u8>, ResourceError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(ResourceError::from(SourceError::Cancelled {
                offset: range.offset,
                bytes_read: 0,
            }));
        }
        if range.compression != EntryCompression::Uncompressed
            || range.offset != 0
            || range.stored_len != expected.snapshot.byte_len
            || range.logical_len != expected.snapshot.byte_len
        {
            return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
        }

        if strict_publication {
            return Err(ResourceError::from(SourceError::ImmutabilityUnproven {
                reason: ck_io::UnprovenReason::HandleReleased,
                generation: expected.generation,
            }));
        }

        let gen = self.generation_counter.allocate()?;
        let mut file_source = match FileSource::open_with_share_mode(fs_path, self.share_mode, gen)
        {
            Ok(fs) => fs,
            Err(SourceError::Pal(err)) if err.kind == PalErrorKind::NotFound => {
                return Err(ResourceError::from(SourceError::StaleSource {
                    reason: ck_io::StaleReason::PathMissing,
                    generation: expected.generation,
                }));
            }
            Err(err) => return Err(ResourceError::from(err)),
        };

        compare_snapshots(
            &expected.snapshot,
            &file_source.file_identity().snapshot,
            true,
            expected.generation,
        )?;

        let res = read_uncompressed_from_source(&file_source, range, limits, cancel, false);
        if res.is_ok() {
            file_source.validate_handle()?;
            file_source.validate_path_target()?;
            compare_snapshots(
                &expected.snapshot,
                &file_source.file_identity().snapshot,
                false,
                expected.generation,
            )?;
        }
        file_source.close();
        res
    }
}

pub fn resolve_explicit_stream(
    stream_id: ExplicitStreamId,
    label: impl Into<String>,
    source: &dyn ByteSource,
    request_path: ResourcePath,
    domain: ResourceDomain,
    operation: ResourceOperation,
    explicit_range: Option<(u64, u64)>,
    stamp: LookupStamp,
    strict_publication: bool,
) -> Result<ResolvedResource, ResourceError> {
    source.ensure_open()?;
    if strict_publication {
        let _ = validate_for_publication(source)?;
    } else {
        source.validate_handle()?;
        source.validate_path_target()?;
    }

    let source_len = source.len();
    let (offset, len) = explicit_range.unwrap_or((0, source_len));
    let id = source.identity().clone();
    let range = VerifiedByteRange {
        source_generation: id.generation(),
        source_instance_id: id.instance_id(),
        offset,
        stored_len: len,
        logical_len: len,
        compression: EntryCompression::Uncompressed,
        immutability: source.guarantee(),
    };
    range.verify_bounds_against(source_len)?;

    Ok(ResolvedResource {
        request_path,
        domain,
        operation,
        origin: ResourceOrigin::ExplicitStream {
            stream_id,
            label: label.into(),
            identity: id,
        },
        range,
        policy_provenance: PolicyProvenance::ExplicitStreamDirect,
        stamp,
        candidate_count: 1,
    })
}

pub fn read_explicit_stream(
    source: &dyn ByteSource,
    range: &VerifiedByteRange,
    limits: &ResourceLimits,
    cancel: Option<&CancelToken>,
    strict_publication: bool,
) -> Result<Vec<u8>, ResourceError> {
    if !range.matches_source_identity(source.identity()) || range.immutability != source.guarantee()
    {
        return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
    }
    if range.compression != EntryCompression::Uncompressed || range.stored_len != range.logical_len
    {
        return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
    }
    read_uncompressed_from_source(source, range, limits, cancel, strict_publication)
}

pub(crate) fn read_uncompressed_from_source(
    source: &dyn ByteSource,
    range: &VerifiedByteRange,
    limits: &ResourceLimits,
    cancel: Option<&CancelToken>,
    strict_publication: bool,
) -> Result<Vec<u8>, ResourceError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(ResourceError::from(SourceError::Cancelled {
            offset: range.offset,
            bytes_read: 0,
        }));
    }
    if range.compression != EntryCompression::Uncompressed || range.stored_len != range.logical_len
    {
        return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
    }
    source.ensure_open()?;
    if strict_publication {
        let _ = validate_for_publication(source)?;
    } else {
        source.validate_handle()?;
        source.validate_path_target()?;
    }

    range.verify_bounds_against(source.len())?;

    if range.logical_len > limits.max_read_bytes {
        return Err(ResourceError::new(ResourceErrorKind::BudgetExceeded {
            requested: range.logical_len,
            limit: limits.max_read_bytes,
        }));
    }

    let len_usize = usize::try_from(range.logical_len).map_err(|_| {
        ResourceError::from(SourceError::SizeConversionOverflow {
            value: range.logical_len,
        })
    })?;

    let mut buf = Vec::new();
    buf.try_reserve_exact(len_usize).map_err(|_| {
        ResourceError::new(ResourceErrorKind::AllocationFailed {
            requested: len_usize,
        })
    })?;
    buf.resize(len_usize, 0);

    if len_usize > 0 {
        read_exact_at(source, range.offset, &mut buf, cancel)?;
    }

    if strict_publication {
        let _ = validate_for_publication(source)?;
    } else {
        source.validate_handle()?;
        source.validate_path_target()?;
    }

    Ok(buf)
}
