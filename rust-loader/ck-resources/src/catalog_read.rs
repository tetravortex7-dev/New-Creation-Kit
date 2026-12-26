use ck_io::CancelToken;

use crate::catalog::ResourceCatalog;
use crate::error::{InvalidationReason, ResourceError, ResourceErrorKind};
use crate::provider::{read_uncompressed_from_source, LooseDirectoryRoot, ResourceOrigin};
use crate::resolve::{verify_live_source, DefiniteAbsence, ReadOptions, ResolvedResource};

impl ResourceCatalog {
    pub fn verify_resolution(
        &self,
        resolution: &ResolvedResource,
        strict_publication: bool,
    ) -> Result<(), ResourceError> {
        self.validate_stamp(&resolution.stamp)?;
        match &resolution.origin {
            ResourceOrigin::ExplicitStream { stream_id, .. } => {
                let slot = self
                    .explicit_streams
                    .iter()
                    .find(|s| s.stream_id == *stream_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                verify_live_source(slot.source.as_ref(), &resolution.range, strict_publication)
            }
            ResourceOrigin::LooseSource { entry_id, .. } => {
                let slot = self
                    .loose_entries
                    .iter()
                    .find(|s| s.entry_id == *entry_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                verify_live_source(slot.source.as_ref(), &resolution.range, strict_publication)
            }
            ResourceOrigin::LooseDiskFile {
                root_id,
                fs_path,
                file_identity,
                ..
            } => {
                let root = self
                    .loose_roots
                    .iter()
                    .find(|r| r.root_id() == *root_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                LooseDirectoryRoot::verify_disk_file(fs_path, file_identity)?;
                if strict_publication {
                    return Err(ResourceError::from(
                        ck_io::SourceError::ImmutabilityUnproven {
                            reason: ck_io::UnprovenReason::HandleReleased,
                            generation: file_identity.generation,
                        },
                    ));
                }
                let _ = root;
                Ok(())
            }
            ResourceOrigin::ArchiveEntry {
                archive_id,
                entry_index,
                ..
            } => {
                let slot = self
                    .attached_archives
                    .iter()
                    .find(|a| a.archive_id == *archive_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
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
                if slot.archive.entry_meta(*entry_index).is_none() {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                slot.archive.validate_freshness(strict_publication)
            }
        }
    }

    pub fn verify_negative_lookup(&self, absence: &DefiniteAbsence) -> Result<(), ResourceError> {
        if !absence.reusable_in_unchanged_space || !self.is_negative_lookup_reusable() {
            return Err(ResourceError::new(
                ResourceErrorKind::NegativeLookupNotReusable,
            ));
        }
        self.validate_stamp(&absence.stamp)?;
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
        if options.verify_stamp {
            self.validate_stamp(&resolution.stamp)?;
        }

        match &resolution.origin {
            ResourceOrigin::ExplicitStream { stream_id, .. } => {
                let slot = self
                    .explicit_streams
                    .iter()
                    .find(|s| s.stream_id == *stream_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if !resolution
                    .range
                    .matches_source_identity(slot.source.identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
                }
                read_uncompressed_from_source(
                    slot.source.as_ref(),
                    &resolution.range,
                    &self.limits,
                    cancel,
                    options.strict_publication,
                )
            }
            ResourceOrigin::LooseSource { entry_id, .. } => {
                let slot = self
                    .loose_entries
                    .iter()
                    .find(|s| s.entry_id == *entry_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if !resolution
                    .range
                    .matches_source_identity(slot.source.identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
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
                fs_path,
                file_identity,
                ..
            } => {
                let root = self
                    .loose_roots
                    .iter()
                    .find(|r| r.root_id() == *root_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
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
                entry_index,
                ..
            } => {
                let slot = self
                    .attached_archives
                    .iter()
                    .find(|a| a.archive_id == *archive_id)
                    .ok_or_else(|| {
                        ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog)
                    })?;
                if !resolution
                    .range
                    .matches_source_identity(slot.archive.source_identity())
                {
                    return Err(ResourceError::new(ResourceErrorKind::RangeMismatch));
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
}
