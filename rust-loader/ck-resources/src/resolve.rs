use crate::error::{AmbiguityReason, InvalidationReason, ResourceError, ResourceErrorKind};
use crate::provider::{CandidateDescriptor, ResourceOrigin, VerifiedByteRange};
use crate::types::{
    AbsenceReason, ArchiveTieOrder, LanguageTag, LookupStamp, PolicyProvenance, PrecedencePolicy,
    ResourceDomain, ResourceOperation, ResourcePath, StandalonePrecedencePolicy,
    StandaloneSourceOrder,
};
use ck_io::{validate_for_publication, ByteSource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRequest {
    pub domain: ResourceDomain,
    pub operation: ResourceOperation,
    pub path: ResourcePath,
    pub language: LanguageTag,
}

impl ResourceRequest {
    pub fn new(
        domain: ResourceDomain,
        operation: ResourceOperation,
        path: ResourcePath,
        language: LanguageTag,
    ) -> Self {
        Self {
            domain,
            operation,
            path,
            language,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadOptions {
    pub strict_publication: bool,
    pub verify_stamp: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            strict_publication: false,
            verify_stamp: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedResource {
    pub request_path: ResourcePath,
    pub domain: ResourceDomain,
    pub operation: ResourceOperation,
    pub origin: ResourceOrigin,
    pub range: VerifiedByteRange,
    pub policy_provenance: PolicyProvenance,
    pub stamp: LookupStamp,
    pub candidate_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefiniteAbsence {
    pub request_path: ResourcePath,
    pub domain: ResourceDomain,
    pub operation: ResourceOperation,
    pub reason: AbsenceReason,
    pub stamp: LookupStamp,
    pub reusable_in_unchanged_space: bool,
    pub searched_loose_roots: usize,
    pub searched_loose_entries: usize,
    pub searched_archives: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmbiguousResource {
    pub request_path: ResourcePath,
    pub domain: ResourceDomain,
    pub operation: ResourceOperation,
    pub reason: AmbiguityReason,
    pub candidates: Vec<CandidateDescriptor>,
    pub stamp: LookupStamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceLookupOutcome {
    Found(ResolvedResource),
    NotFound(DefiniteAbsence),
    Ambiguous(AmbiguousResource),
}

pub(crate) fn compare_stamps(
    recorded: &LookupStamp,
    current: &LookupStamp,
) -> Result<(), ResourceError> {
    if recorded.catalog_instance_id != current.catalog_instance_id {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::CatalogInstanceMismatch {
                recorded: recorded.catalog_instance_id,
                current: current.catalog_instance_id,
            },
        }));
    }
    if recorded.unknown_mutation_epoch != current.unknown_mutation_epoch {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::UnknownMutation {
                recorded_epoch: recorded.unknown_mutation_epoch,
                current_epoch: current.unknown_mutation_epoch,
            },
        }));
    }
    if recorded.language != current.language {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::LanguageChanged {
                recorded: recorded.language.clone(),
                current: current.language.clone(),
            },
        }));
    }
    if recorded.config_version != current.config_version {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::ConfigVersionChanged {
                recorded: recorded.config_version,
                current: current.config_version,
            },
        }));
    }
    if recorded.texture_policy != current.texture_policy {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::TexturePolicyChanged {
                recorded: recorded.texture_policy,
                current: current.texture_policy,
            },
        }));
    }
    if recorded.archive_order_revision != current.archive_order_revision {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::ArchiveListChanged {
                recorded_revision: recorded.archive_order_revision,
                current_revision: current.archive_order_revision,
            },
        }));
    }
    if recorded.plugin_order_revision != current.plugin_order_revision {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::PluginOrderChanged {
                recorded_revision: recorded.plugin_order_revision,
                current_revision: current.plugin_order_revision,
            },
        }));
    }
    if recorded.precedence_revision != current.precedence_revision {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::PrecedencePolicyChanged {
                recorded_revision: recorded.precedence_revision,
                current_revision: current.precedence_revision,
            },
        }));
    }
    if recorded.file_epoch != current.file_epoch {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::FileEpochChanged {
                recorded: recorded.file_epoch,
                current: current.file_epoch,
            },
        }));
    }
    if recorded.catalog_epoch != current.catalog_epoch {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::CatalogEpochChanged {
                recorded: recorded.catalog_epoch,
                current: current.catalog_epoch,
            },
        }));
    }
    Ok(())
}

