use std::mem::size_of;

use ck_fields::{
    FieldEntryOwned, FieldEntryView, FieldError, FieldErrorKind, FieldValueOwned, FieldValueView,
    FormIdFact, GroupFrame, LocalizedStringOwned, LocalizedStringView, MaterializeBudget,
    OpaqueRetention, RecordBodyOwned, RecordBodyView, RecordFactsOwned, RecordFactsView,
    RecordFormIdFact, SpanSpace,
};
use ck_format::FourCc;
use ck_keys::{RawResolution, UnconfirmedRuleKind, UnresolvedStatus};
use ck_masters::PluginKey;

use crate::error::{RegistryError, RegistryErrorKind};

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

    pub(crate) const fn used(&self) -> (u64, u64) {
        (self.used_copied_bytes, self.used_structural_bytes)
    }

    pub(crate) const fn remaining_copied(&self) -> u64 {
        self.max_copied_bytes.saturating_sub(self.used_copied_bytes)
    }

    pub(crate) const fn remaining_structural(&self) -> u64 {
        self.max_structural_bytes
            .saturating_sub(self.used_structural_bytes)
    }

    pub(crate) fn check_can_charge(
        &self,
        copied: u64,
        structural: u64,
        record_seq: u64,
        record_type: FourCc,
        payload_offset: u64,
        source_space: SpanSpace,
    ) -> Result<(u64, u64), RegistryError> {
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
        Ok((next_copied, next_structural))
    }

    pub(crate) fn commit(&mut self, next_copied: u64, next_structural: u64) {
        self.used_copied_bytes = next_copied;
        self.used_structural_bytes = next_structural;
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

fn checked_mul_len<T>(len: usize) -> Result<u64, RegistryError> {
    (len as u64)
        .checked_mul(size_of::<T>() as u64)
        .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))
}

fn charge_vec_bytes<T>(
    copied: &mut u64,
    structural: &mut u64,
    v: &Vec<T>,
    count_len_as_copied: bool,
) -> Result<(), RegistryError> {
    let len_bytes = checked_mul_len::<T>(v.len())?;
    let excess_bytes = checked_mul_len::<T>(v.capacity().saturating_sub(v.len()))?;
    if count_len_as_copied {
        checked_add(copied, len_bytes)?;
        checked_add(structural, excess_bytes)?;
    } else {
        checked_add(structural, len_bytes)?;
        checked_add(structural, excess_bytes)?;
    }
    Ok(())
}

pub(crate) fn estimate_view_retained_bytes(
    view: &RecordFactsView<'_>,
    retention: OpaqueRetention,
) -> Result<(u64, u64), RegistryError> {
    let mut copied: u64 = 0;
    let mut structural: u64 = size_of::<RecordFactsOwned>() as u64;
    checked_add(&mut structural, plugin_key_heap_bytes(&view.plugin_key))?;
    if let RecordFormIdFact::Form(fact) = &view.form_id {
        checked_add(&mut structural, form_id_fact_heap_bytes(fact))?;
    }
    checked_add(
        &mut structural,
        checked_mul_len::<GroupFrame>(view.group_path.len())?,
    )?;
    for frame in view.group_path {
        if let Some(pf) = &frame.parent_form_id {
            checked_add(&mut structural, form_id_fact_heap_bytes(pf))?;
        }
    }
    match &view.body {
        RecordBodyView::OpaqueRecord { raw_body, .. } => {
            if retention == OpaqueRetention::CopyWithinBudget {
                checked_add(&mut copied, raw_body.len() as u64)?;
            }
        }
        RecordBodyView::Parsed { entries, .. } => {
            checked_add(
                &mut structural,
                checked_mul_len::<FieldEntryOwned>(entries.len())?,
            )?;
            for entry in entries {
                match entry {
                    FieldEntryView::Opaque(opaque) => {
                        if retention == OpaqueRetention::CopyWithinBudget {
                            checked_add(&mut copied, opaque.raw_bytes.len() as u64)?;
                        }
                    }
                    FieldEntryView::Known { value, .. } => match value {
                        FieldValueView::Hedr(_)
                        | FieldValueView::U64(_)
                        | FieldValueView::U32(_) => {}
                        FieldValueView::EditorId(edid) => {
                            checked_add(&mut copied, edid.raw_bytes.len() as u64)?;
                        }
                        FieldValueView::MasterName(b) | FieldValueView::FixedBytes(b) => {
                            checked_add(&mut copied, b.len() as u64)?;
                        }
                        FieldValueView::FormIdRef(fact) => {
                            checked_add(&mut structural, form_id_fact_heap_bytes(fact))?;
                        }
                        FieldValueView::FormIdArray(facts) => {
                            checked_add(
                                &mut structural,
                                checked_mul_len::<FormIdFact>(facts.len())?,
                            )?;
                            for fact in facts {
                                checked_add(&mut structural, form_id_fact_heap_bytes(fact))?;
                            }
                        }
                        FieldValueView::LocalizedString(LocalizedStringView::Inline {
                            raw_bytes,
                        }) => {
                            checked_add(&mut copied, raw_bytes.len() as u64)?;
                        }
                        FieldValueView::LocalizedString(LocalizedStringView::StringId {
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

pub(crate) fn estimate_owned_retained_bytes(
    owned: &RecordFactsOwned,
    retention: OpaqueRetention,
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
            if retention == OpaqueRetention::CopyWithinBudget {
                if let Some(bytes) = raw_body {
                    charge_vec_bytes(&mut copied, &mut structural, bytes, true)?;
                }
            }
        }
        RecordBodyOwned::Parsed { entries, .. } => {
            charge_vec_bytes(&mut copied, &mut structural, entries, false)?;
            for entry in entries {
                match entry {
                    FieldEntryOwned::Opaque(opaque) => {
                        if retention == OpaqueRetention::CopyWithinBudget {
                            if let Some(bytes) = &opaque.raw_bytes {
                                charge_vec_bytes(&mut copied, &mut structural, bytes, true)?;
                            }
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
