use ck_io::{compare_snapshots, CancelToken, SourceError};

use crate::catalog::ResourceCatalog;
use crate::error::{InvalidationReason, ResourceError, ResourceErrorKind};
use crate::provider::{
    read_uncompressed_from_source, EntryCompression, LooseDirectoryRoot, ResourceOrigin,
};
use crate::resolve::{
    verify_live_source, verify_resolution_provenance, DefiniteAbsence, ReadOptions,
    ResolvedResource, ResourceLookupOutcome, ResourceRequest,
};

impl ResourceCatalog {
    pub fn verify_resolution(
        &self,
        resolution: &ResolvedResource,
        strict_publication: bool,
    ) -> Result<(), ResourceError> {
        self.ensure_catalog_instance(resolution.stamp.catalog_instance_id)?;
        self.validate_stamp(&resolution.stamp)?;
        self.ensure_path_policy(resolution.request_path.policy())?;
        verify_resolution_provenance(resolution, &self.precedence_policy)?;

        match &resolution.origin {
            ResourceOrigin::ExplicitStream {
                stream_id, label, ..
            } => {
                let slot = self
                    .explicit_streams
                    .iter()
                    .find(|s| s.stream_id == *stream_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if slot.label != *label || slot.path != resolution.request_path {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, slot.source.len())?;
                verify_live_source(slot.source.as_ref(), &resolution.range, strict_publication)
            }
            ResourceOrigin::LooseSource {
                entry_id,
                relative_path,
                ..
            } => {
                let slot = self
                    .loose_entries
                    .iter()
                    .find(|s| s.entry_id == *entry_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if slot.path != *relative_path || slot.path != resolution.request_path {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, slot.source.len())?;
                verify_live_source(slot.source.as_ref(), &resolution.range, strict_publication)?;
                self.reverify_against_open_loose_roots(resolution)
            }
            ResourceOrigin::LooseDiskFile {
                root_id,
                relative_path,
                fs_path,
                file_identity,
                identity,
            } => {
                let root = self
                    .loose_roots
                    .iter()
                    .find(|r| r.root_id() == *root_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if *relative_path != resolution.request_path
                    || *fs_path != root.root_path().join(relative_path.to_relative_path_buf())
                    || !resolution.range.matches_source_identity(identity)
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, file_identity.snapshot.byte_len)?;
                LooseDirectoryRoot::verify_disk_file(fs_path, file_identity)?;
                if strict_publication {
                    return Err(ResourceError::from(SourceError::ImmutabilityUnproven {
                        reason: ck_io::UnprovenReason::HandleReleased,
                        generation: file_identity.generation,
                    }));
                }
                self.reverify_against_open_loose_roots(resolution)
            }
            ResourceOrigin::ArchiveEntry {
                archive_id,
                archive_name,
                attach_index,
                version,
                format,
                verification_status,
                entry_index,
                entry_raw_name,
                ..
            } => {
                let (actual_idx, slot) = self
                    .attached_archives
                    .iter()
                    .enumerate()
                    .find(|(_, a)| a.archive_id == *archive_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                self.ensure_path_policy(slot.archive.path_policy())?;
                slot.archive.validate_freshness(strict_publication)?;
                if !resolution
                    .range
                    .matches_source_identity(slot.archive.source_identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::StaleResult {
                        reason: InvalidationReason::SourceIdentityChanged {
                            recorded_generation: resolution.range.source_generation,
                            current_generation: Some(slot.archive.source_identity().generation()),
                        },
                    }));
                }
                let header = slot.archive.header();
                let meta = slot
                    .archive
                    .entry_meta(*entry_index)
                    .ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;
                let expected_range = slot
                    .archive
                    .verified_range_for_entry(*entry_index)
                    .ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;
                if actual_idx != *attach_index
                    || slot.archive.archive_name() != archive_name
                    || header.version != *version
                    || header.format != *format
                    || slot.archive.verification_status() != *verification_status
                    || slot.archive.entry_raw_name(meta) != entry_raw_name
                    || slot.archive.entry_canonical_name(meta)
                        != resolution.request_path.canonical()
                    || resolution.range != expected_range
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                self.reverify_against_open_loose_roots(resolution)
            }
        }
    }

    pub fn verify_negative_lookup(&self, absence: &DefiniteAbsence) -> Result<(), ResourceError> {
        self.ensure_catalog_instance(absence.stamp.catalog_instance_id)?;
        if !absence.reusable_in_unchanged_space || !self.is_negative_lookup_reusable() {
            return Err(ResourceError::new(
                ResourceErrorKind::NegativeLookupNotReusable,
            ));
        }
        self.validate_stamp(&absence.stamp)?;
        self.ensure_path_policy(absence.request_path.policy())?;
        for slot in &self.explicit_streams {
            slot.source.ensure_open()?;
            slot.source.validate_handle()?;
            slot.source.validate_path_target()?;
        }
        for slot in &self.loose_entries {
            slot.source.ensure_open()?;
            slot.source.validate_handle()?;
            slot.source.validate_path_target()?;
        }
        for slot in &self.attached_archives {
            self.ensure_path_policy(slot.archive.path_policy())?;
            slot.archive.validate_freshness(false)?;
        }
        Ok(())
    }

    pub fn read_resolved(
        &self,
        resolution: &ResolvedResource,
        options: ReadOptions,
        cancel: Option<&CancelToken>,
    ) -> Result<Vec<u8>, ResourceError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(ResourceError::from(SourceError::Cancelled {
                offset: resolution.range.offset,
                bytes_read: 0,
            }));
        }
        self.ensure_catalog_instance(resolution.stamp.catalog_instance_id)?;
        self.ensure_path_policy(resolution.request_path.policy())?;
        if options.verify_stamp {
            self.validate_stamp(&resolution.stamp)?;
        }
        verify_resolution_provenance(resolution, &self.precedence_policy)?;

