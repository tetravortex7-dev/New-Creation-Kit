use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use ck_decode::DecodedRecordView;
use ck_format::{
    parse_record_header, parse_tes4_header, ErrorKind, FormatError, HedrFields, Limits, Tes4Header,
    FOURCC_TES4, RECORD_HEADER_SIZE, TES4_MIN_PAYLOAD_SIZE,
};
use ck_io::{read_exact_at, validate_for_publication, ByteSource, SourceIdentity};
use ck_keys::{
    FormNamespaceClass, KeyProfile, KeySession, PluginKeyResolver, SessionGeneration,
    SessionInstanceId,
};
use ck_masters::{
    extract_plugin_metadata_from_bytes, parse_master_key, parse_plugin_key, CatalogCandidate,
    LoadOrderPlan, MastNulPolicy, NamePolicyVersion, OrderProvenance, PluginHeaderFlags, PluginKey,
    PluginMetadata, RawMasterName, SourceRevision,
};
use ck_prep::{Position, Source};

use crate::error::{FieldError, FieldErrorKind};
use crate::types::SpanSpace;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSourceSnapshot {
    raw_name: Vec<u8>,
    source_identity: SourceIdentity,
    revision: Option<SourceRevision>,
    metadata: PluginMetadata,
}

impl PluginSourceSnapshot {
    pub fn raw_name(&self) -> &[u8] {
        &self.raw_name
    }

    pub fn source_identity(&self) -> &SourceIdentity {
        &self.source_identity
    }

    pub const fn revision(&self) -> Option<SourceRevision> {
        self.revision
    }

    pub fn metadata(&self) -> &PluginMetadata {
        &self.metadata
    }

    pub fn to_catalog_candidate(&self) -> CatalogCandidate {
        let mut candidate = CatalogCandidate::new(self.raw_name.clone(), self.metadata.clone());
        if let Some(rev) = self.revision {
            candidate = candidate.with_revision(rev);
        }
        candidate
    }
}

