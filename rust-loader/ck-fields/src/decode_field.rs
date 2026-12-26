use ck_format::{
    read_u32_le, read_u64_le, FourCc, HedrFields, SubrecordSizeKind, Tes4Header, HEDR_DATA_SIZE,
    MASTER_DATA_SIZE,
};
use ck_io::CancelToken;
use ck_keys::{PluginKeyResolver, RawFormContext, RawResolution};
use ck_prep::CancelObserver;

use crate::error::{FieldError, FieldErrorKind};
use crate::schema::{FieldKind, FieldRule};
use crate::types::{
    EditorIdView, ExtractLimits, FieldPath, FieldValueView, FormIdFact, LocalizedStringView,
    SpanSpace, SubrecordFraming,
};

const CANCEL_POLL_STRIDE: usize = 256;

#[derive(Clone, Copy)]
pub(crate) enum CancelProbe<'a> {
    None,
    Token(&'a CancelToken),
    Prep(&'a CancelObserver),
}

impl<'a> CancelProbe<'a> {
    pub(crate) fn from_opt_token(token: Option<&'a CancelToken>) -> Self {
        match token {
            Some(t) => Self::Token(t),
            None => Self::None,
        }
    }

    pub(crate) fn is_cancelled(self) -> bool {
        match self {
            Self::None => false,
            Self::Token(t) => t.is_cancelled(),
            Self::Prep(o) => o.is_cancelled(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn decode_field_value<'a>(
    rule: &FieldRule,
    framing: SubrecordFraming,
    raw_bytes: &'a [u8],
    path: FieldPath,
    resolver: PluginKeyResolver<'_>,
    record_seq: u64,
    record_type: FourCc,
    file_localized: bool,
    preparsed_tes4: Option<&'a Tes4Header>,
    limits: ExtractLimits,
    form_ref_count: &mut usize,
    cancel: CancelProbe<'_>,
) -> Result<(FieldValueView<'a>, bool), FieldError> {
    let data_offset = framing.data_span.offset;
    let actual_len = raw_bytes.len() as u64;
    let span_space = framing.space;

    match rule.kind {
        FieldKind::Hedr => {
            if !matches!(framing.size_kind, SubrecordSizeKind::Short(HEDR_DATA_SIZE))
                || framing.raw_short_len != HEDR_DATA_SIZE
                || actual_len != HEDR_DATA_SIZE as u64
            {
                return Err(FieldError::new(FieldErrorKind::InvalidHedrFraming)
                    .with_record(record_seq, record_type)
                    .with_field(path, framing.header_span.offset)
                    .with_span_space(span_space));
            }
            let parsed = HedrFields {
                version_bits: read_u32_le(&raw_bytes[0..4], data_offset)
                    .map_err(|e| format_field_err(e, record_seq, record_type, path, span_space))?,
                num_records: read_u32_le(&raw_bytes[4..8], data_offset + 4)
                    .map_err(|e| format_field_err(e, record_seq, record_type, path, span_space))?,
                next_form_id: read_u32_le(&raw_bytes[8..12], data_offset + 8)
                    .map_err(|e| format_field_err(e, record_seq, record_type, path, span_space))?,
            };
            if let Some(tes4) = preparsed_tes4 {
                if tes4.hedr != parsed {
                    return Err(FieldError::new(FieldErrorKind::InvalidHedrFraming)
                        .with_record(record_seq, record_type)
                        .with_field(path, data_offset)
                        .with_span_space(span_space));
                }
            }
            Ok((FieldValueView::Hedr(parsed), false))
        }
        FieldKind::EditorId => Ok((FieldValueView::EditorId(parse_editor_id(raw_bytes)), false)),
        FieldKind::MasterName => Ok((FieldValueView::MasterName(raw_bytes), false)),
        FieldKind::MasterDataU64 => {
            if actual_len != MASTER_DATA_SIZE {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: MASTER_DATA_SIZE,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let val = read_u64_le(raw_bytes, data_offset)
                .map_err(|e| format_field_err(e, record_seq, record_type, path, span_space))?;
            Ok((FieldValueView::U64(val), false))
        }
        FieldKind::U32 => {
            if actual_len != 4 {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: 4,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let val = read_u32_le(raw_bytes, data_offset)
                .map_err(|e| format_field_err(e, record_seq, record_type, path, span_space))?;
            Ok((FieldValueView::U32(val), false))
        }
        FieldKind::FixedBytes { exact_len } => {
            if actual_len != exact_len {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: exact_len,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            Ok((FieldValueView::FixedBytes(raw_bytes), false))
        }
        FieldKind::FormIdRef => {
            if actual_len != 4 {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: 4,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let next_refs = form_ref_count.checked_add(1).ok_or_else(|| {
                FieldError::new(FieldErrorKind::FormRefLimitExceeded {
                    count: usize::MAX,
                    limit: limits.max_form_refs_per_record,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space)
            })?;
            if next_refs > limits.max_form_refs_per_record {
                return Err(FieldError::new(FieldErrorKind::FormRefLimitExceeded {
                    count: next_refs,
                    limit: limits.max_form_refs_per_record,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let raw_u32 = read_u32_le(raw_bytes, data_offset)
                .map_err(|e| format_field_err(e, record_seq, record_type, path, span_space))?;
            let context = RawFormContext::field_reference(
                Some(record_type),
                Some(framing.tag),
                Some(record_seq),
                Some(data_offset),
            );
            let fact = resolve_form_id_u32(
                resolver,
                raw_u32,
                context,
                Some(record_seq),
                record_type,
                Some(path),
                data_offset,
                span_space,
            )?;
            *form_ref_count = next_refs;
            let unresolved = fact.resolution.unresolved_status().is_some();
            Ok((FieldValueView::FormIdRef(fact), unresolved))
        }
        FieldKind::FormIdArray => {
            if actual_len % 4 != 0 {
                return Err(FieldError::new(FieldErrorKind::FieldAlignmentMismatch {
                    element_size: 4,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let count = raw_bytes.len() / 4;
            if count > limits.max_form_refs_per_array {
                return Err(FieldError::new(FieldErrorKind::FormRefLimitExceeded {
                    count,
                    limit: limits.max_form_refs_per_array,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let next_refs = form_ref_count.checked_add(count).ok_or_else(|| {
                FieldError::new(FieldErrorKind::FormRefLimitExceeded {
                    count: usize::MAX,
                    limit: limits.max_form_refs_per_record,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space)
            })?;
            if next_refs > limits.max_form_refs_per_record {
                return Err(FieldError::new(FieldErrorKind::FormRefLimitExceeded {
                    count: next_refs,
                    limit: limits.max_form_refs_per_record,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset)
                .with_span_space(span_space));
            }
            let mut out = Vec::new();
            out.try_reserve_exact(count).map_err(|_| {
                FieldError::new(FieldErrorKind::AllocationFailed { requested: count })
                    .with_record(record_seq, record_type)
                    .with_field(path, data_offset)
                    .with_span_space(span_space)
            })?;
            let mut any_unresolved = false;
            for (idx, chunk) in raw_bytes.chunks_exact(4).enumerate() {
                if idx % CANCEL_POLL_STRIDE == 0 && cancel.is_cancelled() {
                    return Err(FieldError::new(FieldErrorKind::Cancelled)
                        .with_record(record_seq, record_type)
                        .with_field(path, data_offset)
                        .with_span_space(span_space));
                }
                let elem_offset = data_offset.checked_add((idx as u64) * 4).ok_or_else(|| {
                    FieldError::new(FieldErrorKind::OffsetOverflow)
                        .with_record(record_seq, record_type)
                        .with_field(path, data_offset)
                        .with_span_space(span_space)
                })?;
                let raw_u32 = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                let context = RawFormContext::field_reference(
                    Some(record_type),
                    Some(framing.tag),
                    Some(record_seq),
                    Some(elem_offset),
                );
                let fact = resolve_form_id_u32(
                    resolver,
                    raw_u32,
                    context,
                    Some(record_seq),
                    record_type,
                    Some(path),
                    elem_offset,
                    span_space,
                )?;
                if fact.resolution.unresolved_status().is_some() {
                    any_unresolved = true;
                }
                out.push(fact);
            }
            *form_ref_count = next_refs;
            Ok((FieldValueView::FormIdArray(out), any_unresolved))
        }
        FieldKind::LocalizedString { table } => {
            if file_localized {
                if actual_len != 4 {
                    return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                        expected: 4,
                        actual: actual_len,
                    })
                    .with_record(record_seq, record_type)
                    .with_field(path, data_offset)
                    .with_span_space(span_space));
                }
                let raw_arr = [raw_bytes[0], raw_bytes[1], raw_bytes[2], raw_bytes[3]];
                let id = u32::from_le_bytes(raw_arr);
                let plugin = resolver.plugin();
                Ok((
                    FieldValueView::LocalizedString(LocalizedStringView::StringId {
                        id,
                        table,
                        source_plugin: plugin.key.clone(),
                        source_revision: plugin.revision,
                        raw_bytes: raw_arr,
                    }),
                    false,
                ))
            } else {
                Ok((
                    FieldValueView::LocalizedString(LocalizedStringView::Inline { raw_bytes }),
                    false,
                ))
            }
        }
    }
}

pub(crate) fn parse_editor_id(raw_bytes: &[u8]) -> EditorIdView<'_> {
    let nul_terminated = raw_bytes.last() == Some(&0);
    let text_bytes = if nul_terminated {
        &raw_bytes[..raw_bytes.len() - 1]
    } else {
        raw_bytes
    };
    let has_interior_nul = text_bytes.contains(&0);
    EditorIdView {
        raw_bytes,
        text_bytes,
        nul_terminated,
        has_interior_nul,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_form_id_u32(
    resolver: PluginKeyResolver<'_>,
    raw_u32: u32,
    context: RawFormContext,
    record_seq: Option<u64>,
    record_type: FourCc,
    field_path: Option<FieldPath>,
    offset: u64,
    span_space: SpanSpace,
) -> Result<FormIdFact, FieldError> {
    let resolution = resolver.resolve_u32(raw_u32, context).map_err(|err| {
        let mut fe = FieldError::new(FieldErrorKind::Key(err))
            .with_offset(offset)
            .with_span_space(span_space);
        fe.record_seq = record_seq;
        fe.record_type = Some(record_type);
        if let Some(path) = field_path {
            fe = fe.with_field(path, offset);
        }
        fe
    })?;
    let session_key = match &resolution {
        RawResolution::Resolved(resolved) => {
            let key = resolver
                .stable_to_session(&resolved.stable_key)
                .map_err(|err| {
                    let mut fe = FieldError::new(FieldErrorKind::Key(err))
                        .with_offset(offset)
                        .with_span_space(span_space);
                    fe.record_seq = record_seq;
                    fe.record_type = Some(record_type);
                    if let Some(path) = field_path {
                        fe = fe.with_field(path, offset);
                    }
                    fe
                })?;
            Some(key)
        }
        RawResolution::Null { .. } | RawResolution::Unresolved { .. } => None,
    };
    let raw = resolution.raw().clone();
    Ok(FormIdFact {
        raw,
        source_slot: resolver.plugin().slot,
        resolution,
        session_key,
    })
}

fn format_field_err(
    err: ck_format::FormatError,
    record_seq: u64,
    record_type: FourCc,
    path: FieldPath,
    span_space: SpanSpace,
) -> FieldError {
    let offset = err.offset;
    FieldError::new(FieldErrorKind::Format(err))
        .with_record(record_seq, record_type)
        .with_field(path, offset)
        .with_span_space(span_space)
}
