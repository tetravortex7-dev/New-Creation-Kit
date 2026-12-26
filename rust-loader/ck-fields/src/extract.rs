use ck_decode::{DecodedRecordView, DecodedSubrecordLayout};
use ck_format::{FourCc, Tes4Header, FOURCC_TES4};
use ck_io::CancelToken;
use ck_keys::{PluginKeyResolver, RawFormContext};
use ck_prep::Position;

use crate::binding::{verify_tes4_against_bound_context, BoundPluginContext};
use crate::counts::{RuleCounts, TagCounts};
use crate::decode_field::{decode_field_value, resolve_form_id_u32};
use crate::error::{FieldError, FieldErrorKind};
use crate::schema::{
    FieldRule, OrderConstraint, RecordSchema, SchemaCoverage, SchemaMatch, SchemaRegistry,
};
use crate::types::{
    ExtractLimits, FieldEntryView, FieldPath, FieldPathSegment, GroupFrame, OpaqueBlockReason,
    OpaqueFieldView, RecordBodyView, RecordFactsView, RecordFormIdFact, RemapSafety, SpanSpace,
    SubrecordFraming,
};

pub fn extract_record_view<'a>(
    registry: &SchemaRegistry,
    ctx: BoundPluginContext<'a>,
    view: &'a DecodedRecordView<'a>,
    group_path: &'a [GroupFrame],
) -> Result<RecordFactsView<'a>, FieldError> {
    extract_record_view_with_limits(
        registry,
        ctx,
        view,
        group_path,
        ExtractLimits::default(),
        None,
    )
}

pub fn extract_record_view_with_limits<'a>(
    registry: &SchemaRegistry,
    ctx: BoundPluginContext<'a>,
    view: &'a DecodedRecordView<'a>,
    group_path: &'a [GroupFrame],
    limits: ExtractLimits,
    cancel: Option<&CancelToken>,
) -> Result<RecordFactsView<'a>, FieldError> {
    extract_record_view_inner(registry, ctx, view, group_path, None, None, limits, cancel)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_record_view_inner<'a>(
    registry: &SchemaRegistry,
    ctx: BoundPluginContext<'a>,
    view: &'a DecodedRecordView<'a>,
    group_path: &'a [GroupFrame],
    preparsed_tes4: Option<&'a Tes4Header>,
    position: Option<Position>,
    limits: ExtractLimits,
    cancel: Option<&CancelToken>,
) -> Result<RecordFactsView<'a>, FieldError> {
    let binding = view.binding();
    let header = binding.header;
    let record_seq = binding.record_seq;
    let resolver = ctx.resolver;
    let plugin = resolver.plugin();

    let source_space = SpanSpace::SourceFile {
        source_generation: binding.source_generation,
        source_instance: binding.source_instance,
    };
    let span_space = if binding.is_compressed() {
        SpanSpace::DecodedBody {
            source_generation: binding.source_generation,
            source_instance: binding.source_instance,
            record_seq,
        }
    } else {
        source_space
    };

    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(
            with_opt_pos(FieldError::new(FieldErrorKind::Cancelled), position)
                .with_record(record_seq, header.record_type)
                .with_offset(binding.header_span.offset)
                .with_span_space(source_space),
        );
    }

    if binding
        .verify_source_identity(ctx.source_identity())
        .is_err()
    {
        return Err(with_opt_pos(
            FieldError::new(FieldErrorKind::SourceIdentityMismatch {
                plugin: plugin.key.clone(),
            }),
            position,
        )
        .with_record(record_seq, header.record_type)
        .with_offset(binding.header_span.offset)
        .with_span_space(source_space));
    }

    verify_group_path(
        group_path,
        binding,
        resolver,
        limits.max_group_depth,
        position,
        source_space,
    )?;

    if record_seq == 0 && header.record_type != FOURCC_TES4 {
        return Err(
            with_opt_pos(FieldError::new(FieldErrorKind::MissingTes4Record), position)
                .with_record(record_seq, header.record_type)
                .with_offset(binding.header_span.offset)
                .with_span_space(source_space),
        );
    }
    if record_seq != 0 && header.record_type == FOURCC_TES4 {
        return Err(with_opt_pos(
            FieldError::new(FieldErrorKind::UnexpectedTes4Record { record_seq }),
            position,
        )
        .with_record(record_seq, header.record_type)
        .with_offset(binding.header_span.offset)
        .with_span_space(source_space));
    }

    if header.record_type == FOURCC_TES4 {
        verify_tes4_against_bound_context(ctx, view, preparsed_tes4, position)?;
    }

    let mut has_unresolved_form_id = false;
    let form_id = if header.record_type == FOURCC_TES4 {
        RecordFormIdFact::FileHeader {
            raw: header.form_id,
        }
    } else {
        let form_id_offset = binding.header_span.offset.checked_add(12).ok_or_else(|| {
            with_opt_pos(FieldError::new(FieldErrorKind::OffsetOverflow), position)
                .with_record(record_seq, header.record_type)
                .with_offset(binding.header_span.offset)
                .with_span_space(source_space)
        })?;
        let context = RawFormContext::record_definition(Some(header.record_type), Some(record_seq));
        let fact = resolve_form_id_u32(
            resolver,
            header.form_id,
            context,
            Some(record_seq),
            header.record_type,
            None,
            form_id_offset,
            source_space,
        )
        .map_err(|err| with_opt_pos(err, position))?;
        if fact.resolution.unresolved_status().is_some() {
            has_unresolved_form_id = true;
        }
        RecordFormIdFact::Form(fact)
    };

    let file_localized = ctx.file_localized();

    if view.subrecord_layout() == DecodedSubrecordLayout::Opaque {
        return Ok(opaque_record_view(
            plugin,
            file_localized,
            group_path,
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
                file_localized,
                group_path,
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
                file_localized,
                group_path,
                binding,
                span_space,
                form_id,
                OpaqueBlockReason::UnknownRecordVersion { internal_version },
                view.body(),
            ));
        }
    };

    let extracted = extract_known_subrecords(
        schema,
        resolver,
        view,
        span_space,
        file_localized,
        preparsed_tes4,
        limits,
        cancel,
    )
    .map_err(|err| with_opt_pos(err, position))?;

    has_unresolved_form_id |= extracted.has_unresolved_form_id;

    let remap_safety = if extracted.has_opaque_field {
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::OpaqueFieldPresent)
    } else if schema.coverage == SchemaCoverage::Partial {
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::PartialRecordSchema)
    } else if has_unresolved_form_id {
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnresolvedFormIdPresent)
    } else {
        RemapSafety::SchemaCovered
    };

    Ok(RecordFactsView {
        plugin_key: plugin.key.clone(),
        source_revision: plugin.revision,
        source_slot: plugin.slot,
        file_localized,
        record_seq,
        header_span: binding.header_span,
        payload_span: binding.payload_span,
        is_compressed: binding.is_compressed(),
        span_space,
        header,
        form_id,
        group_path,
        remap_safety,
        body: RecordBodyView::Parsed {
            schema_coverage: schema.coverage,
            entries: extracted.entries,
        },
    })
}