pub fn inspect_plugin_source<S: ByteSource + ?Sized>(
    source: &S,
    raw_name: impl Into<Vec<u8>>,
    revision: Option<SourceRevision>,
    limits: Limits,
) -> Result<PluginSourceSnapshot, FieldError> {
    validate_for_publication(source).map_err(|err| FieldError::new(FieldErrorKind::Source(err)))?;

    let mut hdr_buf = [0u8; RECORD_HEADER_SIZE as usize];
    read_exact_at(source, 0, &mut hdr_buf, None)
        .map_err(|err| FieldError::new(FieldErrorKind::Source(err)).with_offset(0))?;
    let header = parse_record_header(&hdr_buf, 0)
        .map_err(|err| FieldError::new(FieldErrorKind::Format(err)).with_offset(0))?;
    if header.record_type != FOURCC_TES4 {
        return Err(
            FieldError::new(FieldErrorKind::Format(FormatError::malformed(
                ErrorKind::InvalidTes4Header,
                0,
            )))
            .with_offset(0),
        );
    }
    if header.is_compressed() {
        return Err(FieldError::new(FieldErrorKind::Format(
            FormatError::malformed(ErrorKind::CompressedTes4Header, 0).with_record_seq(Some(0)),
        ))
        .with_record(0, FOURCC_TES4)
        .with_offset(0));
    }
    if header.data_size < TES4_MIN_PAYLOAD_SIZE {
        return Err(FieldError::new(FieldErrorKind::Format(
            FormatError::malformed(ErrorKind::InvalidHedrSubrecord, 0)
                .with_record_seq(Some(0))
                .with_counts(TES4_MIN_PAYLOAD_SIZE as u64, header.data_size as u64),
        ))
        .with_record(0, FOURCC_TES4)
        .with_offset(0));
    }
    let payload_len = u64::from(header.data_size);
    if payload_len > limits.max_single_record_bytes {
        return Err(FieldError::new(FieldErrorKind::Format(
            FormatError::limit(ErrorKind::OversizedRecord, 0)
                .with_record_seq(Some(0))
                .with_counts(limits.max_single_record_bytes, payload_len),
        ))
        .with_record(0, FOURCC_TES4)
        .with_offset(0));
    }
    let total_len = RECORD_HEADER_SIZE.checked_add(payload_len).ok_or_else(|| {
        FieldError::new(FieldErrorKind::OffsetOverflow)
            .with_record(0, FOURCC_TES4)
            .with_offset(0)
    })?;
    if total_len > source.len() {
        return Err(FieldError::new(FieldErrorKind::Format(
            FormatError::malformed(ErrorKind::TruncatedPayload, 0)
                .with_record_seq(Some(0))
                .with_counts(payload_len, source.len().saturating_sub(RECORD_HEADER_SIZE)),
        ))
        .with_record(0, FOURCC_TES4)
        .with_offset(0));
    }
    let total_usize = usize::try_from(total_len).map_err(|_| {
        FieldError::new(FieldErrorKind::OffsetOverflow)
            .with_record(0, FOURCC_TES4)
            .with_offset(0)
    })?;
    let mut tes4_bytes = Vec::new();
    tes4_bytes.try_reserve_exact(total_usize).map_err(|_| {
        FieldError::new(FieldErrorKind::AllocationFailed {
            requested: total_usize,
        })
        .with_record(0, FOURCC_TES4)
        .with_offset(0)
    })?;
    tes4_bytes.resize(total_usize, 0);
    tes4_bytes[..RECORD_HEADER_SIZE as usize].copy_from_slice(&hdr_buf);
    read_exact_at(
        source,
        RECORD_HEADER_SIZE,
        &mut tes4_bytes[RECORD_HEADER_SIZE as usize..],
        None,
    )
    .map_err(|err| {
        FieldError::new(FieldErrorKind::Source(err))
            .with_record(0, FOURCC_TES4)
            .with_offset(RECORD_HEADER_SIZE)
    })?;

    let metadata = extract_plugin_metadata_from_bytes(&tes4_bytes, limits).map_err(|err| {
        let offset = err.offset;
        FieldError::new(FieldErrorKind::Format(err))
            .with_record(0, FOURCC_TES4)
            .with_offset(offset)
    })?;
    validate_for_publication(source).map_err(|err| FieldError::new(FieldErrorKind::Source(err)))?;

    Ok(PluginSourceSnapshot {
        raw_name: raw_name.into(),
        source_identity: source.identity().clone(),
        revision,
        metadata,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrustedMasterEntry {
    pub target_key: PluginKey,
    pub raw_name: RawMasterName,
    pub data: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrustedPluginEntry {
    pub plan_index: usize,
    pub key: PluginKey,
    pub source_identity: SourceIdentity,
    pub revision: Option<SourceRevision>,
    pub slot_class: FormNamespaceClass,
    pub header_flags: PluginHeaderFlags,
    pub hedr: HedrFields,
    pub masters: Vec<TrustedMasterEntry>,
}

static NEXT_PLAN_SNAPSHOT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct TrustedPlanSnapshot {
    snapshot_id: u64,
    session_instance_id: SessionInstanceId,
    session_generation: SessionGeneration,
    profile: KeyProfile,
    name_policy: NamePolicyVersion,
    provenance: OrderProvenance,
    mast_nul_policy: MastNulPolicy,
    plugins: Vec<TrustedPluginEntry>,
    by_key: HashMap<PluginKey, usize>,
}

impl TrustedPlanSnapshot {
    pub fn build(
        plan: &LoadOrderPlan,
        key_session: &KeySession,
        mast_nul_policy: MastNulPolicy,
        snapshots: &[PluginSourceSnapshot],
    ) -> Result<Self, FieldError> {
        if key_session.name_policy() != plan.policy_name_version
            || key_session.plan_provenance() != plan.provenance
            || key_session.plugin_count() != plan.ordered_plugins.len()
        {
            return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                reason: "KeySession does not match LoadOrderPlan metadata",
            }));
        }

        let mut snap_by_key: HashMap<PluginKey, &PluginSourceSnapshot> = HashMap::new();
        for snap in snapshots {
            let key =
                parse_plugin_key(snap.raw_name(), plan.policy_name_version).map_err(|_| {
                    FieldError::new(FieldErrorKind::InvalidSchema {
                        reason: "snapshot raw_name is not a valid plugin key under plan policy",
                    })
                })?;
            if snap_by_key.insert(key.clone(), snap).is_some() {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: key,
                    reason: "duplicate source snapshot supplied for plugin",
                }));
            }
        }

        let mut plugins = Vec::with_capacity(plan.ordered_plugins.len());
        let mut by_key = HashMap::with_capacity(plan.ordered_plugins.len());

        for resolved in &plan.ordered_plugins {
            let ns = key_session
                .plugin_by_plan_index(resolved.plan_index)
                .ok_or_else(|| {
                    FieldError::new(FieldErrorKind::PluginBindingMismatch {
                        expected: resolved.key.clone(),
                        reason: "plan_index missing from KeySession",
                    })
                })?;
            if ns.key != resolved.key
                || ns.revision != resolved.revision
                || ns.hedr != resolved.hedr
                || ns.slot.class() != FormNamespaceClass::from(resolved.role.slot_class)
                || ns.master_count() != resolved.masters.len()
            {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: resolved.key.clone(),
                    reason: "KeySession namespace diverges from LoadOrderPlan",
                }));
            }
            for (idx, mref) in resolved.masters.iter().enumerate() {
                if ns.mast_version.masters().get(idx) != Some(&mref.target_key) {
                    return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                        expected: resolved.key.clone(),
                        reason: "KeySession master table diverges from LoadOrderPlan",
                    }));
                }
            }

            let snap = snap_by_key.get(&resolved.key).copied().ok_or_else(|| {
                FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: resolved.key.clone(),
                    reason: "missing trusted source snapshot for plugin in LoadOrderPlan",
                })
            })?;
            if snap.revision != resolved.revision {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: resolved.key.clone(),
                    reason: "source snapshot revision does not match LoadOrderPlan",
                }));
            }
            if snap.metadata.flags != resolved.header_flags {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: resolved.key.clone(),
                    reason: "source snapshot TES4 flags do not match LoadOrderPlan",
                }));
            }
            if snap.metadata.hedr != resolved.hedr {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: resolved.key.clone(),
                    reason: "source snapshot HEDR does not match LoadOrderPlan",
                }));
            }
            if snap.metadata.masters.len() != resolved.masters.len() {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: resolved.key.clone(),
                    reason: "source snapshot MAST count does not match LoadOrderPlan",
                }));
            }

            let mut masters = Vec::with_capacity(resolved.masters.len());
            for (idx, mref) in resolved.masters.iter().enumerate() {
                let snap_master = &snap.metadata.masters[idx];
                if snap_master.raw_name != mref.raw_name {
                    return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                        expected: resolved.key.clone(),
                        reason: "source snapshot raw MAST bytes do not match LoadOrderPlan",
                    }));
                }
                let snap_data = snap_master.data.map(|d| d.value);
                let plan_data = mref.data.map(|d| d.value);
                if snap_data != plan_data {
                    return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                        expected: resolved.key.clone(),
                        reason: "source snapshot MAST DATA does not match LoadOrderPlan",
                    }));
                }
                let (parsed_key, _) =
                    parse_master_key(&mref.raw_name, plan.policy_name_version, mast_nul_policy)
                        .map_err(|_| {
                            FieldError::new(FieldErrorKind::PluginBindingMismatch {
                                expected: resolved.key.clone(),
                                reason: "MAST entry violates plan MastNulPolicy",
                            })
                        })?;
                if parsed_key != mref.target_key {
                    return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                        expected: resolved.key.clone(),
                        reason: "MAST entry key mismatch against LoadOrderPlan",
                    }));
                }
                masters.push(TrustedMasterEntry {
                    target_key: mref.target_key.clone(),
                    raw_name: mref.raw_name.clone(),
                    data: plan_data,
                });
            }

            let pos = plugins.len();
            by_key.insert(resolved.key.clone(), pos);
            plugins.push(TrustedPluginEntry {
                plan_index: resolved.plan_index,
                key: resolved.key.clone(),
                source_identity: snap.source_identity.clone(),
                revision: resolved.revision,
                slot_class: FormNamespaceClass::from(resolved.role.slot_class),
                header_flags: resolved.header_flags,
                hedr: resolved.hedr,
                masters,
            });
        }

        Ok(Self {
            snapshot_id: NEXT_PLAN_SNAPSHOT_ID.fetch_add(1, Ordering::Relaxed),
            session_instance_id: key_session.instance_id(),
            session_generation: key_session.generation(),
            profile: *key_session.profile(),
            name_policy: plan.policy_name_version,
            provenance: plan.provenance,
            mast_nul_policy,
            plugins,
            by_key,
        })
    }

    pub const fn session_instance_id(&self) -> SessionInstanceId {
        self.session_instance_id
    }

    pub const fn session_generation(&self) -> SessionGeneration {
        self.session_generation
    }

    pub const fn mast_nul_policy(&self) -> MastNulPolicy {
        self.mast_nul_policy
    }

    pub const fn name_policy(&self) -> NamePolicyVersion {
        self.name_policy
    }

    pub const fn provenance(&self) -> OrderProvenance {
        self.provenance
    }

    pub fn plugin_context<'a>(
        &'a self,
        key_session: &'a KeySession,
        plugin_key: &PluginKey,
    ) -> Result<BoundPluginContext<'a>, FieldError> {
        if key_session.generation() != self.session_generation {
            return Err(FieldError::new(FieldErrorKind::SessionGenerationMismatch {
                expected: self.session_generation,
                actual: key_session.generation(),
            }));
        }
        if key_session.instance_id() != self.session_instance_id {
            return Err(FieldError::new(FieldErrorKind::SessionIdentityMismatch {
                expected: self.session_instance_id,
                actual: key_session.instance_id(),
            }));
        }
        if key_session.profile() != &self.profile
            || key_session.name_policy() != self.name_policy
            || key_session.plan_provenance() != self.provenance
            || key_session.plugin_count() != self.plugins.len()
        {
            return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: plugin_key.clone(),
                reason:
                    "KeySession profile, policy, or plugin count does not match TrustedPlanSnapshot",
            }));
        }
        let Some(&idx) = self.by_key.get(plugin_key) else {
            return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: plugin_key.clone(),
                reason: "plugin key is not in TrustedPlanSnapshot",
            }));
        };
        let entry = &self.plugins[idx];
        let resolver = key_session
            .plugin_resolver(plugin_key)
            .map_err(|err| FieldError::new(FieldErrorKind::Key(err)))?;
        let ns = resolver.plugin();
        if ns.plan_index != entry.plan_index
            || ns.revision != entry.revision
            || ns.slot.class() != entry.slot_class
            || ns.hedr != entry.hedr
            || ns.master_count() != entry.masters.len()
        {
            return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: plugin_key.clone(),
                reason: "KeySession plugin namespace does not match TrustedPlanSnapshot",
            }));
        }
        for (i, master) in entry.masters.iter().enumerate() {
            if ns.mast_version.masters().get(i) != Some(&master.target_key) {
                return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: plugin_key.clone(),
                    reason: "KeySession master table does not match TrustedPlanSnapshot",
                }));
            }
        }
        Ok(BoundPluginContext {
            plan_snapshot_id: self.snapshot_id,
            resolver,
            entry,
            mast_nul_policy: self.mast_nul_policy,
        })
    }

    pub fn bind_source<'a>(
        &'a self,
        key_session: &'a KeySession,
        plugin_key: &PluginKey,
        source: Source<'a>,
    ) -> Result<PluginPrepBinding<'a>, FieldError> {
        let context = self.plugin_context(key_session, plugin_key)?;
        validate_for_publication(source)
            .map_err(|err| FieldError::new(FieldErrorKind::Source(err)))?;
        if source.identity() != &context.entry.source_identity
            || source.len() != context.entry.source_identity.byte_len()
        {
            return Err(FieldError::new(FieldErrorKind::SourceIdentityMismatch {
                plugin: plugin_key.clone(),
            }));
        }
        Ok(PluginPrepBinding { context, source })
    }
}