pub(crate) fn verify_live_source(
    source: &dyn ByteSource,
    range: &VerifiedByteRange,
    strict_publication: bool,
) -> Result<(), ResourceError> {
    if !range.matches_source_identity(source.identity()) {
        return Err(ResourceError::new(ResourceErrorKind::StaleResult {
            reason: InvalidationReason::SourceIdentityChanged {
                recorded_generation: range.source_generation,
                current_generation: Some(source.identity().generation()),
            },
        }));
    }
    source.ensure_open()?;
    if strict_publication {
        let _ = validate_for_publication(source)?;
    } else {
        source.validate_handle()?;
        source.validate_path_target()?;
    }
    range.verify_bounds_against(source.len())?;
    Ok(())
}

pub(crate) fn verify_resolution_provenance(
    resolution: &ResolvedResource,
    catalog_policy: &PrecedencePolicy,
) -> Result<(), ResourceError> {
    match (&resolution.origin, &resolution.policy_provenance) {
        (ResourceOrigin::ExplicitStream { .. }, PolicyProvenance::ExplicitStreamDirect) => {
            if resolution.candidate_count != 1 {
                return Err(ResourceError::new(ResourceErrorKind::ProvenanceMismatch));
            }
            Ok(())
        }
        (ResourceOrigin::ExplicitStream { .. }, _)
        | (_, PolicyProvenance::ExplicitStreamDirect) => {
            Err(ResourceError::new(ResourceErrorKind::ProvenanceMismatch))
        }
        (_, PolicyProvenance::SingleCandidateUncontested) => {
            if resolution.candidate_count != 1 {
                return Err(ResourceError::new(ResourceErrorKind::ProvenanceMismatch));
            }
            Ok(())
        }
        (
            _,
            PolicyProvenance::StandaloneNonCk {
                policy_name,
                policy_version,
                source_order,
                archive_tie_order,
            },
        ) => {
            if resolution.candidate_count < 2 {
                return Err(ResourceError::new(ResourceErrorKind::ProvenanceMismatch));
            }
            match catalog_policy {
                PrecedencePolicy::StandaloneNonCk(active)
                    if active.policy_name == *policy_name
                        && active.policy_version == *policy_version
                        && active.source_order == *source_order
                        && active.archive_tie_order == *archive_tie_order =>
                {
                    Ok(())
                }
                _ => Err(ResourceError::new(ResourceErrorKind::ProvenanceMismatch)),
            }
        }
    }
}

