use ck_decode::{DecodedRecordView, DecodedSubrecordLayout};
use ck_format::{
    read_u32_le, read_u64_le, FourCc, HedrFields, SubrecordSizeKind, Tes4Header, FOURCC_TES4,
    HEDR_DATA_SIZE, MASTER_DATA_SIZE,
};
use ck_keys::{KeySession, PluginKeyResolver, RawFormContext, RawResolution};

use crate::counts::{RuleCounts, TagCounts};
use crate::error::{FieldError, FieldErrorKind};
use crate::schema::{
    FieldKind, FieldRule, OrderConstraint, RecordSchema, SchemaCoverage, SchemaMatch,
    SchemaRegistry,
};
use crate::types::{
    EditorIdView, FieldEntryView, FieldPath, FieldPathSegment, FieldValueView, FormIdFact,
    GroupFrame, LocalizedStringView, OpaqueBlockReason, OpaqueFieldView, RecordBodyView,
    RecordFactsView, RecordFormIdFact, RemapSafety, SpanSpace, SubrecordFraming,
};

#[derive(Debug, Clone, Copy)]
pub struct RecordExtractContext<'a> {
    pub file_localized: bool,
    pub group_path: &'a [GroupFrame],
    pub tes4_header: Option<&'a Tes4Header>,
}

impl<'a> RecordExtractContext<'a> {
    pub const fn new(file_localized: bool, group_path: &'a [GroupFrame]) -> Self {
        Self {
            file_localized,
            group_path,
            tes4_header: None,
        }
    }

    pub const fn with_tes4(mut self, tes4: &'a Tes4Header) -> Self {
        self.tes4_header = Some(tes4);
        self
    }
}

pub fn extract_record_view<'a>(
    registry: &SchemaRegistry,
    session: &KeySession,
    resolver: PluginKeyResolver<'_>,
    view: &'a DecodedRecordView<'a>,
    ctx: RecordExtractContext<'a>,
) -> Result<RecordFactsView<'a>, FieldError> {
    let binding = view.binding();
    let header = binding.header;
    let record_seq = binding.record_seq;
    let plugin = resolver.plugin();

    let span_space = if binding.is_compressed() {
        SpanSpace::DecodedBody {
            source_generation: binding.source_generation,
            source_instance: binding.source_instance,
            record_seq,
        }
    } else {
        SpanSpace::SourceFile {
            source_generation: binding.source_generation,
            source_instance: binding.source_instance,
        }
    };

    let form_id = if header.record_type == FOURCC_TES4 {
        RecordFormIdFact::FileHeader {
            raw: header.form_id,
        }
    } else {
        let form_id_offset = binding.header_span.offset.checked_add(12).ok_or_else(|| {
            FieldError::new(FieldErrorKind::OffsetOverflow)
                .with_record(record_seq, header.record_type)
                .with_offset(binding.header_span.offset)
        })?;
        let context = RawFormContext::record_definition(Some(header.record_type), Some(record_seq));
        let fact = resolve_form_id_u32(
            session,
            resolver,
            header.form_id,
            context,
            Some(record_seq),
            header.record_type,
            None,
            form_id_offset,
        )?;
        RecordFormIdFact::Form(fact)
    };

    if view.subrecord_layout() == DecodedSubrecordLayout::Opaque {
        return Ok(opaque_record_view(
            plugin,
            ctx,
            binding,
            span_space,
            form_id,
            OpaqueBlockReason::OpaqueNonSubrecordBody,
            view.body(),
        ));
    }

    let schema = match registry.lookup(header.record_type, header.internal_version) {
        SchemaMatch::Known(schema) => schema,
        SchemaMatch::UnknownRecordType => {
            return Ok(opaque_record_view(
                plugin,
                ctx,
                binding,
                span_space,
                form_id,
                OpaqueBlockReason::UnknownRecordType,
                view.body(),
            ));
        }
        SchemaMatch::UnknownRecordVersion { internal_version } => {
            return Ok(opaque_record_view(
                plugin,
                ctx,
                binding,
                span_space,
                form_id,
                OpaqueBlockReason::UnknownRecordVersion { internal_version },
                view.body(),
            ));
        }
    };

    let (entries, has_opaque_field) =
        extract_known_subrecords(schema, session, resolver, view, span_space, ctx)?;

    let remap_safety = if has_opaque_field {
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::OpaqueFieldPresent)
    } else if schema.coverage == SchemaCoverage::Partial {
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::PartialRecordSchema)
    } else {
        RemapSafety::SchemaCovered
    };

    Ok(RecordFactsView {
        plugin_key: plugin.key.clone(),
        source_revision: plugin.revision,
        source_slot: plugin.slot,
        file_localized: ctx.file_localized,
        record_seq,
        header_span: binding.header_span,
        payload_span: binding.payload_span,
        is_compressed: binding.is_compressed(),
        span_space,
        header,
        form_id,
        group_path: ctx.group_path,
        remap_safety,
        body: RecordBodyView::Parsed {
            schema_coverage: schema.coverage,
            entries,
        },
    })
}