#[derive(Clone, Copy)]
pub struct BoundPluginContext<'a> {
    pub(crate) plan_snapshot_id: u64,
    pub(crate) resolver: PluginKeyResolver<'a>,
    pub(crate) entry: &'a TrustedPluginEntry,
    pub(crate) mast_nul_policy: MastNulPolicy,
}

impl<'a> BoundPluginContext<'a> {
    pub const fn plan_snapshot_id(&self) -> u64 {
        self.plan_snapshot_id
    }

    pub const fn session_instance_id(&self) -> SessionInstanceId {
        self.resolver.session().instance_id()
    }

    pub fn plugin_key(&self) -> &'a PluginKey {
        &self.entry.key
    }

    pub fn source_identity(&self) -> &'a SourceIdentity {
        &self.entry.source_identity
    }

    pub const fn header_flags(&self) -> PluginHeaderFlags {
        self.entry.header_flags
    }

    pub const fn file_localized(&self) -> bool {
        self.entry.header_flags.is_localized()
    }

    pub const fn mast_nul_policy(&self) -> MastNulPolicy {
        self.mast_nul_policy
    }

    pub const fn resolver(&self) -> PluginKeyResolver<'a> {
        self.resolver
    }
}

#[derive(Clone, Copy)]
pub struct PluginPrepBinding<'a> {
    pub(crate) context: BoundPluginContext<'a>,
    pub(crate) source: Source<'a>,
}

