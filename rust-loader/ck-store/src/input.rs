use std::mem::size_of;

use ck_fields::{
    materialize_record, FieldEntryOwned, FieldEntryView, FieldError, FieldErrorKind,
    FieldValueOwned, FieldValueView, FormIdFact, GroupFrame, LocalizedStringOwned,
    MaterializeBudget, OpaqueRetention, RecordBodyOwned, RecordBodyView, RecordFactsOwned,
    RecordFactsView, RecordFormIdFact, RemapSafety, SpanSpace,
};
use ck_format::{ByteSpan, FourCc, HedrFields, RecordHeader};
use ck_keys::{RawResolution, SessionPluginSlot, UnconfirmedRuleKind, UnresolvedStatus};
use ck_masters::{PluginKey, SourceRevision};

use crate::error::{RegistryError, RegistryErrorKind};
use crate::limits::{FieldRetentionPolicy, MemoryAccounting};
use crate::types::{FormTypeState, ProvenEditorId, VersionParseState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetainedOwnedBudget {
    max_copied_bytes: u64,
    used_copied_bytes: u64,
    max_structural_bytes: u64,
    used_structural_bytes: u64,
}

impl RetainedOwnedBudget {
    pub(crate) const fn from_materialize_budget(budget: MaterializeBudget) -> Self {
        Self {
            max_copied_bytes: budget.max_bytes(),
            used_copied_bytes: budget.used_bytes(),
            max_structural_bytes: budget.max_structural_bytes(),
            used_structural_bytes: budget.used_structural_bytes(),
        }
    }

    pub(crate) const fn remaining_copied(&self) -> u64 {
        self.max_copied_bytes.saturating_sub(self.used_copied_bytes)
    }

    pub(crate) const fn remaining_structural(&self) -> u64 {
        self.max_structural_bytes
            .saturating_sub(self.used_structural_bytes)
    }

    pub(crate) fn charge(
        &mut self,
        copied: u64,
        structural: u64,
        record_seq: u64,
        record_type: FourCc,
        payload_offset: u64,
        source_space: SpanSpace,
    ) -> Result<(), RegistryError> {
        let next_copied = self.used_copied_bytes.checked_add(copied).ok_or_else(|| {
            FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: u64::MAX,
                limit: self.max_copied_bytes,
            })
            .with_record(record_seq, record_type)
            .with_offset(payload_offset)
            .with_span_space(source_space)
        })?;
        if next_copied > self.max_copied_bytes {
            return Err(FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: next_copied,
                limit: self.max_copied_bytes,
            })
            .with_record(record_seq, record_type)
            .with_offset(payload_offset)
            .with_span_space(source_space)
            .into());
        }
        let next_structural = self
            .used_structural_bytes
            .checked_add(structural)
            .ok_or_else(|| {
                FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                    requested: u64::MAX,
                    limit: self.max_structural_bytes,
                })
                .with_record(record_seq, record_type)
                .with_offset(payload_offset)
                .with_span_space(source_space)
            })?;
        if next_structural > self.max_structural_bytes {
            return Err(FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                requested: next_structural,
                limit: self.max_structural_bytes,
            })
            .with_record(record_seq, record_type)
            .with_offset(payload_offset)
            .with_span_space(source_space)
            .into());
        }
        self.used_copied_bytes = next_copied;
        self.used_structural_bytes = next_structural;
        Ok(())
    }
}

pub(crate) enum RecordFactsInput<'a> {
    View(&'a RecordFactsView<'a>),
    Owned(RecordFactsOwned),
}

impl<'a> RecordFactsInput<'a> {
    pub(crate) fn plugin_key(&self) -> &PluginKey {
        match self {
            Self::View(v) => &v.plugin_key,
            Self::Owned(o) => &o.plugin_key,
        }
    }

    pub(crate) fn source_revision(&self) -> Option<SourceRevision> {
        match self {
            Self::View(v) => v.source_revision,
            Self::Owned(o) => o.source_revision,
        }
    }

    pub(crate) fn source_slot(&self) -> SessionPluginSlot {
        match self {
            Self::View(v) => v.source_slot,
            Self::Owned(o) => o.source_slot,
        }
    }

    pub(crate) fn file_localized(&self) -> bool {
        match self {
            Self::View(v) => v.file_localized,
            Self::Owned(o) => o.file_localized,
        }
    }

    pub(crate) fn record_seq(&self) -> u64 {
        match self {
            Self::View(v) => v.record_seq,
            Self::Owned(o) => o.record_seq,
        }
    }

    pub(crate) fn header_span(&self) -> ByteSpan {
        match self {
            Self::View(v) => v.header_span,
            Self::Owned(o) => o.header_span,
        }
    }

    pub(crate) fn payload_span(&self) -> ByteSpan {
        match self {
            Self::View(v) => v.payload_span,
            Self::Owned(o) => o.payload_span,
        }
    }

