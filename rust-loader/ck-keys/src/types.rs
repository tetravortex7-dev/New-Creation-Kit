use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;

use ck_format::FourCc;
use ck_masters::{NamePolicyVersion, PluginKey, ResolvedPlugin, SourceRevision};

use crate::error::KeyError;
use crate::profile::{FormNamespaceClass, KeyProfile, LocalValidationOutcome};
use crate::{LIGHT_LOCAL_MAX, REGULAR_LOCAL_MAX};

static NEXT_SESSION_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionInstanceId(u64);

impl SessionInstanceId {
    pub(crate) fn allocate() -> Self {
        Self(NEXT_SESSION_INSTANCE_ID.fetch_add(1, AtomicOrdering::Relaxed))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionGeneration(u64);

impl SessionGeneration {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    pub fn checked_next(self) -> Result<Self, KeyError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(KeyError::SessionGenerationExhausted)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalFormNumber(u32);

impl LocalFormNumber {
    pub fn new(
        raw: u32,
        class: FormNamespaceClass,
        profile: &KeyProfile,
    ) -> Result<Self, KeyError> {
        profile.validate()?;
        match profile.check_local_value(raw, class, None)? {
            LocalValidationOutcome::Valid => Ok(Self(raw)),
            LocalValidationOutcome::PreserveZeroLocal => Err(KeyError::LocalIdZeroNotAllowed {
                target_plugin: None,
                target_class: class,
            }),
            LocalValidationOutcome::UnconfirmedLightLowerBound { threshold } => {
                Err(KeyError::UnconfirmedLightLowerBound {
                    target_plugin: None,
                    hedr_version_bits: None,
                    local_value: raw,
                    threshold,
                })
            }
        }
    }

    pub fn from_regular_24(raw: u32) -> Result<Self, KeyError> {
        let upper = raw & !REGULAR_LOCAL_MAX;
        if upper != 0 {
            return Err(KeyError::LocalIdExceedsNamespaceWidth {
                target_plugin: None,
                target_class: FormNamespaceClass::Regular,
                local_value: raw,
                max_allowed: REGULAR_LOCAL_MAX,
                upper_nonzero_bits: upper,
            });
        }
        if raw == 0 {
            return Err(KeyError::LocalIdZeroNotAllowed {
                target_plugin: None,
                target_class: FormNamespaceClass::Regular,
            });
        }
        Ok(Self(raw))
    }

    pub fn from_light_12(raw: u32) -> Result<Self, KeyError> {
        let upper = raw & !LIGHT_LOCAL_MAX;
        if upper != 0 {
            return Err(KeyError::LocalIdExceedsNamespaceWidth {
                target_plugin: None,
                target_class: FormNamespaceClass::Light,
                local_value: raw,
                max_allowed: LIGHT_LOCAL_MAX,
                upper_nonzero_bits: upper,
            });
        }
        if raw == 0 {
            return Err(KeyError::LocalIdZeroNotAllowed {
                target_plugin: None,
                target_class: FormNamespaceClass::Light,
            });
        }
        Ok(Self(raw))
    }

    pub(crate) const fn from_validated_unchecked(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }
}

impl fmt::Display for LocalFormNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:06X}", self.0)
    }
}

#[derive(Debug, Clone)]
pub struct MastTableVersion {
    policy: NamePolicyVersion,
    masters: Arc<[PluginKey]>,
}

impl MastTableVersion {
    pub fn new(policy: NamePolicyVersion, masters: Vec<PluginKey>) -> Self {
        Self {
            policy,
            masters: Arc::from(masters),
        }
    }

    pub fn from_resolved_plugin(policy: NamePolicyVersion, plugin: &ResolvedPlugin) -> Self {
        let masters: Vec<PluginKey> = plugin
            .masters
            .iter()
            .map(|m| m.target_key.clone())
            .collect();
        Self::new(policy, masters)
    }

    pub const fn policy(&self) -> NamePolicyVersion {
        self.policy
    }

    pub fn masters(&self) -> &[PluginKey] {
        &self.masters
    }

    pub fn len(&self) -> usize {
        self.masters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.masters.is_empty()
    }
}

impl PartialEq for MastTableVersion {
    fn eq(&self, other: &Self) -> bool {
        self.policy == other.policy
            && (Arc::ptr_eq(&self.masters, &other.masters) || *self.masters == *other.masters)
    }
}

impl Eq for MastTableVersion {}

impl Hash for MastTableVersion {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.policy.hash(state);
        self.masters.as_ref().hash(state);
    }
}

