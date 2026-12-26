#![forbid(unsafe_code)]

pub mod ba2;
pub mod ba2_types;
pub mod catalog;
mod catalog_read;
pub mod error;
pub mod ini;
pub mod provider;
pub mod resolve;
pub mod types;
mod zlib;

pub use ba2::Ba2Archive;
pub use ba2_types::{
    Ba2ArchiveHeader, Ba2ArchiveInfo, Ba2EntryMeta, Ba2FormatType, Ba2SupportPolicy,
    Ba2VerificationStatus, Ba2Version, BA2_GNRL_ENTRY_SIZE, BA2_HEADER_SIZE, BA2_MAGIC,
};
pub use catalog::ResourceCatalog;
pub use error::{
    AmbiguityReason, InvalidationReason, MalformedArchiveKind, PathError, ResourceError,
    ResourceErrorKind, UnsupportedFeatureKind,
};
pub use ini::{
    is_texture_archive_name, plan_ckpe_archive_attachments, ArchiveAttachmentPlan,
    AttachmentPlanProvenance, IniArchiveConfig, IniArchiveKeys, PlannedArchiveAttachment,
    PlannedArchiveKind, CKPE_PRIMARY_TEXTURE_ARCHIVE, INI_NONE_SENTINEL,
};
pub use provider::{
    read_explicit_stream, resolve_explicit_stream, ArchiveId, CandidateDescriptor,
    EntryCompression, ExplicitStreamId, LooseDirectoryRoot, LooseEntryId, LooseRootId,
    ResourceOrigin, VerifiedByteRange,
};
pub use resolve::{
    AmbiguousResource, DefiniteAbsence, ReadOptions, ResolvedResource, ResourceLookupOutcome,
    ResourceRequest,
};
pub use types::{
    AbsenceReason, ArchiveTieOrder, CatalogInstanceId, ConfigVersion, FileEpoch, LanguageScope,
    LanguageTag, LookupStamp, PathPolicyVersion, PolicyProvenance, PrecedencePolicy,
    ResourceDomain, ResourceLimits, ResourceOperation, ResourcePath, StandalonePrecedencePolicy,
    StandaloneSourceOrder, TexturePolicy,
};