fn opaque_record_view<'a>(
    plugin: &ck_keys::PluginNamespace,
    ctx: RecordExtractContext<'a>,
    binding: &ck_decode::RecordBinding,
    span_space: SpanSpace,
    form_id: RecordFormIdFact,
    reason: OpaqueBlockReason,
    raw_body: &'a [u8],
) -> RecordFactsView<'a> {
    RecordFactsView {
        plugin_key: plugin.key.clone(),
        source_revision: plugin.revision,
        source_slot: plugin.slot,
        file_localized: ctx.file_localized,
        record_seq: binding.record_seq,
        header_span: binding.header_span,
        payload_span: binding.payload_span,
        is_compressed: binding.is_compressed(),
        span_space,
        header: binding.header,
        form_id,
        group_path: ctx.group_path,
        remap_safety: RemapSafety::OpaqueBlocked(reason),
        body: RecordBodyView::OpaqueRecord { reason, raw_body },
    }
}

fn extract_known_subrecords<'a>(
    schema: &RecordSchema,
    session: &KeySession,
    resolver: PluginKeyResolver<'_>,
    view: &'a DecodedRecordView<'a>,
    span_space: SpanSpace,
    ctx: RecordExtractContext<'a>,
) -> Result<(Vec<FieldEntryView<'a>>, bool), FieldError> {
    let header = view.header();
    let record_seq = view.record_seq();
    let base_offset = view.subrecord_base_offset();
    let body = view.body();

    let mut entries = Vec::new();
    let mut root_tag_counts = TagCounts::new();
    let mut child_tag_counts = TagCounts::new();
    let mut root_rule_counts = RuleCounts::new(schema.rules.len());
    let mut child_rule_counts = RuleCounts::new(schema.rules.len());
    let mut active_parent: Option<FieldPathSegment> = None;
    let mut prev_tag: Option<FourCc> = None;
    let mut subrecord_ordinal: usize = 0;
    let mut has_opaque_field = false;

    for sub_res in view.subrecords() {
        let sub = sub_res.map_err(|err| {
            FieldError::new(FieldErrorKind::Format(err.clone()))
                .with_record(record_seq, header.record_type)
                .with_offset(err.offset)
        })?;
        let framing = SubrecordFraming::from_view(sub, span_space);
        let raw_bytes = sub.data_span.slice(base_offset, body).map_err(|err| {
            FieldError::new(FieldErrorKind::Format(err.clone()))
                .with_record(record_seq, header.record_type)
                .with_offset(err.offset)
        })?;

        let matched_child = active_parent.and_then(|parent| {
            schema
                .find_child_rule(parent.tag, sub.tag)
                .map(|m| (parent, m))
        });

        if let Some((parent, (rule_idx, rule))) = matched_child {
            let occ = child_tag_counts.next_occurrence(sub.tag);
            let path = FieldPath::from_parent_and_leaf(parent, FieldPathSegment::new(sub.tag, occ));
            check_rule_constraints(
                rule,
                child_rule_counts.as_slice()[rule_idx],
                prev_tag,
                subrecord_ordinal,
                record_seq,
                header.record_type,
                path,
                framing.header_span.offset,
            )?;
            child_rule_counts.as_mut_slice()[rule_idx] += 1;
            let value = decode_field_value(
                rule,
                framing,
                raw_bytes,
                path,
                session,
                resolver,
                record_seq,
                header.record_type,
                ctx,
            )?;
            entries.push(FieldEntryView::Known {
                path,
                framing,
                value,
            });
        } else {
            if let Some(parent) = active_parent.take() {
                verify_required_children(
                    schema,
                    parent,
                    child_rule_counts.as_slice(),
                    record_seq,
                    header.record_type,
                    framing.header_span.offset,
                )?;
                child_tag_counts.clear();
                child_rule_counts.reset();
            }

            let occ = root_tag_counts.next_occurrence(sub.tag);
            let path = FieldPath::root(sub.tag, occ);

            if let Some((rule_idx, rule)) = schema.find_root_rule(sub.tag) {
                check_rule_constraints(
                    rule,
                    root_rule_counts.as_slice()[rule_idx],
                    prev_tag,
                    subrecord_ordinal,
                    record_seq,
                    header.record_type,
                    path,
                    framing.header_span.offset,
                )?;
                root_rule_counts.as_mut_slice()[rule_idx] += 1;
                let value = decode_field_value(
                    rule,
                    framing,
                    raw_bytes,
                    path,
                    session,
                    resolver,
                    record_seq,
                    header.record_type,
                    ctx,
                )?;
                entries.push(FieldEntryView::Known {
                    path,
                    framing,
                    value,
                });
                if schema.has_children(sub.tag) {
                    active_parent = Some(FieldPathSegment::new(sub.tag, occ));
                }
            } else if schema.is_child_only_tag(sub.tag) {
                return Err(FieldError::new(FieldErrorKind::FieldOrderViolation {
                    reason: "child subrecord appeared without active parent",
                })
                .with_record(record_seq, header.record_type)
                .with_field(path, framing.header_span.offset));
            } else {
                has_opaque_field = true;
                entries.push(FieldEntryView::Opaque(OpaqueFieldView {
                    path,
                    framing,
                    raw_bytes,
                }));
            }
        }

        prev_tag = Some(sub.tag);
        subrecord_ordinal += 1;
    }

    let end_offset = base_offset.saturating_add(body.len() as u64);
    if let Some(parent) = active_parent.take() {
        verify_required_children(
            schema,
            parent,
            child_rule_counts.as_slice(),
            record_seq,
            header.record_type,
            end_offset,
        )?;
    }

    for (rule_idx, rule) in schema.rules.iter().enumerate() {
        if rule.parent_tag.is_none()
            && rule.cardinality.is_required()
            && root_rule_counts.as_slice()[rule_idx] == 0
        {
            return Err(
                FieldError::new(FieldErrorKind::MissingRequiredField { tag: rule.tag })
                    .with_record(record_seq, header.record_type)
                    .with_offset(end_offset),
            );
        }
    }

    Ok((entries, has_opaque_field))
}