impl PartialOrd for MastTableVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MastTableVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.policy
            .cmp(&other.policy)
            .then_with(|| self.masters.as_ref().cmp(other.masters.as_ref()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RawFormRole {
    RecordDefinition,
    FieldReference,
    SpecialValue,
    AmbiguousOrUnknown,
    FlaggedAtypicalInjection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawFormContext {
    pub role: RawFormRole,
    pub record_type: Option<FourCc>,
    pub subrecord_type: Option<FourCc>,
    pub record_seq: Option<u64>,
    pub field_offset: Option<u64>,
}

impl RawFormContext {
    pub const fn record_definition(record_type: Option<FourCc>, record_seq: Option<u64>) -> Self {
        Self {
            role: RawFormRole::RecordDefinition,
            record_type,
            subrecord_type: None,
            record_seq,
            field_offset: None,
        }
    }

    pub const fn field_reference(
        record_type: Option<FourCc>,
        subrecord_type: Option<FourCc>,
        record_seq: Option<u64>,
        field_offset: Option<u64>,
    ) -> Self {
        Self {
            role: RawFormRole::FieldReference,
            record_type,
            subrecord_type,
            record_seq,
            field_offset,
        }
    }

    pub const fn special(
        record_type: Option<FourCc>,
        subrecord_type: Option<FourCc>,
        record_seq: Option<u64>,
        field_offset: Option<u64>,
    ) -> Self {
        Self {
            role: RawFormRole::SpecialValue,
            record_type,
            subrecord_type,
            record_seq,
            field_offset,
        }
    }

    pub const fn ambiguous(
        record_type: Option<FourCc>,
        subrecord_type: Option<FourCc>,
        record_seq: Option<u64>,
        field_offset: Option<u64>,
    ) -> Self {
        Self {
            role: RawFormRole::AmbiguousOrUnknown,
            record_type,
            subrecord_type,
            record_seq,
            field_offset,
        }
    }

    pub const fn flagged_atypical_injection(
        record_type: Option<FourCc>,
        record_seq: Option<u64>,
    ) -> Self {
        Self {
            role: RawFormRole::FlaggedAtypicalInjection,
            record_type,
            subrecord_type: None,
            record_seq,
            field_offset: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RawFormId {
    raw: u32,
    source_plugin: PluginKey,
    source_revision: Option<SourceRevision>,
    mast_version: MastTableVersion,
    context: RawFormContext,
}

impl RawFormId {
    pub const fn new(
        raw: u32,
        source_plugin: PluginKey,
        source_revision: Option<SourceRevision>,
        mast_version: MastTableVersion,
        context: RawFormContext,
    ) -> Self {
        Self {
            raw,
            source_plugin,
            source_revision,
            mast_version,
            context,
        }
    }

    pub const fn raw(&self) -> u32 {
        self.raw
    }

    pub const fn high_byte(&self) -> u8 {
        (self.raw >> 24) as u8
    }

    pub const fn low_24(&self) -> u32 {
        self.raw & REGULAR_LOCAL_MAX
    }

    pub fn source_plugin(&self) -> &PluginKey {
        &self.source_plugin
    }

    pub const fn source_revision(&self) -> Option<SourceRevision> {
        self.source_revision
    }

    pub fn mast_version(&self) -> &MastTableVersion {
        &self.mast_version
    }

    pub const fn context(&self) -> RawFormContext {
        self.context
    }

    pub fn same_mast_context(&self, other: &Self) -> bool {
        self.source_plugin == other.source_plugin
            && self.source_revision == other.source_revision
            && self.mast_version == other.mast_version
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StableFormKey {
    namespace: PluginKey,
    local: LocalFormNumber,
}

impl StableFormKey {
    pub const fn new(namespace: PluginKey, local: LocalFormNumber) -> Self {
        Self { namespace, local }
    }

    pub fn namespace(&self) -> &PluginKey {
        &self.namespace
    }

    pub const fn local(&self) -> LocalFormNumber {
        self.local
    }
}

impl fmt::Display for StableFormKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.local)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamespaceRelation {
    SelfPlugin,
    Master { mast_index: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProvenanceKind {
    OwnDefinition,
    TargetPresenceUnverified,
    ConfirmedOverride,
    ConfirmedInjection,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FormProvenance {
    pub id_namespace: PluginKey,
    pub defining_plugin: Option<PluginKey>,
    pub layer_plugin: PluginKey,
    pub kind: ProvenanceKind,
}

impl FormProvenance {
    pub fn own_definition(plugin: PluginKey) -> Self {
        Self {
            id_namespace: plugin.clone(),
            defining_plugin: Some(plugin.clone()),
            layer_plugin: plugin,
            kind: ProvenanceKind::OwnDefinition,
        }
    }

    pub fn unverified_target(id_namespace: PluginKey, layer_plugin: PluginKey) -> Self {
        Self {
            id_namespace,
            defining_plugin: None,
            layer_plugin,
            kind: ProvenanceKind::TargetPresenceUnverified,
        }
    }

    pub fn unverified_master_target(id_namespace: PluginKey, layer_plugin: PluginKey) -> Self {
        Self::unverified_target(id_namespace, layer_plugin)
    }

    pub fn confirmed_override(id_namespace: PluginKey, layer_plugin: PluginKey) -> Self {
        Self {
            defining_plugin: Some(id_namespace.clone()),
            id_namespace,
            layer_plugin,
            kind: ProvenanceKind::ConfirmedOverride,
        }
    }

    pub fn confirmed_injection(
        id_namespace: PluginKey,
        defining_plugin: PluginKey,
        layer_plugin: PluginKey,
    ) -> Self {
        Self {
            id_namespace,
            defining_plugin: Some(defining_plugin),
            layer_plugin,
            kind: ProvenanceKind::ConfirmedInjection,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnconfirmedRuleKind {
    LightLowerBound {
        target_plugin: PluginKey,
        target_hedr_version_bits: u32,
        local_value: u32,
        threshold: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnresolvedStatus {
    SpecialContext,
    AmbiguousContext,
    DynamicOrTemporaryRange {
        high_byte: u8,
    },
    ReservedLightRuntimePrefix {
        high_byte: u8,
        master_count: usize,
    },
    MasterIndexOutOfRange {
        raw_index: u8,
        master_count: usize,
    },
    ZeroLocalInNonNullFormId {
        target_plugin: PluginKey,
        raw_index: u8,
    },
    UnconfirmedInjection {
        raw_index: u8,
        master_count: usize,
    },
    UnconfirmedRule {
        reason: UnconfirmedRuleKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFormRef {
    pub raw: RawFormId,
    pub stable_key: StableFormKey,
    pub target_class: FormNamespaceClass,
    pub relation: NamespaceRelation,
    pub provenance: FormProvenance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawResolution {
    Resolved(ResolvedFormRef),
    Null {
        raw: RawFormId,
    },
    Unresolved {
        raw: RawFormId,
        status: UnresolvedStatus,
    },
}

impl RawResolution {
    pub fn raw(&self) -> &RawFormId {
        match self {
            Self::Resolved(resolved) => &resolved.raw,
            Self::Null { raw } | Self::Unresolved { raw, .. } => raw,
        }
    }

    pub fn as_resolved(&self) -> Option<&ResolvedFormRef> {
        match self {
            Self::Resolved(resolved) => Some(resolved),
            Self::Null { .. } | Self::Unresolved { .. } => None,
        }
    }

    pub fn stable_key(&self) -> Option<&StableFormKey> {
        self.as_resolved().map(|r| &r.stable_key)
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null { .. })
    }

    pub fn unresolved_status(&self) -> Option<&UnresolvedStatus> {
        match self {
            Self::Unresolved { status, .. } => Some(status),
            Self::Resolved(_) | Self::Null { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionPluginSlot {
    generation: SessionGeneration,
    slot_index: u16,
    class: FormNamespaceClass,
}

impl SessionPluginSlot {
    pub const fn new(
        generation: SessionGeneration,
        class: FormNamespaceClass,
        slot_index: u16,
    ) -> Self {
        Self {
            generation,
            slot_index,
            class,
        }
    }

    pub const fn generation(self) -> SessionGeneration {
        self.generation
    }

    pub const fn class(self) -> FormNamespaceClass {
        self.class
    }

    pub const fn slot_index(self) -> u16 {
        self.slot_index
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionFormKey {
    generation: SessionGeneration,
    local: LocalFormNumber,
    slot_index: u16,
    class: FormNamespaceClass,
}

impl SessionFormKey {
    pub const fn from_parts(
        generation: SessionGeneration,
        class: FormNamespaceClass,
        slot_index: u16,
        local: LocalFormNumber,
    ) -> Self {
        Self {
            generation,
            local,
            slot_index,
            class,
        }
    }

    pub const fn generation(self) -> SessionGeneration {
        self.generation
    }

    pub const fn class(self) -> FormNamespaceClass {
        self.class
    }

    pub const fn slot_index(self) -> u16 {
        self.slot_index
    }

    pub const fn local(self) -> LocalFormNumber {
        self.local
    }

    pub const fn plugin_slot(self) -> SessionPluginSlot {
        SessionPluginSlot::new(self.generation, self.class, self.slot_index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeFormId {
    generation: SessionGeneration,
    raw: u32,
}

impl RuntimeFormId {
    pub const fn from_boundary_u32(generation: SessionGeneration, raw: u32) -> Self {
        Self { generation, raw }
    }

    pub const fn generation(self) -> SessionGeneration {
        self.generation
    }

    pub const fn raw(self) -> u32 {
        self.raw
    }

    pub const fn high_byte(self) -> u8 {
        (self.raw >> 24) as u8
    }
}

impl fmt::Display for RuntimeFormId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "gen{}:0x{:08X}", self.generation.raw(), self.raw)
    }
}
