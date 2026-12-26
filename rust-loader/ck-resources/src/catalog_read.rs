use std::path::Path;

use ck_io::{
    compare_snapshots, CancelToken, FileObjectIdentity, ImmutabilityGuarantee, SourceError,
    UnprovenReason,
};

use crate::catalog::{AttachedArchiveSlot, ExplicitStreamSlot, LooseSourceSlot, ResourceCatalog};
use crate::error::{InvalidationReason, ResourceError, ResourceErrorKind};
use crate::provider::{
    read_uncompressed_from_source, ArchiveId, EntryCompression, LooseDirectoryRoot, ResourceOrigin,
};
use crate::resolve::{
    verify_live_source, verify_resolution_provenance, DefiniteAbsence, ReadOptions,
    ResolvedResource, ResourceLookupOutcome, ResourceRequest,
};

enum ValidatedTarget<'a> {
    ExplicitStream(&'a ExplicitStreamSlot),
    LooseSource(&'a LooseSourceSlot),
    LooseDiskFile {
        root: &'a LooseDirectoryRoot,
        fs_path: &'a Path,
        file_identity: &'a FileObjectIdentity,
    },
    ArchiveEntry {
        slot: &'a AttachedArchiveSlot,
        entry_index: u32,
    },
}

impl ResourceCatalog {
    pub fn verify_resolution(
        &self,
        resolution: &ResolvedResource,
        strict_publication: bool,
    ) -> Result<(), ResourceError> {
        let _ = self.validate_resolution_core(resolution, true, strict_publication)?;
        Ok(())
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
        let target = self.validate_resolution_core(
            resolution,
            options.verify_stamp,
            options.strict_publication,
        )?;

        match target {
            ValidatedTarget::ExplicitStream(slot) => read_uncompressed_from_source(
                slot.source.as_ref(),
                &resolution.range,
                &self.limits,
                cancel,
                options.strict_publication,
            ),
            ValidatedTarget::LooseSource(slot) => read_uncompressed_from_source(
                slot.source.as_ref(),
                &resolution.range,
                &self.limits,
                cancel,
                options.strict_publication,
            ),
            ValidatedTarget::LooseDiskFile {
                root,
                fs_path,
                file_identity,
            } => root.read_disk_file(
                fs_path,
                file_identity,
                &resolution.range,
                &self.limits,
                cancel,
                options.strict_publication,
            ),
            ValidatedTarget::ArchiveEntry { slot, entry_index } => slot.archive.read_entry_payload(
                entry_index,
                &self.limits,
                cancel,
                options.strict_publication,
            ),
        }
    }

    fn validate_resolution_core<'a>(
        &'a self,
        resolution: &'a ResolvedResource,
        verify_stamp: bool,
        strict_publication: bool,
    ) -> Result<ValidatedTarget<'a>, ResourceError> {
        self.ensure_catalog_instance(resolution.stamp.catalog_instance_id)?;
        if verify_stamp {
            self.validate_stamp(&resolution.stamp)?;
        }
        self.ensure_path_policy(resolution.request_path.policy())?;
        verify_resolution_provenance(resolution, &self.precedence_policy)?;

        let target = match &resolution.origin {
            ResourceOrigin::ExplicitStream {
                stream_id,
                label,
                identity,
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
                    || identity != slot.source.identity()
                    || resolution.range.immutability != slot.source.guarantee()
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, slot.source.len())?;
                verify_live_source(slot.source.as_ref(), &resolution.range, strict_publication)?;
                self.confirm_current_winner(resolution)?;
                ValidatedTarget::ExplicitStream(slot)
            }
            ResourceOrigin::LooseSource {
                entry_id,
                relative_path,
                identity,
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
                    || identity != slot.source.identity()
                    || resolution.range.immutability != slot.source.guarantee()
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, slot.source.len())?;
                verify_live_source(slot.source.as_ref(), &resolution.range, strict_publication)?;
                self.validate_dependent_active_archives(None)?;
                self.confirm_current_winner(resolution)?;
                ValidatedTarget::LooseSource(slot)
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
                let expected_immutability = ImmutabilityGuarantee::MetadataOnlyUnproven {
                    reason: UnprovenReason::HandleReleased,
                };
                if *relative_path != resolution.request_path
                    || *fs_path != root.root_path().join(relative_path.to_relative_path_buf())
                    || identity.file_identity() != Some(file_identity)
                    || !resolution.range.matches_source_identity(identity)
                    || resolution.range.immutability != expected_immutability
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                verify_full_uncompressed_range(&resolution.range, file_identity.snapshot.byte_len)?;
                LooseDirectoryRoot::verify_disk_file(fs_path, file_identity)?;
                if strict_publication {
                    return Err(ResourceError::from(SourceError::ImmutabilityUnproven {
                        reason: UnprovenReason::HandleReleased,
                        generation: file_identity.generation,
                    }));
                }
                self.validate_dependent_active_archives(None)?;
                self.confirm_current_winner(resolution)?;
                ValidatedTarget::LooseDiskFile {
                    root,
                    fs_path: fs_path.as_path(),
                    file_identity,
                }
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
                identity,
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
                if identity != slot.archive.source_identity()
                    || !resolution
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
                self.validate_dependent_active_archives(Some(*archive_id))?;
                self.confirm_current_winner(resolution)?;
                ValidatedTarget::ArchiveEntry {
                    slot,
                    entry_index: *entry_index,
                }
            }
        };

        Ok(target)
    }

    fn validate_dependent_active_archives(
        &self,
        skip_archive_id: Option<ArchiveId>,
    ) -> Result<(), ResourceError> {
        for slot in &self.attached_archives {
            if Some(slot.archive_id) == skip_archive_id {
                continue;
            }
            if slot.is_texture_archive && self.texture_policy().blocks_texture_archives() {
                continue;
            }
            if !slot.language_scope.matches(self.active_language()) {
                continue;
            }
            self.ensure_path_policy(slot.archive.path_policy())?;
            slot.archive.validate_freshness(false)?;
        }
        Ok(())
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

    fn confirm_current_winner(&self, recorded: &ResolvedResource) -> Result<(), ResourceError> {
        let req = ResourceRequest::new(
            recorded.domain.clone(),
            recorded.operation,
            recorded.request_path.clone(),
            self.active_language().clone(),
        );
        let outcome = self.resolve(&req)?;
        match outcome {
            ResourceLookupOutcome::Found(fresh) => {
                if fresh.policy_provenance != recorded.policy_provenance
                    || fresh.candidate_count != recorded.candidate_count
                    || !same_winning_origin(&recorded.origin, &fresh.origin)
                {
                    return Err(self.winner_mismatch_error());
                }
                Ok(())
            }
            ResourceLookupOutcome::Ambiguous(_) | ResourceLookupOutcome::NotFound(_) => {
                Err(self.winner_mismatch_error())
            }
        }
    }

    fn winner_mismatch_error(&self) -> ResourceError {
        if !self.loose_roots.is_empty() {
            ResourceError::new(ResourceErrorKind::StaleResult {
                reason: InvalidationReason::OpenLooseRootWinnerChanged,
            })
        } else {
            ResourceError::new(ResourceErrorKind::ProvenanceMismatch)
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