        match &resolution.origin {
            ResourceOrigin::ExplicitStream {
                stream_id, label, ..
            } => {
                let slot = self
                    .explicit_streams
                    .iter()
                    .find(|s| s.stream_id == *stream_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if slot.label != *label
                    || slot.path != resolution.request_path
                    || !resolution
                        .range
                        .matches_source_identity(slot.source.identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, slot.source.len())?;
                read_uncompressed_from_source(
                    slot.source.as_ref(),
                    &resolution.range,
                    &self.limits,
                    cancel,
                    options.strict_publication,
                )
            }
            ResourceOrigin::LooseSource {
                entry_id,
                relative_path,
                ..
            } => {
                let slot = self
                    .loose_entries
                    .iter()
                    .find(|s| s.entry_id == *entry_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if slot.path != *relative_path
                    || slot.path != resolution.request_path
                    || !resolution
                        .range
                        .matches_source_identity(slot.source.identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, slot.source.len())?;
                if options.verify_stamp {
                    verify_live_source(
                        slot.source.as_ref(),
                        &resolution.range,
                        options.strict_publication,
                    )?;
                    self.reverify_against_open_loose_roots(resolution)?;
                }
                read_uncompressed_from_source(
                    slot.source.as_ref(),
                    &resolution.range,
                    &self.limits,
                    cancel,
                    options.strict_publication,
                )
            }
            ResourceOrigin::LooseDiskFile {
                root_id,
                relative_path,
                fs_path,
                file_identity,
                identity,
            } => {
                let root = self
                    .loose_roots
                    .iter()
                    .find(|r| r.root_id() == *root_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if *relative_path != resolution.request_path
                    || *fs_path != root.root_path().join(relative_path.to_relative_path_buf())
                    || !resolution.range.matches_source_identity(identity)
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, file_identity.snapshot.byte_len)?;
                if options.verify_stamp {
                    LooseDirectoryRoot::verify_disk_file(fs_path, file_identity)?;
                    self.reverify_against_open_loose_roots(resolution)?;
                }
                root.read_disk_file(
                    fs_path,
                    file_identity,
                    &resolution.range,
                    &self.limits,
                    cancel,
                    options.strict_publication,
                )
            }
            ResourceOrigin::ArchiveEntry {
                archive_id,
                archive_name,
                attach_index,
                version,
                format,
                verification_status,
                entry_index,
                entry_raw_name,
                ..
            } => {
                let (actual_idx, slot) = self
                    .attached_archives
                    .iter()
                    .enumerate()
                    .find(|(_, a)| a.archive_id == *archive_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                self.ensure_path_policy(slot.archive.path_policy())?;
                if slot.archive.is_invalidated() {
                    return Err(ResourceError::new(
                        ResourceErrorKind::ArchiveIndexInvalidated {
                            archive_name: slot.archive.archive_name().to_string(),
                        },
                    ));
                }
                if !resolution
                    .range
                    .matches_source_identity(slot.archive.source_identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                let header = slot.archive.header();
                let meta = slot
                    .archive
                    .entry_meta(*entry_index)
                    .ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;
                let expected_range = slot
                    .archive
                    .verified_range_for_entry(*entry_index)
                    .ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;
                if actual_idx != *attach_index
                    || slot.archive.archive_name() != archive_name
                    || header.version != *version
                    || header.format != *format
                    || slot.archive.verification_status() != *verification_status
                    || slot.archive.entry_raw_name(meta) != entry_raw_name
                    || slot.archive.entry_canonical_name(meta)
                        != resolution.request_path.canonical()
                    || resolution.range != expected_range
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                if options.verify_stamp {
                    slot.archive
                        .validate_freshness(options.strict_publication)?;
                    self.reverify_against_open_loose_roots(resolution)?;
                }
                slot.archive.read_entry_payload(
                    *entry_index,
                    &self.limits,
                    cancel,
                    options.strict_publication,
                )
            }
        }
    }

    fn ensure_catalog_instance(
        &self,
        recorded: crate::types::CatalogInstanceId,
    ) -> Result<(), ResourceError> {
        if recorded != self.instance_id {
            return Err(ResourceError::new(ResourceErrorKind::StaleResult {
                reason: InvalidationReason::CatalogInstanceMismatch {
                    recorded,
                    current: self.instance_id,
                },
            }));
        }
        Ok(())
    }

    fn ensure_path_policy(
        &self,
        actual: crate::types::PathPolicyVersion,
    ) -> Result<(), ResourceError> {
        if actual != self.path_policy {
            return Err(ResourceError::new(ResourceErrorKind::PathPolicyMismatch {
                expected: self.path_policy,
                actual,
            }));
        }
        Ok(())
    }

    fn reverify_against_open_loose_roots(
        &self,
        recorded: &ResolvedResource,
    ) -> Result<(), ResourceError> {
        if self.loose_roots.is_empty() {
            return Ok(());
        }
        let req = ResourceRequest::new(
            recorded.domain.clone(),
            recorded.operation,
            recorded.request_path.clone(),
            recorded.stamp.language.clone(),
        );
        let outcome = self.resolve(&req)?;
        match outcome {
            ResourceLookupOutcome::Found(fresh) => {
                if fresh.policy_provenance != recorded.policy_provenance
                    || fresh.candidate_count != recorded.candidate_count
                    || !same_winning_origin(&recorded.origin, &fresh.origin)
                {
                    return Err(ResourceError::new(ResourceErrorKind::StaleResult {
                        reason: InvalidationReason::OpenLooseRootWinnerChanged,
                    }));
                }
                Ok(())
            }
            ResourceLookupOutcome::Ambiguous(_) | ResourceLookupOutcome::NotFound(_) => {
                Err(ResourceError::new(ResourceErrorKind::StaleResult {
                    reason: InvalidationReason::OpenLooseRootWinnerChanged,
                }))
            }
        }
    }
}

fn verify_full_uncompressed_range(
    range: &crate::provider::VerifiedByteRange,
    expected_len: u64,
) -> Result<(), ResourceError> {
    if range.compression != EntryCompression::Uncompressed
        || range.offset != 0
        || range.stored_len != expected_len
        || range.logical_len != expected_len
    {
        return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
    }
    Ok(())
}

fn same_winning_origin(recorded: &ResourceOrigin, fresh: &ResourceOrigin) -> bool {
    match (recorded, fresh) {
        (
            ResourceOrigin::LooseDiskFile {
                root_id: r1,
                fs_path: p1,
                file_identity: fi1,
                ..
            },
            ResourceOrigin::LooseDiskFile {
                root_id: r2,
                fs_path: p2,
                file_identity: fi2,
                ..
            },
        ) => {
            r1 == r2
                && p1 == p2
                && compare_snapshots(&fi1.snapshot, &fi2.snapshot, true, fi1.generation).is_ok()
        }
        _ => recorded == fresh,
    }
}
