use ck_fields::{
    materialize_record, FieldEntryOwned, FieldEntryView, FieldValueOwned, FieldValueView,
    GroupFrame, MaterializeBudget, OpaqueRetention, RecordBodyOwned, RecordBodyView,
    RecordFactsOwned, RecordFactsView, RecordFormIdFact, RemapSafety, SpanSpace,
};
use ck_format::{ByteSpan, FourCc, HedrFields, RecordHeader};
use ck_keys::SessionPluginSlot;
use ck_masters::{PluginKey, SourceRevision};

use crate::error::{RegistryError, RegistryErrorKind};
pub(crate) use crate::estimate::{
    estimate_owned_retained_bytes, estimate_view_retained_bytes, form_id_fact_heap_bytes,
    plugin_key_heap_bytes, RetainedOwnedBudget,
};
use crate::limits::{FieldRetentionPolicy, MemoryAccounting};
use crate::types::{validate_raw_edid_fields, FormTypeState, ProvenEditorId, VersionParseState};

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

    pub(crate) fn source_space(&self) -> SpanSpace {
        match self.span_space() {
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

    pub(crate) fn is_opaque(&self) -> bool {
        match self {
            Self::View(v) => matches!(v.body, RecordBodyView::OpaqueRecord { .. }),
            Self::Owned(o) => matches!(o.body, RecordBodyOwned::OpaqueRecord { .. }),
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

    pub(crate) fn visit_validated_edids(
        &self,
        mut f: impl FnMut(usize, &[u8], &[u8]) -> Result<(), RegistryError>,
    ) -> Result<usize, RegistryError> {
        let mut count: usize = 0;
        match self {
            Self::View(v) => {
                for entry in v.entries() {
                    if let FieldEntryView::Known {
                        value: FieldValueView::EditorId(edid),
                        ..
                    } = entry
                    {
                        let (expected_len, _, _) = validate_raw_edid_fields(
                            edid.raw_bytes,
                            edid.text_bytes.len(),
                            edid.nul_terminated,
                            edid.has_interior_nul,
                        )?;
                        if edid.text_bytes != &edid.raw_bytes[..expected_len] {
                            return Err(RegistryError::new(RegistryErrorKind::InvalidEditorId {
                                reason: "EditorIdView text_bytes diverges from raw_bytes prefix",
                            }));
                        }
                        f(count, edid.raw_bytes, edid.text_bytes)?;
                        count += 1;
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
                        let (expected_len, _, _) = validate_raw_edid_fields(
                            &edid.raw_bytes,
                            edid.text_len,
                            edid.nul_terminated,
                            edid.has_interior_nul,
                        )?;
                        f(count, &edid.raw_bytes, &edid.raw_bytes[..expected_len])?;
                        count += 1;
                    }
                }
            }
        }
        Ok(count)
    }

    pub(crate) fn edid_matches_earlier(
        &self,
        target_idx: usize,
        text: &[u8],
        ascii_ci: bool,
    ) -> bool {
        if target_idx == 0 {
            return false;
        }
        let eq = |candidate: &[u8]| {
            if ascii_ci {
                candidate.eq_ignore_ascii_case(text)
            } else {
                candidate == text
            }
        };
        let mut idx: usize = 0;
        match self {
            Self::View(v) => {
                for entry in v.entries() {
                    if let FieldEntryView::Known {
                        value: FieldValueView::EditorId(edid),
                        ..
                    } = entry
                    {
                        if idx == target_idx {
                            return false;
                        }
                        if eq(edid.text_bytes) {
                            return true;
                        }
                        idx += 1;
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
                        if idx == target_idx {
                            return false;
                        }
                        if eq(&edid.raw_bytes[..edid.text_len]) {
                            return true;
                        }
                        idx += 1;
                    }
                }
            }
        }
        false
    }

    pub(crate) fn estimate_retained_bytes(
        &self,
        policy: FieldRetentionPolicy,
    ) -> Result<(u64, u64), RegistryError> {
        let FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention, ..
        } = policy
        else {
            return Ok((0, 0));
        };
        match self {
            Self::View(v) => estimate_view_retained_bytes(v, opaque_retention),
            Self::Owned(o) => estimate_owned_retained_bytes(o, opaque_retention),
        }
    }

    pub(crate) fn into_edids_and_retained(
        self,
        edid_count: usize,
        policy: FieldRetentionPolicy,
        retained_budget: &mut Option<RetainedOwnedBudget>,
        memory: &mut MemoryAccounting,
        estimated_retained: (u64, u64),
    ) -> Result<(Vec<ProvenEditorId>, Option<Box<RecordFactsOwned>>), RegistryError> {
        let mut editor_ids = Vec::new();
        if edid_count > 0 {
            editor_ids.try_reserve_exact(edid_count).map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed {
                    requested: edid_count,
                })
            })?;
        }

        match (self, policy) {
            (Self::View(v), FieldRetentionPolicy::CompactProvenSummary) => {
                for entry in v.entries() {
                    if let FieldEntryView::Known {
                        value: FieldValueView::EditorId(edid),
                        ..
                    } = entry
                    {
                        editor_ids.push(ProvenEditorId::from_validated_slice(
                            edid.raw_bytes,
                            edid.text_bytes.len(),
                            edid.nul_terminated,
                            edid.has_interior_nul,
                        )?);
                    }
                }
                Ok((editor_ids, None))
            }
            (Self::Owned(o), FieldRetentionPolicy::CompactProvenSummary) => {
                if let RecordBodyOwned::Parsed { entries, .. } = o.body {
                    for entry in entries {
                        if let FieldEntryOwned::Known {
                            value: FieldValueOwned::EditorId(edid),
                            ..
                        } = entry
                        {
                            editor_ids.push(ProvenEditorId::from_owned(edid)?);
                        }
                    }
                }
                Ok((editor_ids, None))
            }
            (
                Self::View(v),
                FieldRetentionPolicy::RetainOwnedFields {
                    opaque_retention, ..
                },
            ) => {
                for entry in v.entries() {
                    if let FieldEntryView::Known {
                        value: FieldValueView::EditorId(edid),
                        ..
                    } = entry
                    {
                        editor_ids.push(ProvenEditorId::from_validated_slice(
                            edid.raw_bytes,
                            edid.text_bytes.len(),
                            edid.nul_terminated,
                            edid.has_interior_nul,
                        )?);
                    }
                }
                let budget = retained_budget.as_mut().expect("retained budget");
                let mut step = MaterializeBudget::with_limits(
                    budget.remaining_copied(),
                    budget.remaining_structural(),
                );
                let owned = materialize_record(v, opaque_retention, &mut step)?;
                let actual_copied = step.used_bytes();
                let actual_structural = step.used_structural_bytes();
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
                let (next_copied, next_structural) = budget.check_can_charge(
                    actual_copied,
                    actual_structural,
                    v.record_seq,
                    v.header.record_type,
                    v.payload_span.offset,
                    source_space,
                )?;
                let est_total = estimated_retained.0.saturating_add(estimated_retained.1);
                let actual_total = actual_copied.saturating_add(actual_structural);
                if actual_total > est_total {
                    memory.charge_total(actual_total - est_total)?;
                }
                budget.commit(next_copied, next_structural);
                Ok((editor_ids, Some(Box::new(owned))))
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
                for entry in o.entries() {
                    if let FieldEntryOwned::Known {
                        value: FieldValueOwned::EditorId(edid),
                        ..
                    } = entry
                    {
                        editor_ids.push(ProvenEditorId::from_validated_slice(
                            &edid.raw_bytes,
                            edid.text_len,
                            edid.nul_terminated,
                            edid.has_interior_nul,
                        )?);
                    }
                }
                let budget = retained_budget.as_mut().expect("retained budget");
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
                let (next_copied, next_structural) = budget.check_can_charge(
                    estimated_retained.0,
                    estimated_retained.1,
                    o.record_seq,
                    o.header.record_type,
                    o.payload_span.offset,
                    source_space,
                )?;
                budget.commit(next_copied, next_structural);
                Ok((editor_ids, Some(Box::new(o))))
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

pub(crate) fn add_distinct_form_type(
    state: &mut FormTypeState,
    next_type: FourCc,
) -> Result<(), RegistryError> {
    let alloc_err = || RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 });
    match state {
        FormTypeState::Uniform(existing) => {
            let first = *existing;
            let mut distinct_types = Vec::new();
            distinct_types
                .try_reserve_exact(2)
                .map_err(|_| alloc_err())?;
            distinct_types.extend([first, next_type]);
            *state = FormTypeState::Conflicting {
                first_type: first,
                distinct_types,
            };
        }
        FormTypeState::Conflicting { distinct_types, .. } => {
            distinct_types.try_reserve(1).map_err(|_| alloc_err())?;
            distinct_types.push(next_type);
        }
    }
    Ok(())
}

pub(crate) fn ascii_fold_bytes(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|b| b.to_ascii_lowercase()).collect()
}
