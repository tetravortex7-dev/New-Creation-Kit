use ck_fields::{
    EditorIdOwned, EditorIdView, FormIdFact, OpaqueBlockReason, RecordFactsOwned, RemapSafety,
    SchemaCoverage, SpanSpace,
};
use ck_format::{
    ByteSpan, FourCc, GroupHeader, GroupLabelKind, GroupType, HedrFields, RecordHeader,
    RECORD_FLAG_COMPRESSED,
};
use ck_io::SourceIdentity;
use ck_keys::{
    FormNamespaceClass, NamespaceRelation, ProvenanceKind, SessionFormKey, SessionPluginSlot,
    StableFormKey, UnresolvedStatus,
};
use ck_masters::{PluginHeaderFlags, PluginKey, PluginRole, SourceRevision};

use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{FormHandle, GroupHandle, PluginIdx, UnkeyedRecordHandle, VersionHandle};

pub const RECORD_FLAG_DELETED: u32 = 0x0000_0020;
pub const RECORD_FLAG_QUEST_OR_PERSISTENT: u32 = 0x0000_0400;
pub const RECORD_FLAG_INITIALLY_DISABLED: u32 = 0x0000_0800;
pub const RECORD_FLAG_IGNORED: u32 = 0x0000_1000;
pub const KNOWN_INSPECTED_RECORD_FLAGS_MASK: u32 = RECORD_FLAG_DELETED
    | RECORD_FLAG_QUEST_OR_PERSISTENT
    | RECORD_FLAG_INITIALLY_DISABLED
    | RECORD_FLAG_IGNORED
    | RECORD_FLAG_COMPRESSED;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawRecordFlags(pub u32);