    pub(crate) fn is_compressed(&self) -> bool {
        match self {
            Self::View(v) => v.is_compressed,
            Self::Owned(o) => o.is_compressed,
        }
    }

    pub(crate) fn span_space(&self) -> SpanSpace {
        match self {
            Self::View(v) => v.span_space,
            Self::Owned(o) => o.span_space,
        }
    }

    pub(crate) fn header(&self) -> RecordHeader {
        match self {
            Self::View(v) => v.header,
            Self::Owned(o) => o.header,
        }
    }

    pub(crate) fn form_id(&self) -> &RecordFormIdFact {
        match self {
            Self::View(v) => &v.form_id,
            Self::Owned(o) => &o.form_id,
        }
    }

    pub(crate) fn group_path(&self) -> &[GroupFrame] {
        match self {
            Self::View(v) => v.group_path,
            Self::Owned(o) => &o.group_path,
        }
    }

    pub(crate) fn remap_safety(&self) -> RemapSafety {
        match self {
            Self::View(v) => v.remap_safety,
            Self::Owned(o) => o.remap_safety,
        }
    }

    pub(crate) fn hedr(&self) -> Option<HedrFields> {
        match self {
            Self::View(v) => v.hedr(),
            Self::Owned(o) => o.hedr(),
        }
    }

    pub(crate) fn parse_state(&self) -> VersionParseState {
        match self {
            Self::View(v) => match &v.body {
                RecordBodyView::OpaqueRecord { reason, .. } => {
                    VersionParseState::OpaqueRecord { reason: *reason }
                }
                RecordBodyView::Parsed {
                    schema_coverage,
                    entries,
                } => {
                    let mut known = 0u32;
                    let mut opaque = 0u32;
                    for entry in entries {
                        match entry {
                            FieldEntryView::Known { .. } => known = known.saturating_add(1),
                            FieldEntryView::Opaque(_) => opaque = opaque.saturating_add(1),
                        }
                    }
                    let form_refs = u32::try_from(v.form_references().count()).unwrap_or(u32::MAX);
                    VersionParseState::Parsed {
                        schema_coverage: *schema_coverage,
                        known_field_count: known,
                        opaque_field_count: opaque,
                        form_ref_count: form_refs,
                    }
                }
            },
            Self::Owned(o) => match &o.body {
                RecordBodyOwned::OpaqueRecord { reason, .. } => {
                    VersionParseState::OpaqueRecord { reason: *reason }
                }
                RecordBodyOwned::Parsed {
                    schema_coverage,
                    entries,
                } => {
                    let mut known = 0u32;
                    let mut opaque = 0u32;
                    for entry in entries {
                        match entry {
                            FieldEntryOwned::Known { .. } => known = known.saturating_add(1),
                            FieldEntryOwned::Opaque(_) => opaque = opaque.saturating_add(1),
                        }
                    }
                    let form_refs = u32::try_from(o.form_references().count()).unwrap_or(u32::MAX);
                    VersionParseState::Parsed {
                        schema_coverage: *schema_coverage,
                        known_field_count: known,
                        opaque_field_count: opaque,
                        form_ref_count: form_refs,
                    }
                }
            },
        }
    }

    pub(crate) fn extract_editor_ids(&self) -> Result<Vec<ProvenEditorId>, RegistryError> {
        let mut out = Vec::new();
        match self {
            Self::View(v) => {
                for entry in v.entries() {
                    if let FieldEntryView::Known {
                        value: FieldValueView::EditorId(edid),
                        ..
                    } = entry
                    {
                        out.try_reserve(1).map_err(|_| {
                            RegistryError::new(RegistryErrorKind::AllocationFailed {
                                requested: out.len().saturating_add(1),
                            })
                        })?;
                        out.push(ProvenEditorId::from_view(*edid)?);
                    }
                }
            }
            Self::Owned(o) => {
                for entry in o.entries() {
                    if let FieldEntryOwned::Known {
                        value: FieldValueOwned::EditorId(edid),
                        ..
                    } = entry
                    {
                        out.try_reserve(1).map_err(|_| {
                            RegistryError::new(RegistryErrorKind::AllocationFailed {
                                requested: out.len().saturating_add(1),
                            })
                        })?;
                        out.push(ProvenEditorId::from_owned(edid.clone())?);
                    }
                }
            }
        }
        Ok(out)
    }

