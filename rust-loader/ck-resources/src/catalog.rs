use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ck_io::{ByteSource, ShareMode, SourceGenerationCounter};
use ck_masters::{LoadOrderPlan, PluginKey, SourceRevision};

use crate::ba2::Ba2Archive;
use crate::error::{AmbiguityReason, ResourceError, ResourceErrorKind};
use crate::ini::is_texture_archive_name;
use crate::provider::{
    ArchiveId, CandidateDescriptor, EntryCompression, ExplicitStreamId, LooseDirectoryRoot,
    LooseEntryId, LooseRootId, ResourceOrigin, VerifiedByteRange,
};
use crate::resolve::{
    compare_stamps, select_standalone_winner, AmbiguousResource, DefiniteAbsence, ResolvedResource,
    ResourceLookupOutcome, ResourceRequest,
};
use crate::types::{
    AbsenceReason, CatalogInstanceId, ConfigVersion, FileEpoch, LanguageScope, LanguageTag,
    LookupStamp, PathPolicyVersion, PolicyProvenance, PrecedencePolicy, ResourceDomain,
    ResourceLimits, ResourcePath, TexturePolicy,
};

pub(crate) struct ExplicitStreamSlot {
    pub(crate) stream_id: ExplicitStreamId,
    pub(crate) label: String,
    pub(crate) path: ResourcePath,
    pub(crate) language_scope: LanguageScope,
    pub(crate) source: Box<dyn ByteSource>,
}

pub(crate) struct LooseSourceSlot {
    pub(crate) entry_id: LooseEntryId,
    pub(crate) path: ResourcePath,
    pub(crate) language_scope: LanguageScope,
    pub(crate) source: Box<dyn ByteSource>,
}

pub(crate) struct AttachedArchiveSlot {
    pub(crate) archive_id: ArchiveId,
    pub(crate) archive: Ba2Archive,
    pub(crate) is_texture_archive: bool,
    pub(crate) language_scope: LanguageScope,
    pub(crate) plugin_key: Option<PluginKey>,
}

pub struct ResourceCatalog {
    pub(crate) instance_id: CatalogInstanceId,
    pub(crate) path_policy: PathPolicyVersion,
    pub(crate) limits: ResourceLimits,
    active_language: LanguageTag,
    config_version: ConfigVersion,
    file_epoch: FileEpoch,
    texture_policy: TexturePolicy,
    pub(crate) precedence_policy: PrecedencePolicy,
    catalog_epoch: u64,
    unknown_mutation_epoch: u64,
    archive_order_revision: u64,
    plugin_order_revision: u64,
    precedence_revision: u64,
    next_id: u64,
    generation_counter: Arc<SourceGenerationCounter>,
    pub(crate) explicit_streams: Vec<ExplicitStreamSlot>,
    pub(crate) loose_entries: Vec<LooseSourceSlot>,
    pub(crate) loose_roots: Vec<LooseDirectoryRoot>,
    pub(crate) attached_archives: Vec<AttachedArchiveSlot>,
    attached_plugins: Vec<PluginKey>,
    attached_plugin_revisions: Vec<(PluginKey, Option<SourceRevision>)>,
}

impl ResourceCatalog {
    pub fn new(
        path_policy: PathPolicyVersion,
        active_language: LanguageTag,
        config_version: ConfigVersion,
        texture_policy: TexturePolicy,
        limits: ResourceLimits,
    ) -> Self {
        Self {
            instance_id: CatalogInstanceId::allocate(),
            path_policy,
            limits,
            active_language,
            config_version,
            file_epoch: FileEpoch::new(1),
            texture_policy,
            precedence_policy: PrecedencePolicy::UnknownNativeCkOrder,
            catalog_epoch: 1,
            unknown_mutation_epoch: 0,
            archive_order_revision: 1,
            plugin_order_revision: 1,
            precedence_revision: 1,
            next_id: 1,
            generation_counter: Arc::new(SourceGenerationCounter::new(1)),
            explicit_streams: Vec::new(),
            loose_entries: Vec::new(),
            loose_roots: Vec::new(),
            attached_archives: Vec::new(),
            attached_plugins: Vec::new(),
            attached_plugin_revisions: Vec::new(),
        }
    }

