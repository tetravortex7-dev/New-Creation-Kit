use ck_decode::RecordBinding;
use ck_format::{GroupLabelKind, FOURCC_GRUP, GROUP_HEADER_SIZE};
use ck_keys::{PluginKeyResolver, RawFormContext};
use ck_prep::Position;

use crate::decode_field::resolve_form_id_u32;
use crate::error::{FieldError, FieldErrorKind};
use crate::types::{GroupFrame, SpanSpace};

pub(crate) fn verify_group_path(
    group_path: &[GroupFrame],
    binding: &RecordBinding,
    resolver: PluginKeyResolver<'_>,
    max_group_depth: usize,
    position: Option<Position>,
    source_space: SpanSpace,
) -> Result<(), FieldError> {
    let header = binding.header;
    let record_seq = binding.record_seq;
    let attach = |mut err: FieldError| {
        if err.position.is_none() {
            err.position = position;
        }
        err.with_record(record_seq, header.record_type)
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
    let mut prev_group_id: Option<u64> = None;
    let mut prev_bounds: Option<(u64, u64)> = None;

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
        if frame.header_span.len != GROUP_HEADER_SIZE
            || u64::from(frame.header.size) < GROUP_HEADER_SIZE
            || frame.total_span.offset != frame.header_span.offset
            || frame.total_span.len != u64::from(frame.header.size)
        {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame header_span, total_span, or header.size is inconsistent",
                },
            )));
        }
        let body_start = frame
            .header_span
            .checked_end()
            .ok_or_else(|| attach(FieldError::new(FieldErrorKind::OffsetOverflow)))?;
        let frame_end = frame
            .total_span
            .checked_end()
            .ok_or_else(|| attach(FieldError::new(FieldErrorKind::OffsetOverflow)))?;
        if frame_end > binding.source_len {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame total_span exceeds source length",
                },
            )));
        }
        if let Some((outer_body_start, outer_end)) = prev_bounds {
            if frame.total_span.offset < outer_body_start || frame_end > outer_end {
                return Err(attach(FieldError::new(
                    FieldErrorKind::GroupContextMismatch {
                        reason: "nested group frame lies outside parent group span",
                    },
                )));
            }
        }
        let expected_label = frame.header.typed_label();
        if frame.label_kind != expected_label {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame label_kind contradicts header.typed_label()",
                },
            )));
        }
        match expected_label {
            GroupLabelKind::ParentFormId(raw_parent) => {
                let Some(pf) = &frame.parent_form_id else {
                    return Err(attach(FieldError::new(
                        FieldErrorKind::GroupContextMismatch {
                            reason: "parent group frame is missing required parent_form_id",
                        },
                    )));
                };
                let label_offset = frame
                    .header_span
                    .offset
                    .checked_add(8)
                    .ok_or_else(|| attach(FieldError::new(FieldErrorKind::OffsetOverflow)))?;
                let raw_ctx = RawFormContext::field_reference(
                    Some(FOURCC_GRUP),
                    None,
                    None,
                    Some(label_offset),
                );
                let expected_fact = resolve_form_id_u32(
                    resolver,
                    raw_parent,
                    raw_ctx,
                    None,
                    FOURCC_GRUP,
                    None,
                    label_offset,
                    source_space,
                )
                .map_err(|mut err| {
                    if err.position.is_none() {
                        err.position = position;
                    }
                    err
                })?;
                if pf != &expected_fact {
                    return Err(attach(FieldError::new(
                        FieldErrorKind::GroupContextMismatch {
                            reason: "group parent_form_id does not match header label or context",
                        },
                    )));
                }
            }
            _ => {
                if frame.parent_form_id.is_some() {
                    return Err(attach(FieldError::new(
                        FieldErrorKind::GroupContextMismatch {
                            reason: "non-parent group frame must not carry parent_form_id",
                        },
                    )));
                }
            }
        }
        prev_group_id = Some(frame.group_id);
        prev_bounds = Some((body_start, frame_end));
    }

    if let Some((inner_body_start, inner_end)) = prev_bounds {
        let total_rec = binding
            .total_record_span()
            .map_err(|_| attach(FieldError::new(FieldErrorKind::OffsetOverflow)))?;
        let rec_end = total_rec
            .checked_end()
            .ok_or_else(|| attach(FieldError::new(FieldErrorKind::OffsetOverflow)))?;
        if binding.header_span.offset < inner_body_start || rec_end > inner_end {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "record span lies outside innermost group span",
                },
            )));
        }
    }

    Ok(())
}
