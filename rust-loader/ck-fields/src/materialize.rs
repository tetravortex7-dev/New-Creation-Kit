use std::mem::size_of;

use ck_keys::{RawResolution, UnconfirmedRuleKind, UnresolvedStatus};
use ck_masters::PluginKey;

use crate::error::{FieldError, FieldErrorKind};
use crate::types::{
    EditorIdOwned, FieldEntryOwned, FieldEntryView, FieldValueOwned, FieldValueView, FormIdFact,
    GroupFrame, LocalizedStringOwned, LocalizedStringView, OpaqueFieldOwned, RecordBodyOwned,
    RecordBodyView, RecordFactsOwned, RecordFactsView, RecordFormIdFact, SpanSpace,
};

pub const DEFAULT_MAX_STRUCTURAL_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueRetention {
    SpanOnly,
    CopyWithinBudget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterializeBudget {
    max_copied_bytes: u64,
    used_copied_bytes: u64,
    max_structural_bytes: u64,
    used_structural_bytes: u64,
}

impl MaterializeBudget {
    pub const fn new(max_copied_bytes: u64) -> Self {
        Self::with_limits(max_copied_bytes, DEFAULT_MAX_STRUCTURAL_BYTES)
    }

    pub const fn with_limits(max_copied_bytes: u64, max_structural_bytes: u64) -> Self {
        Self {
            max_copied_bytes,
            used_copied_bytes: 0,
            max_structural_bytes,
            used_structural_bytes: 0,
        }
    }

    pub const fn max_bytes(&self) -> u64 {
        self.max_copied_bytes
    }

    pub const fn used_bytes(&self) -> u64 {
        self.used_copied_bytes
    }

    pub const fn remaining_bytes(&self) -> u64 {
        self.max_copied_bytes.saturating_sub(self.used_copied_bytes)
    }

    pub const fn max_structural_bytes(&self) -> u64 {
        self.max_structural_bytes
    }

    pub const fn used_structural_bytes(&self) -> u64 {
        self.used_structural_bytes
    }

    pub const fn remaining_structural_bytes(&self) -> u64 {
        self.max_structural_bytes
            .saturating_sub(self.used_structural_bytes)
    }

    fn charge_structural(&mut self, bytes: u64) -> Result<(), FieldError> {
        let next = self
            .used_structural_bytes
            .checked_add(bytes)
            .ok_or_else(|| {
                FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                    requested: u64::MAX,
                    limit: self.max_structural_bytes,
                })
            })?;
        if next > self.max_structural_bytes {
            return Err(FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                requested: next,
                limit: self.max_structural_bytes,
            }));
        }
        self.used_structural_bytes = next;
        Ok(())
    }

    fn copy_slice(&mut self, bytes: &[u8]) -> Result<Vec<u8>, FieldError> {
        let len_u64 = bytes.len() as u64;
        let next_copied = self.used_copied_bytes.checked_add(len_u64).ok_or_else(|| {
            FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: u64::MAX,
                limit: self.max_copied_bytes,
            })
        })?;
        if next_copied > self.max_copied_bytes {
            return Err(FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: next_copied,
                limit: self.max_copied_bytes,
            }));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(bytes.len()).map_err(|_| {
            FieldError::new(FieldErrorKind::AllocationFailed {
                requested: bytes.len(),
            })
        })?;
        let excess_cap = out.capacity().saturating_sub(bytes.len()) as u64;
        if excess_cap > 0 {
            self.charge_structural(excess_cap)?;
        }
        out.extend_from_slice(bytes);
        self.used_copied_bytes = next_copied;
        Ok(out)
    }
}

fn checked_add_u64(
    acc: &mut u64,
    delta: u64,
    limit: u64,
    structural: bool,
) -> Result<(), FieldError> {
    *acc = acc.checked_add(delta).ok_or_else(|| {
        if structural {
            FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                requested: u64::MAX,
                limit,
            })
        } else {
            FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: u64::MAX,
                limit,
            })
        }
    })?;
    Ok(())
}

fn plugin_key_heap_bytes(key: &PluginKey) -> u64 {
    (key.raw_name().len() as u64).saturating_add(key.canonical_name().len() as u64)
}