    pub const fn instance_id(&self) -> CatalogInstanceId {
        self.instance_id
    }

    pub const fn path_policy(&self) -> PathPolicyVersion {
        self.path_policy
    }

    pub const fn limits(&self) -> &ResourceLimits {
        &self.limits
    }

    pub fn active_language(&self) -> &LanguageTag {
        &self.active_language
    }

    pub const fn config_version(&self) -> ConfigVersion {
        self.config_version
    }

    pub const fn file_epoch(&self) -> FileEpoch {
        self.file_epoch
    }

    pub const fn texture_policy(&self) -> TexturePolicy {
        self.texture_policy
    }

    pub fn precedence_policy(&self) -> &PrecedencePolicy {
        &self.precedence_policy
    }

    pub fn attached_archive_names(&self) -> Vec<&str> {
        self.attached_archives
            .iter()
            .map(|slot| slot.archive.archive_name())
            .collect()
    }

    pub fn attached_plugins(&self) -> &[PluginKey] {
        &self.attached_plugins
    }

    pub fn attached_plugin_revisions(&self) -> &[(PluginKey, Option<SourceRevision>)] {
        &self.attached_plugin_revisions
    }

    pub fn current_stamp(&self) -> LookupStamp {
        LookupStamp {
            catalog_instance_id: self.instance_id,
            catalog_epoch: self.catalog_epoch,
            unknown_mutation_epoch: self.unknown_mutation_epoch,
            file_epoch: self.file_epoch,
            config_version: self.config_version,
            language: self.active_language.clone(),
            texture_policy: self.texture_policy,
            archive_order_revision: self.archive_order_revision,
            plugin_order_revision: self.plugin_order_revision,
            precedence_revision: self.precedence_revision,
        }
    }

    pub fn set_language(&mut self, language: LanguageTag) {
        if self.active_language != language {
            self.active_language = language;
            self.bump_catalog_epoch();
        }
    }

    pub fn set_config_version(&mut self, config_version: ConfigVersion) {
        if self.config_version != config_version {
            self.config_version = config_version;
            self.bump_catalog_epoch();
        }
    }

    pub fn set_texture_policy(&mut self, texture_policy: TexturePolicy) {
        if self.texture_policy != texture_policy {
            self.texture_policy = texture_policy;
            self.bump_catalog_epoch();
        }
    }

    pub fn set_precedence_policy(&mut self, policy: PrecedencePolicy) {
        if self.precedence_policy != policy {
            self.precedence_policy = policy;
            self.precedence_revision = self.precedence_revision.saturating_add(1);
            self.bump_catalog_epoch();
        }
    }

    pub fn bump_file_epoch(&mut self) -> FileEpoch {
        self.file_epoch = self.file_epoch.next();
        self.bump_catalog_epoch();
        self.file_epoch
    }

    pub fn invalidate_unknown_mutation(&mut self) {
        self.unknown_mutation_epoch = self.unknown_mutation_epoch.saturating_add(1);
        self.file_epoch = self.file_epoch.next();
        for slot in &mut self.attached_archives {
            if !slot.archive.guarantee().is_strong_for_reuse() {
                slot.archive.invalidate_index();
            }
        }
        self.bump_catalog_epoch();
    }

    pub fn detach_invalidated_archives(&mut self) -> Vec<ArchiveId> {
        let mut removed = Vec::new();
        self.attached_archives.retain(|slot| {
            if slot.archive.is_invalidated() {
                removed.push(slot.archive_id);
                false
            } else {
                true
            }
        });
        if !removed.is_empty() {
            self.archive_order_revision = self.archive_order_revision.saturating_add(1);
            self.file_epoch = self.file_epoch.next();
            self.bump_catalog_epoch();
        }
        removed
    }

    pub fn apply_load_order_plan(&mut self, plan: &LoadOrderPlan) {
        let next_revisions: Vec<(PluginKey, Option<SourceRevision>)> = plan
            .ordered_plugins
            .iter()
            .map(|p| (p.key.clone(), p.revision))
            .collect();
        self.apply_plugin_revisions(next_revisions);
    }