fn verify_group_path(
    group_path: &[GroupFrame],
    binding: &ck_decode::RecordBinding,
    resolver: PluginKeyResolver<'_>,
    max_group_depth: usize,
    position: Option<Position>,
    source_space: SpanSpace,
) -> Result<(), FieldError> {
    let header = binding.header;
    let record_seq = binding.record_seq;
    let attach = |err: FieldError| {
        with_opt_pos(err, position)
            .with_record(record_seq, header.record_type)
            .with_offset(binding.header_span.offset)
            .with_span_space(source_space)
    };

    if group_path.len() > max_group_depth {
        return Err(attach(FieldError::new(
            FieldErrorKind::GroupDepthLimitExceeded {
                depth: group_path.len(),
                limit: max_group_depth,
            },
        )));
    }

    let expected_parent = group_path.last().map(|g| g.group_id);
    let expected_depth = group_path.len() as u32;
    if binding.parent_group_id != expected_parent || binding.depth != expected_depth {
        return Err(attach(FieldError::new(
            FieldErrorKind::GroupNestingMismatch {
                expected_parent,
                actual_parent: binding.parent_group_id,
                expected_depth,
                actual_depth: binding.depth,
            },
        )));
    }

    let plugin_slot = resolver.plugin().slot;
    let session_gen = resolver.session().generation();
    let mut prev_group_id: Option<u64> = None;

    for (idx, frame) in group_path.iter().enumerate() {
        if frame.source_generation != binding.source_generation
            || frame.source_instance != binding.source_instance
        {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame belongs to a different source identity",
                },
            )));
        }
        if frame.source_slot != plugin_slot {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame belongs to a different plugin slot or session",
                },
            )));
        }
        if frame.depth != idx as u32 || frame.parent_group_id != prev_group_id {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group path chain depth or parent_group_id is inconsistent",
                },
            )));
        }
        if let Some(pf) = &frame.parent_form_id {
            if pf.source_slot != plugin_slot {
                return Err(attach(FieldError::new(
                    FieldErrorKind::GroupContextMismatch {
                        reason: "group parent_form_id belongs to a different plugin slot",
                    },
                )));
            }
            if let Some(sk) = pf.session_key {
                if sk.generation() != session_gen {
                    return Err(attach(FieldError::new(
                        FieldErrorKind::GroupContextMismatch {
                            reason: "group parent_form_id belongs to a different session",
                        },
                    )));
                }
            }
        }
        prev_group_id = Some(frame.group_id);
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn opaque_record_view<'a>(
    plugin: &ck_keys::PluginNamespace,
    file_localized: bool,
    group_path: &'a [GroupFrame],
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
        file_localized,
        record_seq: binding.record_seq,
        header_span: binding.header_span,
        payload_span: binding.payload_span,
        is_compressed: binding.is_compressed(),
        span_space,
        header: binding.header,
        form_id,
        group_path,
        remap_safety: RemapSafety::OpaqueBlocked(reason),
        body: RecordBodyView::OpaqueRecord { reason, raw_body },
    }
}

