use std::mem::size_of;

use ck_fields::{
    materialize_record, FieldEntryOwned, FieldEntryView, MaterializeBudget, RecordBodyOwned,
    RecordBodyView, RecordFactsOwned, RecordFactsView, RecordFormIdFact, RemapSafety, SpanSpace,
};
use ck_format::{ByteSpan, FourCc, HedrFields, RecordHeader};
use ck_keys::SessionPluginSlot;
use ck_masters::{PluginKey, SourceRevision};

use crate::error::RegistryError;
use crate::limits::{FieldRetentionPolicy, MemoryAccounting};
use crate::types::{FormTypeState, ProvenEditorId, VersionParseState};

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

    pub(crate) fn group_path(&self) -> &[ck_fields::GroupFrame] {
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

    pub(crate) fn extract_editor_id(&self) -> Option<ProvenEditorId> {
        match self {
            Self::View(v) => v.editor_id().map(ProvenEditorId::from_view),
            Self::Owned(o) => o.editor_id().cloned().map(ProvenEditorId::from_owned),
        }
    }

    pub(crate) fn into_retained(
        self,
        policy: FieldRetentionPolicy,
        materialize_budget: &mut Option<MaterializeBudget>,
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
                let budget = materialize_budget.as_mut().expect("materialize budget");
                let before_copied = budget.used_bytes();
                let before_structural = budget.used_structural_bytes();
                let owned = materialize_record(v, opaque_retention, budget)?;
                let delta_copied = budget.used_bytes().saturating_sub(before_copied);
                let delta_structural = budget
                    .used_structural_bytes()
                    .saturating_sub(before_structural);
                let delta_total = delta_copied.saturating_add(delta_structural);
                memory.charge_total(delta_total)?;
                Ok(Some(Box::new(owned)))
            }
            (Self::Owned(o), FieldRetentionPolicy::RetainOwnedFields { .. }) => {
                let est = estimate_owned_record_bytes(&o);
                memory.charge_total(est)?;
                Ok(Some(Box::new(o)))
            }
        }
    }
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

fn estimate_owned_record_bytes(owned: &RecordFactsOwned) -> u64 {
    let mut total = (size_of::<RecordFactsOwned>() as u64).saturating_add(
        (owned.group_path.len() as u64).saturating_mul(size_of::<ck_fields::GroupFrame>() as u64),
    );
    match &owned.body {
        RecordBodyOwned::OpaqueRecord { raw_body, .. } => {
            if let Some(bytes) = raw_body {
                total = total.saturating_add(bytes.len() as u64);
            }
        }
        RecordBodyOwned::Parsed { entries, .. } => {
            total = total.saturating_add(
                (entries.len() as u64).saturating_mul(size_of::<FieldEntryOwned>() as u64),
            );
            for entry in entries {
                match entry {
                    FieldEntryOwned::Opaque(opaque) => {
                        if let Some(bytes) = &opaque.raw_bytes {
                            total = total.saturating_add(bytes.len() as u64);
                        }
                    }
                    FieldEntryOwned::Known { value, .. } => {
                        match value {
                            ck_fields::FieldValueOwned::EditorId(edid) => {
                                total = total.saturating_add(edid.raw_bytes.len() as u64);
                            }
                            ck_fields::FieldValueOwned::MasterName(b)
                            | ck_fields::FieldValueOwned::FixedBytes(b) => {
                                total = total.saturating_add(b.len() as u64);
                            }
                            ck_fields::FieldValueOwned::FormIdArray(arr) => {
                                total = total.saturating_add(
                                    (arr.len() as u64)
                                        .saturating_mul(size_of::<ck_fields::FormIdFact>() as u64),
                                );
                            }
                            ck_fields::FieldValueOwned::LocalizedString(
                                ck_fields::LocalizedStringOwned::Inline { raw_bytes },
                            ) => {
                                total = total.saturating_add(raw_bytes.len() as u64);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    total
}