    pub(crate) fn into_retained(
        self,
        policy: FieldRetentionPolicy,
        retained_budget: &mut Option<RetainedOwnedBudget>,
        memory: &mut MemoryAccounting,
    ) -> Result<Option<Box<RecordFactsOwned>>, RegistryError> {
        match (self, policy) {
            (_, FieldRetentionPolicy::CompactProvenSummary) => Ok(None),
            (
                Self::View(v),
                FieldRetentionPolicy::RetainOwnedFields {
                    opaque_retention, ..
                },
            ) => {
                let budget = retained_budget.as_mut().expect("retained budget");
                let mut step = MaterializeBudget::with_limits(
                    budget.remaining_copied(),
                    budget.remaining_structural(),
                );
                let owned = materialize_record(v, opaque_retention, &mut step)?;
                let delta_copied = step.used_bytes();
                let delta_structural = step.used_structural_bytes();
                let total_delta = delta_copied.checked_add(delta_structural).ok_or_else(|| {
                    RegistryError::new(RegistryErrorKind::MemoryBudgetExceeded {
                        requested: u64::MAX,
                        limit: memory.max_total_bytes(),
                    })
                })?;
                let source_space = match v.span_space {
                    SpanSpace::SourceFile {
                        source_generation,
                        source_instance,
                    }
                    | SpanSpace::DecodedBody {
                        source_generation,
                        source_instance,
                        ..
                    } => SpanSpace::SourceFile {
                        source_generation,
                        source_instance,
                    },
                };
                memory.charge_total(total_delta)?;
                budget.charge(
                    delta_copied,
                    delta_structural,
                    v.record_seq,
                    v.header.record_type,
                    v.payload_span.offset,
                    source_space,
                )?;
                Ok(Some(Box::new(owned)))
            }
            (
                Self::Owned(mut o),
                FieldRetentionPolicy::RetainOwnedFields {
                    opaque_retention, ..
                },
            ) => {
                if opaque_retention == OpaqueRetention::SpanOnly {
                    strip_opaque_bytes_from_owned(&mut o);
                }
                let budget = retained_budget.as_mut().expect("retained budget");
                let (copied, structural) = estimate_owned_record_copied_and_structural(&o)?;
                let source_space = match o.span_space {
                    SpanSpace::SourceFile {
                        source_generation,
                        source_instance,
                    }
                    | SpanSpace::DecodedBody {
                        source_generation,
                        source_instance,
                        ..
                    } => SpanSpace::SourceFile {
                        source_generation,
                        source_instance,
                    },
                };
                let total_delta = copied.checked_add(structural).ok_or_else(|| {
                    RegistryError::new(RegistryErrorKind::MemoryBudgetExceeded {
                        requested: u64::MAX,
                        limit: memory.max_total_bytes(),
                    })
                })?;
                let prev_copied = budget.used_copied_bytes;
                let prev_structural = budget.used_structural_bytes;
                budget.charge(
                    copied,
                    structural,
                    o.record_seq,
                    o.header.record_type,
                    o.payload_span.offset,
                    source_space,
                )?;
                if let Err(err) = memory.charge_total(total_delta) {
                    budget.used_copied_bytes = prev_copied;
                    budget.used_structural_bytes = prev_structural;
                    return Err(err);
                }
                Ok(Some(Box::new(o)))
            }
        }
    }
}

fn strip_opaque_bytes_from_owned(owned: &mut RecordFactsOwned) {
    match &mut owned.body {
        RecordBodyOwned::OpaqueRecord { raw_body, .. } => {
            *raw_body = None;
        }
        RecordBodyOwned::Parsed { entries, .. } => {
            for entry in entries.iter_mut() {
                if let FieldEntryOwned::Opaque(opaque) = entry {
                    opaque.raw_bytes = None;
                }
            }
        }
    }
}

pub(crate) fn plugin_key_heap_bytes(key: &PluginKey) -> u64 {
    (key.raw_name().len() as u64).saturating_add(key.canonical_name().len() as u64)
}

pub(crate) fn form_id_fact_heap_bytes(fact: &FormIdFact) -> u64 {
    let mut total = plugin_key_heap_bytes(fact.raw.source_plugin());
    match &fact.resolution {
        RawResolution::Resolved(resolved) => {
            total = total
                .saturating_add(plugin_key_heap_bytes(resolved.raw.source_plugin()))
                .saturating_add(plugin_key_heap_bytes(resolved.stable_key.namespace()))
                .saturating_add(plugin_key_heap_bytes(&resolved.provenance.id_namespace))
                .saturating_add(plugin_key_heap_bytes(&resolved.provenance.layer_plugin));
            if let Some(def) = &resolved.provenance.defining_plugin {
                total = total.saturating_add(plugin_key_heap_bytes(def));
            }
        }
        RawResolution::Null { raw } => {
            total = total.saturating_add(plugin_key_heap_bytes(raw.source_plugin()));
        }
        RawResolution::Unresolved { raw, status } => {
            total = total.saturating_add(plugin_key_heap_bytes(raw.source_plugin()));
            match status {
                UnresolvedStatus::ZeroLocalInNonNullFormId { target_plugin, .. } => {
                    total = total.saturating_add(plugin_key_heap_bytes(target_plugin));
                }
                UnresolvedStatus::UnconfirmedRule {
                    reason: UnconfirmedRuleKind::LightLowerBound { target_plugin, .. },
                } => {
                    total = total.saturating_add(plugin_key_heap_bytes(target_plugin));
                }
                _ => {}
            }
        }
    }
    total
}

