use crate::error::{FieldError, FieldErrorKind};
use crate::types::{
    EditorIdOwned, FieldEntryOwned, FieldEntryView, FieldValueOwned, FieldValueView,
    LocalizedStringOwned, LocalizedStringView, OpaqueFieldOwned, RecordBodyOwned, RecordBodyView,
    RecordFactsOwned, RecordFactsView,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueRetention {
    SpanOnly,
    CopyWithinBudget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterializeBudget {
    max_bytes: u64,
    used_bytes: u64,
}

impl MaterializeBudget {
    pub const fn new(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            used_bytes: 0,
        }
    }

    pub const fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    pub const fn used_bytes(&self) -> u64 {
        self.used_bytes
    }

    pub const fn remaining_bytes(&self) -> u64 {
        self.max_bytes.saturating_sub(self.used_bytes)
    }

    fn copy_slice(&mut self, bytes: &[u8]) -> Result<Vec<u8>, FieldError> {
        let len_u64 = bytes.len() as u64;
        let next = self.used_bytes.checked_add(len_u64).ok_or_else(|| {
            FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: len_u64,
                limit: self.max_bytes,
            })
        })?;
        if next > self.max_bytes {
            return Err(FieldError::new(FieldErrorKind::MaterializeBudgetExceeded {
                requested: next,
                limit: self.max_bytes,
            }));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(bytes.len()).map_err(|_| {
            FieldError::new(FieldErrorKind::AllocationFailed {
                requested: bytes.len(),
            })
        })?;
        out.extend_from_slice(bytes);
        self.used_bytes = next;
        Ok(out)
    }
}

pub fn materialize_record(
    view: &RecordFactsView<'_>,
    retention: OpaqueRetention,
    budget: &mut MaterializeBudget,
) -> Result<RecordFactsOwned, FieldError> {
    let initial_used = budget.used_bytes;
    let result = materialize_record_inner(view, retention, budget);
    if result.is_err() {
        budget.used_bytes = initial_used;
    }
    result
}

fn materialize_record_inner(
    view: &RecordFactsView<'_>,
    retention: OpaqueRetention,
    budget: &mut MaterializeBudget,
) -> Result<RecordFactsOwned, FieldError> {
    let body = match &view.body {
        RecordBodyView::OpaqueRecord { reason, raw_body } => {
            let copied = match retention {
                OpaqueRetention::SpanOnly => None,
                OpaqueRetention::CopyWithinBudget => {
                    Some(budget.copy_slice(raw_body).map_err(|err| {
                        err.with_record(view.record_seq, view.header.record_type)
                            .with_offset(view.payload_span.offset)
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
            let mut owned_entries = Vec::with_capacity(entries.len());
            for entry in entries {
                match entry {
                    FieldEntryView::Opaque(opaque) => {
                        let copied = match retention {
                            OpaqueRetention::SpanOnly => None,
                            OpaqueRetention::CopyWithinBudget => {
                                Some(budget.copy_slice(opaque.raw_bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(opaque.path, opaque.framing.data_span.offset)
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
                                })?;
                                FieldValueOwned::MasterName(copied)
                            }
                            FieldValueView::U64(v) => FieldValueOwned::U64(*v),
                            FieldValueView::U32(v) => FieldValueOwned::U32(*v),
                            FieldValueView::FixedBytes(bytes) => {
                                let copied = budget.copy_slice(bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(*path, framing.data_span.offset)
                                })?;
                                FieldValueOwned::FixedBytes(copied)
                            }
                            FieldValueView::FormIdRef(fact) => {
                                FieldValueOwned::FormIdRef(fact.clone())
                            }
                            FieldValueView::FormIdArray(facts) => {
                                FieldValueOwned::FormIdArray(facts.clone())
                            }
                            FieldValueView::LocalizedString(LocalizedStringView::Inline {
                                raw_bytes,
                            }) => {
                                let copied = budget.copy_slice(raw_bytes).map_err(|err| {
                                    err.with_record(view.record_seq, view.header.record_type)
                                        .with_field(*path, framing.data_span.offset)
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
        group_path: view.group_path.to_vec(),
        remap_safety: view.remap_safety,
        body,
    })
}