impl<'a> PluginPrepBinding<'a> {
    pub const fn context(&self) -> BoundPluginContext<'a> {
        self.context
    }

    pub fn source(&self) -> Source<'a> {
        self.source
    }
}

pub(crate) fn verify_tes4_against_bound_context(
    ctx: BoundPluginContext<'_>,
    decoded: &DecodedRecordView<'_>,
    preparsed_tes4: Option<&Tes4Header>,
    pos: Option<Position>,
) -> Result<(), FieldError> {
    let entry = ctx.entry;
    let binding = decoded.binding();
    let header = binding.header;
    let space = SpanSpace::SourceFile {
        source_generation: binding.source_generation,
        source_instance: binding.source_instance,
    };
    let attach = |mut err: FieldError| {
        if let Some(p) = pos {
            err = err.with_position(p);
        }
        err.with_record(0, FOURCC_TES4).with_span_space(space)
    };

    if PluginHeaderFlags::new(header.flags) != entry.header_flags {
        return Err(attach(
            FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: entry.key.clone(),
                reason: "TES4 flags (ESL/LOCALIZED/ESM/raw) do not match TrustedPlanSnapshot",
            })
            .with_offset(binding.header_span.offset + 8),
        ));
    }

    let parsed_owned;
    let tes4 = match preparsed_tes4 {
        Some(t) => t,
        None => {
            parsed_owned = parse_tes4_header(header, decoded.body(), binding.header_span.offset)
                .map_err(|err| {
                    let off = err.offset;
                    attach(FieldError::new(FieldErrorKind::Format(err)).with_offset(off))
                })?;
            &parsed_owned
        }
    };

    if tes4.hedr != entry.hedr {
        return Err(attach(
            FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: entry.key.clone(),
                reason: "TES4 HEDR fields do not match TrustedPlanSnapshot",
            })
            .with_offset(tes4.hedr_span.offset),
        ));
    }
    if tes4.masters.len() != entry.masters.len() {
        return Err(attach(
            FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: entry.key.clone(),
                reason: "TES4 MAST count does not match TrustedPlanSnapshot",
            })
            .with_offset(binding.header_span.offset),
        ));
    }

    let base_offset = decoded.subrecord_base_offset();
    let body = decoded.body();
    for (idx, m_entry) in tes4.masters.iter().enumerate() {
        let expected = &entry.masters[idx];
        let raw_slice = m_entry.data_span.slice(base_offset, body).map_err(|err| {
            let off = err.offset;
            attach(FieldError::new(FieldErrorKind::Format(err)).with_offset(off))
        })?;
        if raw_slice != expected.raw_name.raw_bytes() {
            return Err(attach(
                FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: entry.key.clone(),
                    reason: "TES4 raw MAST bytes do not match TrustedPlanSnapshot",
                })
                .with_offset(m_entry.data_span.offset),
            ));
        }
        let raw_name = RawMasterName::from_slice(raw_slice);
        let (parsed_key, _) = parse_master_key(
            &raw_name,
            ctx.resolver.session().name_policy(),
            ctx.mast_nul_policy,
        )
        .map_err(|_| {
            attach(
                FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: entry.key.clone(),
                    reason: "TES4 MAST violates TrustedPlanSnapshot MastNulPolicy",
                })
                .with_offset(m_entry.data_span.offset),
            )
        })?;
        if parsed_key != expected.target_key {
            return Err(attach(
                FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: entry.key.clone(),
                    reason: "TES4 MAST key does not match TrustedPlanSnapshot",
                })
                .with_offset(m_entry.data_span.offset),
            ));
        }
        let actual_data = m_entry.data.map(|d| d.value);
        if actual_data != expected.data {
            return Err(attach(
                FieldError::new(FieldErrorKind::PluginBindingMismatch {
                    expected: entry.key.clone(),
                    reason: "TES4 MAST DATA does not match TrustedPlanSnapshot",
                })
                .with_offset(m_entry.header_span.offset),
            ));
        }
    }

    Ok(())
}