fn checked_add(acc: &mut u64, delta: u64) -> Result<(), RegistryError> {
    *acc = acc
        .checked_add(delta)
        .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
    Ok(())
}

fn charge_vec_bytes<T>(
    copied: &mut u64,
    structural: &mut u64,
    v: &Vec<T>,
    count_len_as_copied: bool,
) -> Result<(), RegistryError> {
    let elem = size_of::<T>() as u64;
    let len_bytes = (v.len() as u64)
        .checked_mul(elem)
        .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
    let excess_bytes = (v.capacity().saturating_sub(v.len()) as u64)
        .checked_mul(elem)
        .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
    if count_len_as_copied {
        checked_add(copied, len_bytes)?;
        checked_add(structural, excess_bytes)?;
    } else {
        checked_add(structural, len_bytes)?;
        checked_add(structural, excess_bytes)?;
    }
    Ok(())
}

fn estimate_owned_record_copied_and_structural(
    owned: &RecordFactsOwned,
) -> Result<(u64, u64), RegistryError> {
    let mut copied: u64 = 0;
    let mut structural: u64 = size_of::<RecordFactsOwned>() as u64;
    checked_add(&mut structural, plugin_key_heap_bytes(&owned.plugin_key))?;
    if let RecordFormIdFact::Form(fact) = &owned.form_id {
        checked_add(&mut structural, form_id_fact_heap_bytes(fact))?;
    }
    charge_vec_bytes(&mut copied, &mut structural, &owned.group_path, false)?;
    for frame in &owned.group_path {
        if let Some(pf) = &frame.parent_form_id {
            checked_add(&mut structural, form_id_fact_heap_bytes(pf))?;
        }
    }

    match &owned.body {
        RecordBodyOwned::OpaqueRecord { raw_body, .. } => {
            if let Some(bytes) = raw_body {
                charge_vec_bytes(&mut copied, &mut structural, bytes, true)?;
            }
        }
        RecordBodyOwned::Parsed { entries, .. } => {
            charge_vec_bytes(&mut copied, &mut structural, entries, false)?;
            for entry in entries {
                match entry {
                    FieldEntryOwned::Opaque(opaque) => {
                        if let Some(bytes) = &opaque.raw_bytes {
                            charge_vec_bytes(&mut copied, &mut structural, bytes, true)?;
                        }
                    }
                    FieldEntryOwned::Known { value, .. } => match value {
                        FieldValueOwned::Hedr(_)
                        | FieldValueOwned::U64(_)
                        | FieldValueOwned::U32(_) => {}
                        FieldValueOwned::EditorId(edid) => {
                            charge_vec_bytes(&mut copied, &mut structural, &edid.raw_bytes, true)?;
                        }
                        FieldValueOwned::MasterName(b) | FieldValueOwned::FixedBytes(b) => {
                            charge_vec_bytes(&mut copied, &mut structural, b, true)?;
                        }
                        FieldValueOwned::FormIdRef(fact) => {
                            checked_add(&mut structural, form_id_fact_heap_bytes(fact))?;
                        }
                        FieldValueOwned::FormIdArray(arr) => {
                            charge_vec_bytes(&mut copied, &mut structural, arr, false)?;
                            for fact in arr {
                                checked_add(&mut structural, form_id_fact_heap_bytes(fact))?;
                            }
                        }
                        FieldValueOwned::LocalizedString(LocalizedStringOwned::Inline {
                            raw_bytes,
                        }) => {
                            charge_vec_bytes(&mut copied, &mut structural, raw_bytes, true)?;
                        }
                        FieldValueOwned::LocalizedString(LocalizedStringOwned::StringId {
                            source_plugin,
                            ..
                        }) => {
                            checked_add(&mut structural, plugin_key_heap_bytes(source_plugin))?;
                        }
                    },
                }
            }
        }
    }
    Ok((copied, structural))
}

pub(crate) fn update_form_type_state(state: &mut FormTypeState, next_type: FourCc) {
    match state {
        FormTypeState::Uniform(existing) => {
            if *existing != next_type {
                let first = *existing;
                *state = FormTypeState::Conflicting {
                    first_type: first,
                    distinct_types: vec![first, next_type],
                };
            }
        }
        FormTypeState::Conflicting { distinct_types, .. } => {
            if !distinct_types.contains(&next_type) {
                distinct_types.push(next_type);
            }
        }
    }
}

pub(crate) fn ascii_fold_bytes(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|b| b.to_ascii_lowercase()).collect()
}