    pub fn apply_plugin_revisions(
        &mut self,
        next_revisions: Vec<(PluginKey, Option<SourceRevision>)>,
    ) {
        if self.attached_plugin_revisions != next_revisions {
            self.attached_plugins = next_revisions.iter().map(|(k, _)| k.clone()).collect();
            self.attached_plugin_revisions = next_revisions;
            self.plugin_order_revision = self.plugin_order_revision.saturating_add(1);
            self.bump_catalog_epoch();
        }
    }

    pub fn register_explicit_stream(
        &mut self,
        label: impl Into<String>,
        path: ResourcePath,
        language_scope: LanguageScope,
        source: Box<dyn ByteSource>,
    ) -> ExplicitStreamId {
        let stream_id = ExplicitStreamId(self.alloc_id());
        let normalized = path.renormalize(self.path_policy);
        self.explicit_streams.push(ExplicitStreamSlot {
            stream_id,
            label: label.into(),
            path: normalized,
            language_scope,
            source,
        });
        self.file_epoch = self.file_epoch.next();
        self.bump_catalog_epoch();
        stream_id
    }

    pub fn remove_explicit_stream(&mut self, stream_id: ExplicitStreamId) -> bool {
        if let Some(pos) = self
            .explicit_streams
            .iter()
            .position(|s| s.stream_id == stream_id)
        {
            self.explicit_streams.remove(pos);
            self.file_epoch = self.file_epoch.next();
            self.bump_catalog_epoch();
            true
        } else {
            false
        }
    }

    pub fn register_loose_source(
        &mut self,
        path: ResourcePath,
        language_scope: LanguageScope,
        source: Box<dyn ByteSource>,
    ) -> LooseEntryId {
        let entry_id = LooseEntryId(self.alloc_id());
        let normalized = path.renormalize(self.path_policy);
        self.loose_entries.push(LooseSourceSlot {
            entry_id,
            path: normalized,
            language_scope,
            source,
        });
        self.file_epoch = self.file_epoch.next();
        self.bump_catalog_epoch();
        entry_id
    }

    pub fn remove_loose_source(&mut self, entry_id: LooseEntryId) -> bool {
        if let Some(pos) = self
            .loose_entries
            .iter()
            .position(|s| s.entry_id == entry_id)
        {
            self.loose_entries.remove(pos);
            self.file_epoch = self.file_epoch.next();
            self.bump_catalog_epoch();
            true
        } else {
            false
        }
    }

    pub fn add_loose_directory_root(
        &mut self,
        root_path: impl Into<PathBuf>,
        share_mode: ShareMode,
        language_scope: LanguageScope,
    ) -> LooseRootId {
        let root_id = LooseRootId(self.alloc_id());
        self.loose_roots.push(LooseDirectoryRoot::new(
            root_id,
            root_path,
            share_mode,
            language_scope,
            Arc::clone(&self.generation_counter),
        ));
        self.file_epoch = self.file_epoch.next();
        self.bump_catalog_epoch();
        root_id
    }

    pub fn remove_loose_directory_root(&mut self, root_id: LooseRootId) -> bool {
        if let Some(pos) = self.loose_roots.iter().position(|r| r.root_id() == root_id) {
            self.loose_roots.remove(pos);
            self.file_epoch = self.file_epoch.next();
            self.bump_catalog_epoch();
            true
        } else {
            false
        }
    }

    pub fn try_attach_archive(
        &mut self,
        archive: Ba2Archive,
        language_scope: LanguageScope,
        plugin_key: Option<PluginKey>,
    ) -> Result<ArchiveId, ResourceError> {
        let is_texture = is_texture_archive_name(archive.archive_name());
        self.try_attach_archive_with_texture_flag(archive, is_texture, language_scope, plugin_key)
    }