fn form_id_fact_heap_bytes(fact: &FormIdFact) -> u64 {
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

fn estimate_requirements(
    view: &RecordFactsView<'_>,
    retention: OpaqueRetention,
    budget: &MaterializeBudget,
) -> Result<(u64, u64), FieldError> {
    let mut copied: u64 = 0;
    let mut structural: u64 = size_of::<RecordFactsOwned>() as u64;
    checked_add_u64(
        &mut structural,
        plugin_key_heap_bytes(&view.plugin_key),
        budget.max_structural_bytes,
        true,
    )?;

    if let RecordFormIdFact::Form(fact) = &view.form_id {
        checked_add_u64(
            &mut structural,
            form_id_fact_heap_bytes(fact),
            budget.max_structural_bytes,
            true,
        )?;
    }

    let groups_bytes = (view.group_path.len() as u64)
        .checked_mul(size_of::<GroupFrame>() as u64)
        .ok_or_else(|| {
            FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                requested: u64::MAX,
                limit: budget.max_structural_bytes,
            })
        })?;
    checked_add_u64(
        &mut structural,
        groups_bytes,
        budget.max_structural_bytes,
        true,
    )?;
    for frame in view.group_path {
        if let Some(pf) = &frame.parent_form_id {
            checked_add_u64(
                &mut structural,
                form_id_fact_heap_bytes(pf),
                budget.max_structural_bytes,
                true,
            )?;
        }
    }

    match &view.body {
        RecordBodyView::OpaqueRecord { raw_body, .. } => {
            if retention == OpaqueRetention::CopyWithinBudget {
                checked_add_u64(
                    &mut copied,
                    raw_body.len() as u64,
                    budget.max_copied_bytes,
                    false,
                )?;
            }
        }
        RecordBodyView::Parsed { entries, .. } => {
            let entries_bytes = (entries.len() as u64)
                .checked_mul(size_of::<FieldEntryOwned>() as u64)
                .ok_or_else(|| {
                    FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                        requested: u64::MAX,
                        limit: budget.max_structural_bytes,
                    })
                })?;
            checked_add_u64(
                &mut structural,
                entries_bytes,
                budget.max_structural_bytes,
                true,
            )?;

            for entry in entries {
                match entry {
                    FieldEntryView::Opaque(opaque) => {
                        if retention == OpaqueRetention::CopyWithinBudget {
                            checked_add_u64(
                                &mut copied,
                                opaque.raw_bytes.len() as u64,
                                budget.max_copied_bytes,
                                false,
                            )?;
                        }
                    }
                    FieldEntryView::Known { value, .. } => match value {
                        FieldValueView::Hedr(_)
                        | FieldValueView::U64(_)
                        | FieldValueView::U32(_) => {}
                        FieldValueView::EditorId(edid) => {
                            checked_add_u64(
                                &mut copied,
                                edid.raw_bytes.len() as u64,
                                budget.max_copied_bytes,
                                false,
                            )?;
                        }
                        FieldValueView::MasterName(bytes) | FieldValueView::FixedBytes(bytes) => {
                            checked_add_u64(
                                &mut copied,
                                bytes.len() as u64,
                                budget.max_copied_bytes,
                                false,
                            )?;
                        }
                        FieldValueView::LocalizedString(LocalizedStringView::Inline {
                            raw_bytes,
                        }) => {
                            checked_add_u64(
                                &mut copied,
                                raw_bytes.len() as u64,
                                budget.max_copied_bytes,
                                false,
                            )?;
                        }
                        FieldValueView::LocalizedString(LocalizedStringView::StringId {
                            source_plugin,
                            ..
                        }) => {
                            checked_add_u64(
                                &mut structural,
                                plugin_key_heap_bytes(source_plugin),
                                budget.max_structural_bytes,
                                true,
                            )?;
                        }
                        FieldValueView::FormIdRef(fact) => {
                            checked_add_u64(
                                &mut structural,
                                form_id_fact_heap_bytes(fact),
                                budget.max_structural_bytes,
                                true,
                            )?;
                        }
                        FieldValueView::FormIdArray(facts) => {
                            let arr_bytes = (facts.len() as u64)
                                .checked_mul(size_of::<FormIdFact>() as u64)
                                .ok_or_else(|| {
                                    FieldError::new(FieldErrorKind::StructuralBudgetExceeded {
                                        requested: u64::MAX,
                                        limit: budget.max_structural_bytes,
                                    })
                                })?;
                            checked_add_u64(
                                &mut structural,
                                arr_bytes,
                                budget.max_structural_bytes,
                                true,
                            )?;
                            for fact in facts {
                                checked_add_u64(
                                    &mut structural,
                                    form_id_fact_heap_bytes(fact),
                                    budget.max_structural_bytes,
                                    true,
                                )?;
                            }
                        }
                    },
                }
            }
        }
    }

    Ok((copied, structural))
}