#[allow(clippy::too_many_arguments)]
fn check_rule_constraints(
    rule: &FieldRule,
    seen_count: u32,
    prev_tag: Option<FourCc>,
    subrecord_ordinal: usize,
    record_seq: u64,
    record_type: FourCc,
    path: FieldPath,
    offset: u64,
) -> Result<(), FieldError> {
    match rule.order {
        OrderConstraint::Any => {}
        OrderConstraint::MustBeFirst => {
            if subrecord_ordinal != 0 {
                return Err(FieldError::new(FieldErrorKind::FieldOrderViolation {
                    reason: "field must be the first subrecord",
                })
                .with_record(record_seq, record_type)
                .with_field(path, offset));
            }
        }
        OrderConstraint::ImmediatelyAfter(expected_prev) => {
            if prev_tag != Some(expected_prev) {
                return Err(FieldError::new(FieldErrorKind::FieldOrderViolation {
                    reason: "field must immediately follow required predecessor",
                })
                .with_record(record_seq, record_type)
                .with_field(path, offset));
            }
        }
    }

    if let Some(max_occurrences) = rule.cardinality.max_occurrences() {
        if seen_count >= max_occurrences {
            return Err(FieldError::new(FieldErrorKind::DuplicateFieldNotAllowed {
                max_occurrences,
            })
            .with_record(record_seq, record_type)
            .with_field(path, offset));
        }
    }
    Ok(())
}