    pub fn try_attach_archive_with_texture_flag(
        &mut self,
        archive: Ba2Archive,
        is_texture_archive: bool,
        language_scope: LanguageScope,
        plugin_key: Option<PluginKey>,
    ) -> Result<ArchiveId, ResourceError> {
        if archive.path_policy() != self.path_policy {
            return Err(ResourceError::new(ResourceErrorKind::PathPolicyMismatch {
                expected: self.path_policy,
                actual: archive.path_policy(),
            }));
        }
        if archive.is_invalidated() {
            return Err(ResourceError::new(
                ResourceErrorKind::ArchiveIndexInvalidated {
                    archive_name: archive.archive_name().to_string(),
                },
            ));
        }
        Ok(self.attach_archive_with_texture_flag(
            archive,
            is_texture_archive,
            language_scope,
            plugin_key,
        ))
    }

    pub fn attach_archive(
        &mut self,
        archive: Ba2Archive,
        language_scope: LanguageScope,
        plugin_key: Option<PluginKey>,
    ) -> ArchiveId {
        let is_texture = is_texture_archive_name(archive.archive_name());
        self.attach_archive_with_texture_flag(archive, is_texture, language_scope, plugin_key)
    }

    pub fn attach_archive_with_texture_flag(
        &mut self,
        archive: Ba2Archive,
        is_texture_archive: bool,
        language_scope: LanguageScope,
        plugin_key: Option<PluginKey>,
    ) -> ArchiveId {
        let archive_id = ArchiveId(self.alloc_id());
        self.attached_archives.push(AttachedArchiveSlot {
            archive_id,
            archive,
            is_texture_archive,
            language_scope,
            plugin_key,
        });
        self.archive_order_revision = self.archive_order_revision.saturating_add(1);
        self.file_epoch = self.file_epoch.next();
        self.bump_catalog_epoch();
        archive_id
    }

    pub fn detach_archive(&mut self, archive_id: ArchiveId) -> bool {
        if let Some(pos) = self
            .attached_archives
            .iter()
            .position(|a| a.archive_id == archive_id)
        {
            self.attached_archives.remove(pos);
            self.archive_order_revision = self.archive_order_revision.saturating_add(1);
            self.file_epoch = self.file_epoch.next();
            self.bump_catalog_epoch();
            true
        } else {
            false
        }
    }

    pub fn reorder_archives(&mut self, new_order: &[ArchiveId]) -> Result<(), ResourceError> {
        let count = self.attached_archives.len();
        if new_order.len() != count {
            return Err(ResourceError::new(
                ResourceErrorKind::SourceNotFoundInCatalog,
            ));
        }
        let mut id_to_pos = HashMap::with_capacity(count);
        for (idx, slot) in self.attached_archives.iter().enumerate() {
            id_to_pos.insert(slot.archive_id, idx);
        }
        let mut seen = vec![false; count];
        let mut permutation = Vec::with_capacity(count);
        for &target_id in new_order {
            let &old_idx = id_to_pos
                .get(&target_id)
                .ok_or_else(|| ResourceError::new(ResourceErrorKind::SourceNotFoundInCatalog))?;
            if seen[old_idx] {
                return Err(ResourceError::new(
                    ResourceErrorKind::SourceNotFoundInCatalog,
                ));
            }
            seen[old_idx] = true;
            permutation.push(old_idx);
        }

        let mut old_slots: Vec<Option<AttachedArchiveSlot>> =
            self.attached_archives.drain(..).map(Some).collect();
        let mut reordered = Vec::with_capacity(count);
        for old_idx in permutation {
            if let Some(slot) = old_slots[old_idx].take() {
                reordered.push(slot);
            }
        }
        self.attached_archives = reordered;
        self.archive_order_revision = self.archive_order_revision.saturating_add(1);
        self.bump_catalog_epoch();
        Ok(())
    }

    pub fn validate_stamp(&self, stamp: &LookupStamp) -> Result<(), ResourceError> {
        compare_stamps(stamp, &self.current_stamp())
    }

    pub fn is_negative_lookup_reusable(&self) -> bool {
        if !self.loose_roots.is_empty() {
            return false;
        }
        let all_streams_strong = self
            .explicit_streams
            .iter()
            .all(|s| s.source.guarantee().is_strong_for_reuse());
        let all_loose_strong = self
            .loose_entries
            .iter()
            .all(|s| s.source.guarantee().is_strong_for_reuse());
        let all_archives_strong = self.attached_archives.iter().all(|a| {
            !a.archive.is_invalidated()
                && a.archive.path_policy() == self.path_policy
                && a.archive.guarantee().is_strong_for_reuse()
        });
        all_streams_strong && all_loose_strong && all_archives_strong
    }