struct ExtractedSubrecords<'a> {
    entries: Vec<FieldEntryView<'a>>,
    has_opaque_field: bool,
    has_unresolved_form_id: bool,
}

#[allow(clippy::too_many_arguments)]
fn extract_known_subrecords<'a>(
    schema: &RecordSchema,
    resolver: PluginKeyResolver<'_>,
    view: &'a DecodedRecordView<'a>,
    span_space: SpanSpace,
    file_localized: bool,
    preparsed_tes4: Option<&'a Tes4Header>,
    limits: ExtractLimits,
    cancel: Option<&CancelToken>,
) -> Result<ExtractedSubrecords<'a>, FieldError> {
    let header = view.header();
    let record_seq = view.record_seq();
    let base_offset = view.subrecord_base_offset();
    let body = view.body();

    let mut entries = Vec::new();
    if let DecodedSubrecordLayout::Subrecords { count } = view.subrecord_layout() {
        if count > limits.max_fields_per_record {
            return Err(FieldError::new(FieldErrorKind::FieldCountLimitExceeded {
                count,
                limit: limits.max_fields_per_record,
            })
            .with_record(record_seq, header.record_type)
            .with_offset(base_offset)
            .with_span_space(span_space));
        }
        entries.try_reserve_exact(count).map_err(|_| {
            FieldError::new(FieldErrorKind::AllocationFailed { requested: count })
                .with_record(record_seq, header.record_type)
                .with_offset(base_offset)
                .with_span_space(span_space)
        })?;
    }

    let mut root_tag_counts = TagCounts::new();
    let mut child_tag_counts = TagCounts::new();
    let mut root_rule_counts = RuleCounts::new(schema.rules.len()).map_err(|err| {
        err.with_record(record_seq, header.record_type)
            .with_offset(base_offset)
            .with_span_space(span_space)
    })?;
    let mut child_rule_counts = RuleCounts::new(schema.rules.len()).map_err(|err| {
        err.with_record(record_seq, header.record_type)
            .with_offset(base_offset)
            .with_span_space(span_space)
    })?;
    let mut active_parent: Option<FieldPathSegment> = None;
    let mut prev_tag: Option<FourCc> = None;
    let mut subrecord_ordinal: usize = 0;
    let mut form_ref_count: usize = 0;
    let mut has_opaque_field = false;
    let mut has_unresolved_form_id = false;

    for sub_res in view.subrecords() {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(FieldError::new(FieldErrorKind::Cancelled)
                .with_record(record_seq, header.record_type)
                .with_offset(base_offset)
                .with_span_space(span_space));
        }

        let sub = sub_res.map_err(|err| {
            let off = err.offset;
            FieldError::new(FieldErrorKind::Format(err))
                .with_record(record_seq, header.record_type)
                .with_offset(off)
                .with_span_space(span_space)
        })?;

        if entries.len() >= limits.max_fields_per_record {
            return Err(FieldError::new(FieldErrorKind::FieldCountLimitExceeded {
                count: entries.len().saturating_add(1),
                limit: limits.max_fields_per_record,
            })
            .with_record(record_seq, header.record_type)
            .with_offset(sub.header_span.offset)
            .with_span_space(span_space));
        }
        entries.try_reserve(1).map_err(|_| {
            FieldError::new(FieldErrorKind::AllocationFailed {
                requested: entries.len().saturating_add(1),
            })
            .with_record(record_seq, header.record_type)
            .with_offset(sub.header_span.offset)
            .with_span_space(span_space)
        })?;

        let framing = SubrecordFraming::from_view(sub, span_space);
        let raw_bytes = sub.data_span.slice(base_offset, body).map_err(|err| {
            let off = err.offset;
            FieldError::new(FieldErrorKind::Format(err))
                .with_record(record_seq, header.record_type)
                .with_offset(off)
                .with_span_space(span_space)
        })?;

        let matched_child = active_parent.and_then(|parent| {
            schema
                .find_child_rule(parent.tag, sub.tag)
                .map(|m| (parent, m))
        });

        if let Some((parent, (rule_idx, rule))) = matched_child {
            let occ = child_tag_counts.next_occurrence(sub.tag).map_err(|err| {
                err.with_record(record_seq, header.record_type)
                    .with_offset(framing.header_span.offset)
                    .with_span_space(span_space)
            })?;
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
                span_space,
            )?;
            child_rule_counts.as_mut_slice()[rule_idx] += 1;
            let (value, unresolved) = decode_field_value(
                rule,
                framing,
                raw_bytes,
                path,
                resolver,
                record_seq,
                header.record_type,
                file_localized,
                preparsed_tes4,
                limits,
                &mut form_ref_count,
                cancel,
            )?;
            has_unresolved_form_id |= unresolved;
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
                    span_space,
                )?;
                child_tag_counts.clear();
                child_rule_counts.reset();
            }

            let occ = root_tag_counts.next_occurrence(sub.tag).map_err(|err| {
                err.with_record(record_seq, header.record_type)
                    .with_offset(framing.header_span.offset)
                    .with_span_space(span_space)
            })?;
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
                    span_space,
                )?;
                root_rule_counts.as_mut_slice()[rule_idx] += 1;
                let (value, unresolved) = decode_field_value(
                    rule,
                    framing,
                    raw_bytes,
                    path,
                    resolver,
                    record_seq,
                    header.record_type,
                    file_localized,
                    preparsed_tes4,
                    limits,
                    &mut form_ref_count,
                    cancel,
                )?;
                has_unresolved_form_id |= unresolved;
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
                .with_field(path, framing.header_span.offset)
                .with_span_space(span_space));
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
            span_space,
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
                    .with_offset(end_offset)
                    .with_span_space(span_space),
            );
        }
    }

    Ok(ExtractedSubrecords {
        entries,
        has_opaque_field,
        has_unresolved_form_id,
    })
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
    span_space: SpanSpace,
) -> Result<(), FieldError> {
    match rule.order {
        OrderConstraint::Any => {}
        OrderConstraint::MustBeFirst => {
            if subrecord_ordinal != 0 {
                return Err(FieldError::new(FieldErrorKind::FieldOrderViolation {
                    reason: "field must be the first subrecord",
                })
                .with_record(record_seq, record_type)
                .with_field(path, offset)
                .with_span_space(span_space));
            }
        }
        OrderConstraint::ImmediatelyAfter(expected_prev) => {
            if prev_tag != Some(expected_prev) {
                return Err(FieldError::new(FieldErrorKind::FieldOrderViolation {
                    reason: "field must immediately follow required predecessor",
                })
                .with_record(record_seq, record_type)
                .with_field(path, offset)
                .with_span_space(span_space));
            }
        }
    }

    if let Some(max_occurrences) = rule.cardinality.max_occurrences() {
        if seen_count >= max_occurrences {
            return Err(FieldError::new(FieldErrorKind::DuplicateFieldNotAllowed {
                max_occurrences,
            })
            .with_record(record_seq, record_type)
            .with_field(path, offset)
            .with_span_space(span_space));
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
    span_space: SpanSpace,
) -> Result<(), FieldError> {
    for (rule_idx, rule) in schema.child_rules(parent.tag) {
        if rule.cardinality.is_required() && child_rule_counts[rule_idx] == 0 {
            let missing_path =
                FieldPath::from_parent_and_leaf(parent, FieldPathSegment::new(rule.tag, 0));
            return Err(
                FieldError::new(FieldErrorKind::MissingRequiredField { tag: rule.tag })
                    .with_record(record_seq, record_type)
                    .with_field(missing_path, offset)
                    .with_span_space(span_space),
            );
        }
    }
    Ok(())
}

fn with_opt_pos(mut err: FieldError, pos: Option<Position>) -> FieldError {
    if err.position.is_none() {
        err.position = pos;
    }
    err
}