fn verify_required_children(
    schema: &RecordSchema,
    parent: FieldPathSegment,
    child_rule_counts: &[u32],
    record_seq: u64,
    record_type: FourCc,
    offset: u64,
) -> Result<(), FieldError> {
    for (rule_idx, rule) in schema.child_rules(parent.tag) {
        if rule.cardinality.is_required() && child_rule_counts[rule_idx] == 0 {
            let missing_path =
                FieldPath::from_parent_and_leaf(parent, FieldPathSegment::new(rule.tag, 0));
            return Err(
                FieldError::new(FieldErrorKind::MissingRequiredField { tag: rule.tag })
                    .with_record(record_seq, record_type)
                    .with_field(missing_path, offset),
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn decode_field_value<'a>(
    rule: &FieldRule,
    framing: SubrecordFraming,
    raw_bytes: &'a [u8],
    path: FieldPath,
    session: &KeySession,
    resolver: PluginKeyResolver<'_>,
    record_seq: u64,
    record_type: FourCc,
    ctx: RecordExtractContext<'a>,
) -> Result<FieldValueView<'a>, FieldError> {
    let data_offset = framing.data_span.offset;
    let actual_len = raw_bytes.len() as u64;

    match rule.kind {
        FieldKind::Hedr => {
            if !matches!(framing.size_kind, SubrecordSizeKind::Short(HEDR_DATA_SIZE))
                || framing.raw_short_len != HEDR_DATA_SIZE
                || actual_len != HEDR_DATA_SIZE as u64
            {
                return Err(FieldError::new(FieldErrorKind::InvalidHedrFraming)
                    .with_record(record_seq, record_type)
                    .with_field(path, framing.header_span.offset));
            }
            let parsed = HedrFields {
                version_bits: read_u32_le(&raw_bytes[0..4], data_offset)
                    .map_err(|e| format_field_err(e, record_seq, record_type, path))?,
                num_records: read_u32_le(&raw_bytes[4..8], data_offset + 4)
                    .map_err(|e| format_field_err(e, record_seq, record_type, path))?,
                next_form_id: read_u32_le(&raw_bytes[8..12], data_offset + 8)
                    .map_err(|e| format_field_err(e, record_seq, record_type, path))?,
            };
            if let Some(tes4) = ctx.tes4_header {
                if tes4.hedr != parsed {
                    return Err(FieldError::new(FieldErrorKind::InvalidHedrFraming)
                        .with_record(record_seq, record_type)
                        .with_field(path, data_offset));
                }
            }
            Ok(FieldValueView::Hedr(parsed))
        }
        FieldKind::EditorId => Ok(FieldValueView::EditorId(parse_editor_id(raw_bytes))),
        FieldKind::MasterName => Ok(FieldValueView::MasterName(raw_bytes)),
        FieldKind::MasterDataU64 => {
            if actual_len != MASTER_DATA_SIZE {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: MASTER_DATA_SIZE,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset));
            }
            let val = read_u64_le(raw_bytes, data_offset)
                .map_err(|e| format_field_err(e, record_seq, record_type, path))?;
            Ok(FieldValueView::U64(val))
        }
        FieldKind::U32 => {
            if actual_len != 4 {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: 4,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset));
            }
            let val = read_u32_le(raw_bytes, data_offset)
                .map_err(|e| format_field_err(e, record_seq, record_type, path))?;
            Ok(FieldValueView::U32(val))
        }
        FieldKind::FixedBytes { exact_len } => {
            if actual_len != exact_len {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: exact_len,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset));
            }
            Ok(FieldValueView::FixedBytes(raw_bytes))
        }
        FieldKind::FormIdRef => {
            if actual_len != 4 {
                return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                    expected: 4,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset));
            }
            let raw_u32 = read_u32_le(raw_bytes, data_offset)
                .map_err(|e| format_field_err(e, record_seq, record_type, path))?;
            let context = RawFormContext::field_reference(
                Some(record_type),
                Some(framing.tag),
                Some(record_seq),
                Some(data_offset),
            );
            let fact = resolve_form_id_u32(
                session,
                resolver,
                raw_u32,
                context,
                Some(record_seq),
                record_type,
                Some(path),
                data_offset,
            )?;
            Ok(FieldValueView::FormIdRef(fact))
        }
        FieldKind::FormIdArray => {
            if actual_len % 4 != 0 {
                return Err(FieldError::new(FieldErrorKind::FieldAlignmentMismatch {
                    element_size: 4,
                    actual: actual_len,
                })
                .with_record(record_seq, record_type)
                .with_field(path, data_offset));
            }
            let count = raw_bytes.len() / 4;
            let mut out = Vec::with_capacity(count);
            for (idx, chunk) in raw_bytes.chunks_exact(4).enumerate() {
                let elem_offset = data_offset.checked_add((idx as u64) * 4).ok_or_else(|| {
                    FieldError::new(FieldErrorKind::OffsetOverflow)
                        .with_record(record_seq, record_type)
                        .with_field(path, data_offset)
                })?;
                let raw_u32 = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                let context = RawFormContext::field_reference(
                    Some(record_type),
                    Some(framing.tag),
                    Some(record_seq),
                    Some(elem_offset),
                );
                let fact = resolve_form_id_u32(
                    session,
                    resolver,
                    raw_u32,
                    context,
                    Some(record_seq),
                    record_type,
                    Some(path),
                    elem_offset,
                )?;
                out.push(fact);
            }
            Ok(FieldValueView::FormIdArray(out))
        }
        FieldKind::LocalizedString { table } => {
            if ctx.file_localized {
                if actual_len != 4 {
                    return Err(FieldError::new(FieldErrorKind::FieldLengthMismatch {
                        expected: 4,
                        actual: actual_len,
                    })
                    .with_record(record_seq, record_type)
                    .with_field(path, data_offset));
                }
                let raw_arr = [raw_bytes[0], raw_bytes[1], raw_bytes[2], raw_bytes[3]];
                let id = u32::from_le_bytes(raw_arr);
                let plugin = resolver.plugin();
                Ok(FieldValueView::LocalizedString(
                    LocalizedStringView::StringId {
                        id,
                        table,
                        source_plugin: plugin.key.clone(),
                        source_revision: plugin.revision,
                        raw_bytes: raw_arr,
                    },
                ))
            } else {
                Ok(FieldValueView::LocalizedString(
                    LocalizedStringView::Inline { raw_bytes },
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
    session: &KeySession,
    resolver: PluginKeyResolver<'_>,
    raw_u32: u32,
    context: RawFormContext,
    record_seq: Option<u64>,
    record_type: FourCc,
    field_path: Option<FieldPath>,
    offset: u64,
) -> Result<FormIdFact, FieldError> {
    let resolution = resolver.resolve_u32(raw_u32, context).map_err(|err| {
        let mut fe = FieldError::new(FieldErrorKind::Key(err)).with_offset(offset);
        fe.record_seq = record_seq;
        fe.record_type = Some(record_type);
        if let Some(path) = field_path {
            fe = fe.with_field(path, offset);
        }
        fe
    })?;
    let session_key = match &resolution {
        RawResolution::Resolved(resolved) => {
            let key = session
                .stable_to_session(&resolved.stable_key)
                .map_err(|err| {
                    let mut fe = FieldError::new(FieldErrorKind::Key(err)).with_offset(offset);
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
) -> FieldError {
    let offset = err.offset;
    FieldError::new(FieldErrorKind::Format(err))
        .with_record(record_seq, record_type)
        .with_field(path, offset)
}