    pub fn resolve(
        &self,
        request: &ResourceRequest,
    ) -> Result<ResourceLookupOutcome, ResourceError> {
        if request.language != self.active_language {
            return Err(ResourceError::new(ResourceErrorKind::LanguageMismatch {
                requested: request.language.clone(),
                active: self.active_language.clone(),
            }));
        }
        if request.path.policy() != self.path_policy {
            return Err(ResourceError::new(ResourceErrorKind::PathPolicyMismatch {
                expected: self.path_policy,
                actual: request.path.policy(),
            }));
        }

        let stamp = self.current_stamp();
        let query_path = &request.path;

        if request.domain == ResourceDomain::Textures
            && self.texture_policy.blocks_textures_domain()
        {
            return Ok(ResourceLookupOutcome::NotFound(DefiniteAbsence {
                request_path: query_path.clone(),
                domain: request.domain.clone(),
                operation: request.operation,
                reason: AbsenceReason::TexturesDisabledByPolicy,
                stamp,
                reusable_in_unchanged_space: self.is_negative_lookup_reusable(),
                searched_loose_roots: 0,
                searched_loose_entries: 0,
                searched_archives: 0,
            }));
        }

        let mut explicit_candidates = Vec::new();
        for slot in &self.explicit_streams {
            if slot.language_scope.matches(&self.active_language) && &slot.path == query_path {
                slot.source.ensure_open()?;
                slot.source.validate_handle()?;
                slot.source.validate_path_target()?;
                let id = slot.source.identity().clone();
                let len = slot.source.len();
                explicit_candidates.push(CandidateDescriptor {
                    origin: ResourceOrigin::ExplicitStream {
                        stream_id: slot.stream_id,
                        label: slot.label.clone(),
                        identity: id.clone(),
                    },
                    range: VerifiedByteRange {
                        source_generation: id.generation(),
                        source_instance_id: id.instance_id(),
                        offset: 0,
                        stored_len: len,
                        logical_len: len,
                        compression: EntryCompression::Uncompressed,
                        immutability: slot.source.guarantee(),
                    },
                });
            }
        }

        if explicit_candidates.len() == 1 {
            let winner = explicit_candidates.remove(0);
            return Ok(ResourceLookupOutcome::Found(ResolvedResource {
                request_path: query_path.clone(),
                domain: request.domain.clone(),
                operation: request.operation,
                origin: winner.origin,
                range: winner.range,
                policy_provenance: PolicyProvenance::ExplicitStreamDirect,
                stamp,
                candidate_count: 1,
            }));
        }
        if explicit_candidates.len() > 1 {
            return Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
                request_path: query_path.clone(),
                domain: request.domain.clone(),
                operation: request.operation,
                reason: AmbiguityReason::MultipleLooseCandidates,
                candidates: explicit_candidates,
                stamp,
            }));
        }

        let mut candidates = Vec::new();
        let mut searched_loose_entries: usize = 0;
        let mut searched_loose_roots: usize = 0;
        let mut searched_archives: usize = 0;
        let mut duplicate_archive_name: Option<String> = None;

        for slot in &self.loose_entries {
            if !slot.language_scope.matches(&self.active_language) {
                continue;
            }
            searched_loose_entries += 1;
            if &slot.path == query_path {
                slot.source.ensure_open()?;
                slot.source.validate_handle()?;
                slot.source.validate_path_target()?;
                let id = slot.source.identity().clone();
                let len = slot.source.len();
                candidates.push(CandidateDescriptor {
                    origin: ResourceOrigin::LooseSource {
                        entry_id: slot.entry_id,
                        relative_path: slot.path.clone(),
                        identity: id.clone(),
                    },
                    range: VerifiedByteRange {
                        source_generation: id.generation(),
                        source_instance_id: id.instance_id(),
                        offset: 0,
                        stored_len: len,
                        logical_len: len,
                        compression: EntryCompression::Uncompressed,
                        immutability: slot.source.guarantee(),
                    },
                });
            }
        }

        for root in &self.loose_roots {
            if !root.language_scope().matches(&self.active_language) {
                continue;
            }
            searched_loose_roots += 1;
            if let Some(candidate) = root.probe(query_path)? {
                candidates.push(candidate);
            }
        }

        for (attach_index, slot) in self.attached_archives.iter().enumerate() {
            if slot.is_texture_archive && self.texture_policy.blocks_texture_archives() {
                continue;
            }
            if !slot.language_scope.matches(&self.active_language) {
                continue;
            }
            if slot.archive.path_policy() != self.path_policy {
                return Err(ResourceError::new(ResourceErrorKind::PathPolicyMismatch {
                    expected: self.path_policy,
                    actual: slot.archive.path_policy(),
                }));
            }
            searched_archives += 1;
            slot.archive.validate_freshness(false)?;
            let matches = slot.archive.find_matching_entries_slice(query_path)?;
            if matches.len() > 1 && duplicate_archive_name.is_none() {
                duplicate_archive_name = Some(slot.archive.archive_name().to_string());
            }
            for &entry_index in matches {
                if let (Some(meta), Some(range)) = (
                    slot.archive.entry_meta(entry_index),
                    slot.archive.verified_range_for_entry(entry_index),
                ) {
                    let header = slot.archive.header();
                    candidates.push(CandidateDescriptor {
                        origin: ResourceOrigin::ArchiveEntry {
                            archive_id: slot.archive_id,
                            archive_name: slot.archive.archive_name().to_string(),
                            attach_index,
                            version: header.version,
                            format: header.format,
                            verification_status: slot.archive.verification_status(),
                            entry_index,
                            entry_raw_name: slot.archive.entry_raw_name(meta).to_string(),
                            identity: slot.archive.source_identity().clone(),
                        },
                        range,
                    });
                }
            }
        }

        if candidates.is_empty() {
            return Ok(ResourceLookupOutcome::NotFound(DefiniteAbsence {
                request_path: query_path.clone(),
                domain: request.domain.clone(),
                operation: request.operation,
                reason: AbsenceReason::NotFoundInActiveSources,
                stamp,
                reusable_in_unchanged_space: self.is_negative_lookup_reusable(),
                searched_loose_roots,
                searched_loose_entries,
                searched_archives,
            }));
        }

        if let Some(archive_name) = duplicate_archive_name {
            return Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
                request_path: query_path.clone(),
                domain: request.domain.clone(),
                operation: request.operation,
                reason: AmbiguityReason::DuplicateEntryInSameArchive { archive_name },
                candidates,
                stamp,
            }));
        }

        if candidates.len() == 1 {
            let winner = candidates.remove(0);
            return Ok(ResourceLookupOutcome::Found(ResolvedResource {
                request_path: query_path.clone(),
                domain: request.domain.clone(),
                operation: request.operation,
                origin: winner.origin,
                range: winner.range,
                policy_provenance: PolicyProvenance::SingleCandidateUncontested,
                stamp,
                candidate_count: 1,
            }));
        }

        match &self.precedence_policy {
            PrecedencePolicy::UnknownNativeCkOrder => {
                Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
                    request_path: query_path.clone(),
                    domain: request.domain.clone(),
                    operation: request.operation,
                    reason: AmbiguityReason::UnknownNativeCkPrecedence,
                    candidates,
                    stamp,
                }))
            }
            PrecedencePolicy::StandaloneNonCk(standalone) => select_standalone_winner(
                standalone,
                candidates,
                query_path.clone(),
                request.domain.clone(),
                request.operation,
                stamp,
            ),
        }
    }

    pub fn attached_plugin_for_archive(&self, archive_id: ArchiveId) -> Option<&PluginKey> {
        self.attached_archives
            .iter()
            .find(|s| s.archive_id == archive_id)
            .and_then(|s| s.plugin_key.as_ref())
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn bump_catalog_epoch(&mut self) {
        self.catalog_epoch = self.catalog_epoch.saturating_add(1);
    }
}