pub fn materialize_record(
    view: &RecordFactsView<'_>,
    retention: OpaqueRetention,
    budget: &mut MaterializeBudget,
) -> Result<RecordFactsOwned, FieldError> {
    let initial_copied = budget.used_copied_bytes;
    let initial_structural = budget.used_structural_bytes;
    let result = materialize_record_inner(view, retention, budget);
    if result.is_err() {
        budget.used_copied_bytes = initial_copied;
        budget.used_structural_bytes = initial_structural;
    }
    result
}

fn materialize_record_inner(
    view: &RecordFactsView<'_>,
    retention: OpaqueRetention,
    budget: &mut MaterializeBudget,
) -> Result<RecordFactsOwned, FieldError> {
    let record_source_space = match view.span_space {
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

    let (needed_copied, needed_structural) = estimate_requirements(view, retention, budget)
        .map_err(|err| {
            err.with_record(view.record_seq, view.header.record_type)
                .with_offset(view.payload_span.offset)
                .with_span_space(record_source_space)
        })?;

    let projected_copied = budget
        .used_copied_bytes
        .checked_add(needed_copied)
        .ok_or_else(|| {
            FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: u64::MAX,
                limit: budget.max_copied_bytes,
            })
            .with_record(view.record_seq, view.header.record_type)
            .with_offset(view.payload_span.offset)
            .with_span_space(record_source_space)
        })?;
    if projected_copied > budget.max_copied_bytes {
        return Err(FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
            requested: projected_copied,
            limit: budget.max_copied_bytes,
        })
        .with_record(view.record_seq, view.header.record_type)
        .with_offset(view.payload_span.offset)
        .with_span_space(record_source_space));
    }

    budget.charge_structural(needed_structural).map_err(|err| {
        err.with_record(view.record_seq, view.header.record_type)
            .with_offset(view.payload_span.offset)
            .with_span_space(record_source_space)
    })?;

    let mut owned_groups = Vec::new();
    owned_groups
        .try_reserve_exact(view.group_path.len())
        .map_err(|_| {
            FieldError::new(FieldErrorKind::AllocationFailed {
                requested: view.group_path.len(),
            })
            .with_record(view.record_seq, view.header.record_type)
            .with_offset(view.header_span.offset)
            .with_span_space(record_source_space)
        })?;
    let group_excess = owned_groups
        .capacity()
        .saturating_sub(view.group_path.len()) as u64
        * size_of::<GroupFrame>() as u64;
    if group_excess > 0 {
        budget.charge_structural(group_excess).map_err(|err| {
            err.with_record(view.record_seq, view.header.record_type)
                .with_offset(view.header_span.offset)
                .with_span_space(record_source_space)
        })?;
    }
    owned_groups.extend_from_slice(view.group_path);

    let body = match &view.body {
        RecordBodyView::OpaqueRecord { reason, raw_body } => {
            let copied = match retention {
                OpaqueRetention::SpanOnly => None,
                OpaqueRetention::CopyWithinBudget => {
                    Some(budget.copy_slice(raw_body).map_err(|err| {
                        err.with_record(view.record_seq, view.header.record_type)
                            .with_offset(view.payload_span.offset)
                            .with_span_space(record_source_space)
                    })?)
                }
            };
            RecordBodyOwned::OpaqueRecord {
                reason: *reason,
                raw_body: copied,
            }
        }
        RecordBodyView::Parsed {
            schema_coverage,
            entries,
        } => {
            let mut owned_entries = Vec::new();
            owned_entries
                .try_reserve_exact(entries.len())
                .map_err(|_| {
                    FieldError::new(FieldErrorKind::AllocationFailed {
                        requested: entries.len(),
                    })
                    .with_record(view.record_seq, view.header.record_type)
                    .with_offset(view.payload_span.offset)
                    .with_span_space(record_source_space)
                })?;
            let entries_excess = owned_entries.capacity().saturating_sub(entries.len()) as u64
                * size_of::<FieldEntryOwned>() as u64;
            if entries_excess > 0 {
                budget.charge_structural(entries_excess).map_err(|err| {
                    err.with_record(view.record_seq, view.header.record_type)
                        .with_offset(view.payload_span.offset)
                        .with_span_space(record_source_space)
                })?;
            }

            for entry in entries {
                match entry {
                    FieldEntryView::Opaque(opaque) => {
                        let copied = match retention {
                            OpaqueRetention::SpanOnly => None,
                            OpaqueRetention::CopyWithinBudget => {
                                Some(budget.copy_slice(opaque.raw_bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(opaque.path, opaque.framing.data_span.offset)
                                        .with_span_space(opaque.framing.space)
                                })?)
                            }
                        };
                        owned_entries.push(FieldEntryOwned::Opaque(OpaqueFieldOwned {
                            path: opaque.path,
                            framing: opaque.framing,
                            raw_bytes: copied,
                        }));
                    }
                    FieldEntryView::Known {
                        path,
                        framing,
                        value,
                    } => {
                        let owned_value = match value {
                            FieldValueView::Hedr(hedr) => FieldValueOwned::Hedr(*hedr),
                            FieldValueView::EditorId(edid) => {
                                let raw_bytes =
                                    budget.copy_slice(edid.raw_bytes).map_err(|err| {
                                        err.with_record(view.record_seq, view.header.record_type)
                                            .with_field(*path, framing.data_span.offset)
                                            .with_span_space(framing.space)
                                    })?;
                                FieldValueOwned::EditorId(EditorIdOwned {
                                    text_len: edid.text_bytes.len(),
                                    raw_bytes,
                                    nul_terminated: edid.nul_terminated,
                                    has_interior_nul: edid.has_interior_nul,
                                })
                            }
                            FieldValueView::MasterName(bytes) => {
                                let copied = budget.copy_slice(bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(*path, framing.data_span.offset)
                                        .with_span_space(framing.space)
                                })?;
                                FieldValueOwned::MasterName(copied)
                            }
                            FieldValueView::U64(v) => FieldValueOwned::U64(*v),
                            FieldValueView::U32(v) => FieldValueOwned::U32(*v),
                            FieldValueView::FixedBytes(bytes) => {
                                let copied = budget.copy_slice(bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(*path, framing.data_span.offset)
                                        .with_span_space(framing.space)
                                })?;
                                FieldValueOwned::FixedBytes(copied)
                            }
                            FieldValueView::FormIdRef(fact) => {
                                FieldValueOwned::FormIdRef(fact.clone())
                            }
                            FieldValueView::FormIdArray(facts) => {
                                let mut cloned = Vec::new();
                                cloned.try_reserve_exact(facts.len()).map_err(|_| {
                                    FieldError::new(FieldErrorKind::AllocationFailed {
                                        requested: facts.len(),
                                    })
                                    .with_record(view.record_seq, view.header.record_type)
                                    .with_field(*path, framing.data_span.offset)
                                    .with_span_space(framing.space)
                                })?;
                                let arr_excess = cloned.capacity().saturating_sub(facts.len())
                                    as u64
                                    * size_of::<FormIdFact>() as u64;
                                if arr_excess > 0 {
                                    budget.charge_structural(arr_excess).map_err(|err| {
                                        err.with_record(view.record_seq, view.header.record_type)
                                            .with_field(*path, framing.data_span.offset)
                                            .with_span_space(framing.space)
                                    })?;
                                }
                                cloned.extend_from_slice(facts);
                                FieldValueOwned::FormIdArray(cloned)
                            }
                            FieldValueView::LocalizedString(LocalizedStringView::Inline {
                                raw_bytes,
                            }) => {
                                let copied = budget.copy_slice(raw_bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(*path, framing.data_span.offset)
                                        .with_span_space(framing.space)
                                })?;
                                FieldValueOwned::LocalizedString(LocalizedStringOwned::Inline {
                                    raw_bytes: copied,
                                })
                            }
                            FieldValueView::LocalizedString(LocalizedStringView::StringId {
                                id,
                                table,
                                source_plugin,
                                source_revision,
                                raw_bytes,
                            }) => {
                                FieldValueOwned::LocalizedString(LocalizedStringOwned::StringId {
                                    id: *id,
                                    table: *table,
                                    source_plugin: source_plugin.clone(),
                                    source_revision: *source_revision,
                                    raw_bytes: *raw_bytes,
                                })
                            }
                        };
                        owned_entries.push(FieldEntryOwned::Known {
                            path: *path,
                            framing: *framing,
                            value: owned_value,
                        });
                    }
                }
            }
            RecordBodyOwned::Parsed {
                schema_coverage: *schema_coverage,
                entries: owned_entries,
            }
        }
    };

    Ok(RecordFactsOwned {
        plugin_key: view.plugin_key.clone(),
        source_revision: view.source_revision,
        source_slot: view.source_slot,
        file_localized: view.file_localized,
        record_seq: view.record_seq,
        header_span: view.header_span,
        payload_span: view.payload_span,
        is_compressed: view.is_compressed,
        span_space: view.span_space,
        header: view.header,
        form_id: view.form_id.clone(),
        group_path: owned_groups,
        remap_safety: view.remap_safety,
        body,
    })
}