impl RawRecordFlags {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }

    pub const fn is_deleted(self) -> bool {
        (self.0 & RECORD_FLAG_DELETED) != 0
    }

    pub const fn is_ignored(self) -> bool {
        (self.0 & RECORD_FLAG_IGNORED) != 0
    }

    pub const fn is_initially_disabled(self) -> bool {
        (self.0 & RECORD_FLAG_INITIALLY_DISABLED) != 0
    }

    pub const fn has_quest_or_persistent_bit(self) -> bool {
        (self.0 & RECORD_FLAG_QUEST_OR_PERSISTENT) != 0
    }

    pub const fn is_file_compressed_bit(self) -> bool {
        (self.0 & RECORD_FLAG_COMPRESSED) != 0
    }

    pub const fn unknown_bits(self) -> u32 {
        self.0 & !KNOWN_INSPECTED_RECORD_FLAGS_MASK
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContributionKind {
    InitialOwnDefinition,
    OverrideOfOwnDefinition,
    InjectedDefinition,
    OverrideOfInjected {
        injector: PluginIdx,
    },
    UnverifiedForeignContribution,
    DuplicateInSamePlugin {
        prior_in_plugin_count: u32,
        first_in_plugin: VersionHandle,
        base_relation: NamespaceRelation,
    },
}

impl ContributionKind {
    pub const fn is_duplicate_in_same_plugin(self) -> bool {
        matches!(self, Self::DuplicateInSamePlugin { .. })
    }

    pub const fn is_confirmed_injection(self) -> bool {
        matches!(
            self,
            Self::InjectedDefinition | Self::OverrideOfInjected { .. }
        )
    }

    pub const fn is_unverified_foreign(self) -> bool {
        matches!(self, Self::UnverifiedForeignContribution)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginIngestState {
    NotIngested,
    InProgress,
    Partial,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tes4RecordSummary {
    pub record_seq: u64,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub header: RecordHeader,
    pub hedr: Option<HedrFields>,
    pub remap_safety: RemapSafety,
    pub retained_fields: Option<Box<RecordFactsOwned>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRecord {
    pub idx: PluginIdx,
    pub plan_index: usize,
    pub key: PluginKey,
    pub revision: Option<SourceRevision>,
    pub source_identity: SourceIdentity,
    pub slot: SessionPluginSlot,
    pub role: PluginRole,
    pub header_flags: PluginHeaderFlags,
    pub hedr: HedrFields,
    pub file_localized: bool,
    pub ingest_state: PluginIngestState,
    pub tes4: Option<Tes4RecordSummary>,
    pub root_groups: Vec<GroupHandle>,
    pub all_groups: Vec<GroupHandle>,
    pub versions: Vec<VersionHandle>,
    pub unkeyed_records: Vec<UnkeyedRecordHandle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionParseState {
    Parsed {
        schema_coverage: SchemaCoverage,
        known_field_count: u32,
        opaque_field_count: u32,
        form_ref_count: u32,
    },
    OpaqueRecord {
        reason: OpaqueBlockReason,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvenEditorId {
    raw_bytes: Box<[u8]>,
    text_len: usize,
    nul_terminated: bool,
    has_interior_nul: bool,
}

impl ProvenEditorId {
    pub fn from_view(view: EditorIdView<'_>) -> Result<Self, RegistryError> {
        let (expected_text_len, expected_nul_terminated, expected_has_interior_nul) =
            validate_raw_edid_fields(
                view.raw_bytes,
                view.text_bytes.len(),
                view.nul_terminated,
                view.has_interior_nul,
            )?;
        if view.text_bytes != &view.raw_bytes[..expected_text_len] {
            return Err(RegistryError::new(RegistryErrorKind::InvalidEditorId {
                reason: "EditorIdView text_bytes diverges from raw_bytes prefix",
            }));
        }
        let mut owned = Vec::new();
        owned.try_reserve_exact(view.raw_bytes.len()).map_err(|_| {
            RegistryError::new(RegistryErrorKind::AllocationFailed {
                requested: view.raw_bytes.len(),
            })
        })?;
        owned.extend_from_slice(view.raw_bytes);
        Ok(Self {
            raw_bytes: owned.into_boxed_slice(),
            text_len: expected_text_len,
            nul_terminated: expected_nul_terminated,
            has_interior_nul: expected_has_interior_nul,
        })
    }

    pub fn from_owned(owned: EditorIdOwned) -> Result<Self, RegistryError> {
        let (expected_text_len, expected_nul_terminated, expected_has_interior_nul) =
            validate_raw_edid_fields(
                &owned.raw_bytes,
                owned.text_len,
                owned.nul_terminated,
                owned.has_interior_nul,
            )?;
        let raw_bytes = if owned.raw_bytes.len() == owned.raw_bytes.capacity() {
            owned.raw_bytes.into_boxed_slice()
        } else {
            let mut exact = Vec::new();
            exact
                .try_reserve_exact(owned.raw_bytes.len())
                .map_err(|_| {
                    RegistryError::new(RegistryErrorKind::AllocationFailed {
                        requested: owned.raw_bytes.len(),
                    })
                })?;
            exact.extend_from_slice(&owned.raw_bytes);
            exact.into_boxed_slice()
        };
        Ok(Self {
            raw_bytes,
            text_len: expected_text_len,
            nul_terminated: expected_nul_terminated,
            has_interior_nul: expected_has_interior_nul,
        })
    }

    pub(crate) fn from_validated_slice(
        raw_bytes: &[u8],
        text_len: usize,
        nul_terminated: bool,
        has_interior_nul: bool,
    ) -> Result<Self, RegistryError> {
        let mut exact = Vec::new();
        exact.try_reserve_exact(raw_bytes.len()).map_err(|_| {
            RegistryError::new(RegistryErrorKind::AllocationFailed {
                requested: raw_bytes.len(),
            })
        })?;
        exact.extend_from_slice(raw_bytes);
        Ok(Self {
            raw_bytes: exact.into_boxed_slice(),
            text_len,
            nul_terminated,
            has_interior_nul,
        })
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw_bytes
    }

    pub fn text_bytes(&self) -> &[u8] {
        &self.raw_bytes[..self.text_len]
    }

    pub const fn text_len(&self) -> usize {
        self.text_len
    }

    pub const fn nul_terminated(&self) -> bool {
        self.nul_terminated
    }

    pub const fn has_interior_nul(&self) -> bool {
        self.has_interior_nul
    }

    pub const fn is_empty_text(&self) -> bool {
        self.text_len == 0
    }
}

pub(crate) fn validate_raw_edid_fields(
    raw_bytes: &[u8],
    text_len: usize,
    nul_terminated: bool,
    has_interior_nul: bool,
) -> Result<(usize, bool, bool), RegistryError> {
    if text_len > raw_bytes.len() {
        return Err(RegistryError::new(RegistryErrorKind::InvalidEditorId {
            reason: "EditorId text_len exceeds raw_bytes length",
        }));
    }
    let expected_nul_terminated = raw_bytes.last() == Some(&0);
    let expected_text_len = if expected_nul_terminated {
        raw_bytes.len() - 1
    } else {
        raw_bytes.len()
    };
    let expected_has_interior_nul = raw_bytes[..expected_text_len].contains(&0);
    if text_len != expected_text_len
        || nul_terminated != expected_nul_terminated
        || has_interior_nul != expected_has_interior_nul
    {
        return Err(RegistryError::new(RegistryErrorKind::InvalidEditorId {
            reason: "EditorId metadata contradicts raw_bytes NUL layout",
        }));
    }
    Ok((
        expected_text_len,
        expected_nul_terminated,
        expected_has_interior_nul,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRecord {
    pub handle: VersionHandle,
    pub form_handle: FormHandle,
    pub plugin_idx: PluginIdx,
    pub load_order_index: u32,
    pub stream_order: u64,
    pub file_event_index: u64,
    pub record_seq: u64,
    pub raw_header: RecordHeader,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub is_compressed: bool,
    pub span_space: SpanSpace,
    pub parent_group: Option<GroupHandle>,
    pub namespace_idx: PluginIdx,
    pub defining_plugin_idx: Option<PluginIdx>,
    pub relation: NamespaceRelation,
    pub target_class: FormNamespaceClass,
    pub provenance_kind: ProvenanceKind,
    pub contribution_kind: ContributionKind,
    pub parse_state: VersionParseState,
    pub remap_safety: RemapSafety,
    pub editor_ids: Vec<ProvenEditorId>,
    pub retained_fields: Option<Box<RecordFactsOwned>>,
}

impl VersionRecord {
    pub const fn record_type(&self) -> FourCc {
        self.raw_header.record_type
    }

    pub const fn raw_flags(&self) -> RawRecordFlags {
        RawRecordFlags::new(self.raw_header.flags)
    }

    pub const fn raw_form_id(&self) -> u32 {
        self.raw_header.form_id
    }

    pub fn editor_id(&self) -> Option<&ProvenEditorId> {
        self.editor_ids.first()
    }

    pub fn editor_ids(&self) -> &[ProvenEditorId] {
        &self.editor_ids
    }

    pub fn has_multiple_editor_ids(&self) -> bool {
        self.editor_ids.len() > 1
    }

    pub fn retained_fields(&self) -> Option<&RecordFactsOwned> {
        self.retained_fields.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnkeyedRecord {
    pub handle: UnkeyedRecordHandle,
    pub plugin_idx: PluginIdx,
    pub load_order_index: u32,
    pub stream_order: u64,
    pub file_event_index: u64,
    pub record_seq: u64,
    pub raw_header: RecordHeader,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub is_compressed: bool,
    pub span_space: SpanSpace,
    pub parent_group: Option<GroupHandle>,
    pub form_id_fact: FormIdFact,
    pub parse_state: VersionParseState,
    pub remap_safety: RemapSafety,
    pub editor_ids: Vec<ProvenEditorId>,
    pub retained_fields: Option<Box<RecordFactsOwned>>,
}

impl UnkeyedRecord {
    pub const fn record_type(&self) -> FourCc {
        self.raw_header.record_type
    }

    pub const fn raw_flags(&self) -> RawRecordFlags {
        RawRecordFlags::new(self.raw_header.flags)
    }

    pub fn editor_id(&self) -> Option<&ProvenEditorId> {
        self.editor_ids.first()
    }

    pub fn editor_ids(&self) -> &[ProvenEditorId] {
        &self.editor_ids
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormTypeState {
    Uniform(FourCc),
    Conflicting {
        first_type: FourCc,
        distinct_types: Vec<FourCc>,
    },
}

impl FormTypeState {
    pub const fn uniform_type(&self) -> Option<FourCc> {
        match self {
            Self::Uniform(ty) => Some(*ty),
            Self::Conflicting { .. } => None,
        }
    }

    pub const fn is_conflicting(&self) -> bool {
        matches!(self, Self::Conflicting { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormEntry {
    pub handle: FormHandle,
    pub stable_key: StableFormKey,
    pub session_key: SessionFormKey,
    pub namespace_idx: PluginIdx,
    pub target_class: FormNamespaceClass,
    pub defining_plugin_idx: Option<PluginIdx>,
    pub type_state: FormTypeState,
    pub versions: crate::VersionChain,
}

impl FormEntry {
    pub fn contributions(&self) -> &[VersionHandle] {
        &self.versions
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupParentResolution {
    Resolved {
        stable_key: StableFormKey,
        session_key: Option<SessionFormKey>,
        namespace_idx: PluginIdx,
    },
    Null,
    Unresolved(UnresolvedStatus),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupParentRef {
    pub raw_u32: u32,
    pub resolution: GroupParentResolution,
}

impl GroupParentRef {
    pub fn stable_key(&self) -> Option<&StableFormKey> {
        match &self.resolution {
            GroupParentResolution::Resolved { stable_key, .. } => Some(stable_key),
            GroupParentResolution::Null | GroupParentResolution::Unresolved(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupChildItem {
    Group(GroupHandle),
    Version(VersionHandle),
    UnkeyedRecord(UnkeyedRecordHandle),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupNode {
    pub handle: GroupHandle,
    pub plugin_idx: PluginIdx,
    pub load_order_index: u32,
    pub stream_order: u64,
    pub file_order: u32,
    pub group_id: u64,
    pub parent_group: Option<GroupHandle>,
    pub depth: u32,
    pub header_span: ByteSpan,
    pub total_span: ByteSpan,
    pub header: GroupHeader,
    pub label_kind: GroupLabelKind,
    pub parent_target: Option<GroupParentRef>,
    pub children: Vec<GroupChildItem>,
}

impl GroupNode {
    pub const fn group_type(&self) -> GroupType {
        self.header.group_type()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildGroupMergeStatus {
    UnmergedPhysicalTrees,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildGroupOccurrence {
    pub group_handle: GroupHandle,
    pub plugin_idx: PluginIdx,
    pub load_order_index: u32,
    pub group_type: GroupType,
    pub parent_present_in_same_plugin: bool,
    pub parent_present_in_registry: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentChildGroupsView {
    pub parent_key: StableFormKey,
    pub parent_form_handle: Option<FormHandle>,
    pub merge_status: ChildGroupMergeStatus,
    pub occurrences: Vec<ChildGroupOccurrence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdidMatchMode {
    ExactBytes,
    AsciiCaseInsensitive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdidLookupResult {
    pub mode: EdidMatchMode,
    pub match_count: usize,
    pub versions: Vec<VersionHandle>,
    pub forms: Vec<FormHandle>,
    pub distinct_types: Vec<FourCc>,
    pub is_ambiguous: bool,
    pub has_multiple_forms: bool,
    pub has_multiple_types: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormLayerSummary {
    pub form_handle: FormHandle,
    pub contribution_count: usize,
    pub has_own_definition: bool,
    pub has_override: bool,
    pub has_confirmed_injection: bool,
    pub has_unverified_foreign: bool,
    pub has_duplicate_in_same_plugin: bool,
    pub has_deleted_version: bool,
    pub has_ignored_version: bool,
    pub has_type_conflict: bool,
    pub first_version: VersionHandle,
    pub last_version: VersionHandle,
    pub active_plugin_version: Option<VersionHandle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryStats {
    pub plugin_count: usize,
    pub ingested_plugin_count: usize,
    pub partial_plugin_count: usize,
    pub form_count: usize,
    pub version_count: usize,
    pub unkeyed_record_count: usize,
    pub group_count: usize,
    pub distinct_record_type_count: usize,
    pub distinct_exact_edid_count: usize,
    pub empty_edid_version_count: usize,
    pub orphan_parent_group_count: usize,
    pub unresolved_parent_group_count: usize,
    pub used_edid_bytes: u64,
    pub used_total_memory_bytes: u64,
}