pub(crate) fn select_standalone_winner(
    policy: &StandalonePrecedencePolicy,
    candidates: Vec<CandidateDescriptor>,
    request_path: ResourcePath,
    domain: ResourceDomain,
    operation: ResourceOperation,
    stamp: LookupStamp,
) -> Result<ResourceLookupOutcome, ResourceError> {
    let total_candidates = candidates.len();
    let loose_count = candidates.iter().filter(|c| c.origin.is_loose()).count();
    let archive_count = candidates
        .iter()
        .filter(|c| c.origin.archive_attach_index().is_some())
        .count();

    if loose_count > 0 && archive_count > 0 {
        match policy.source_order {
            StandaloneSourceOrder::RequireSingleSourceKind => {
                return Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
                    request_path,
                    domain,
                    operation,
                    reason: AmbiguityReason::UnrankedSourceKinds,
                    candidates,
                    stamp,
                }));
            }
            StandaloneSourceOrder::LooseBeforeArchives => {
                if loose_count > 1 {
                    return Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
                        request_path,
                        domain,
                        operation,
                        reason: AmbiguityReason::MultipleLooseCandidates,
                        candidates,
                        stamp,
                    }));
                }
                let winner = candidates
                    .into_iter()
                    .find(|c| c.origin.is_loose())
                    .ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;
                return Ok(ResourceLookupOutcome::Found(build_standalone_resolution(
                    policy,
                    winner,
                    request_path,
                    domain,
                    operation,
                    stamp,
                    total_candidates,
                )));
            }
            StandaloneSourceOrder::ArchivesBeforeLoose => {
                return select_archive_winner(
                    policy,
                    candidates,
                    request_path,
                    domain,
                    operation,
                    stamp,
                    total_candidates,
                );
            }
        }
    }

    if loose_count > 1 {
        return Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
            request_path,
            domain,
            operation,
            reason: AmbiguityReason::MultipleLooseCandidates,
            candidates,
            stamp,
        }));
    }

    if archive_count > 1 {
        return select_archive_winner(
            policy,
            candidates,
            request_path,
            domain,
            operation,
            stamp,
            total_candidates,
        );
    }

    Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
        request_path,
        domain,
        operation,
        reason: AmbiguityReason::UnrankedSourceKinds,
        candidates,
        stamp,
    }))
}

fn select_archive_winner(
    policy: &StandalonePrecedencePolicy,
    candidates: Vec<CandidateDescriptor>,
    request_path: ResourcePath,
    domain: ResourceDomain,
    operation: ResourceOperation,
    stamp: LookupStamp,
    total_candidates: usize,
) -> Result<ResourceLookupOutcome, ResourceError> {
    let archive_count = candidates
        .iter()
        .filter(|c| c.origin.archive_attach_index().is_some())
        .count();

    if archive_count > 1 && policy.archive_tie_order == ArchiveTieOrder::AmbiguousOnMultipleArchives
    {
        return Ok(ResourceLookupOutcome::Ambiguous(AmbiguousResource {
            request_path,
            domain,
            operation,
            reason: AmbiguityReason::MultipleArchivesNotRanked,
            candidates,
            stamp,
        }));
    }

    let winner = match policy.archive_tie_order {
        ArchiveTieOrder::FirstAttachedWins => candidates
            .into_iter()
            .filter(|c| c.origin.archive_attach_index().is_some())
            .min_by_key(|c| c.origin.archive_attach_index().unwrap_or(usize::MAX)),
        ArchiveTieOrder::LastAttachedWins => candidates
            .into_iter()
            .filter(|c| c.origin.archive_attach_index().is_some())
            .max_by_key(|c| c.origin.archive_attach_index().unwrap_or(0)),
        ArchiveTieOrder::AmbiguousOnMultipleArchives => candidates
            .into_iter()
            .find(|c| c.origin.archive_attach_index().is_some()),
    };

    let winner = winner.ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;
    Ok(ResourceLookupOutcome::Found(build_standalone_resolution(
        policy,
        winner,
        request_path,
        domain,
        operation,
        stamp,
        total_candidates,
    )))
}

fn build_standalone_resolution(
    policy: &StandalonePrecedencePolicy,
    winner: CandidateDescriptor,
    request_path: ResourcePath,
    domain: ResourceDomain,
    operation: ResourceOperation,
    stamp: LookupStamp,
    candidate_count: usize,
) -> ResolvedResource {
    ResolvedResource {
        request_path,
        domain,
        operation,
        origin: winner.origin,
        range: winner.range,
        policy_provenance: PolicyProvenance::StandaloneNonCk {
            policy_name: policy.policy_name.clone(),
            policy_version: policy.policy_version,
            source_order: policy.source_order,
            archive_tie_order: policy.archive_tie_order,
        },
        stamp,
        candidate_count,
    }
}
