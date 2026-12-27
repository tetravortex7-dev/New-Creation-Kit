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
    let mut prev_frame: Option<&GroupFrame> = None;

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
        verify_group_bounds(frame, prev_frame, binding.source_len).map_err(&attach)?;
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
        prev_frame = Some(frame);
    }

    if let Some(frame) = prev_frame {
        verify_record_in_group(frame, binding).map_err(attach)?;
    }

    Ok(())
}

pub(crate) fn verify_group_bounds(
    frame: &GroupFrame,
    parent: Option<&GroupFrame>,
    source_len: u64,
) -> Result<(), FieldError> {
    let mismatch = |reason| FieldError::new(FieldErrorKind::GroupContextMismatch { reason });
    if frame.header_span.len != GROUP_HEADER_SIZE
        || u64::from(frame.header.size) < GROUP_HEADER_SIZE
        || frame.total_span.offset != frame.header_span.offset
        || frame.total_span.len != u64::from(frame.header.size)
    {
        return Err(mismatch(
            "group frame header_span, total_span, or header.size is inconsistent",
        ));
    }
    let end = frame
        .total_span
        .checked_end()
        .ok_or_else(|| FieldError::new(FieldErrorKind::OffsetOverflow))?;
    frame
        .header_span
        .checked_end()
        .ok_or_else(|| FieldError::new(FieldErrorKind::OffsetOverflow))?;
    if end > source_len {
        return Err(mismatch("group frame total_span exceeds source length"));
    }
    if let Some(parent) = parent {
        let body_start = parent
            .header_span
            .checked_end()
            .ok_or_else(|| FieldError::new(FieldErrorKind::OffsetOverflow))?;
        let parent_end = parent
            .total_span
            .checked_end()
            .ok_or_else(|| FieldError::new(FieldErrorKind::OffsetOverflow))?;
        if frame.total_span.offset < body_start || end > parent_end {
            return Err(mismatch(
                "nested group frame lies outside parent group span",
            ));
        }
    }
    Ok(())
}

pub(crate) fn verify_stream_group_path(
    path: &[GroupFrame],
    binding: &RecordBinding,
    resolver: PluginKeyResolver<'_>,
    position: Option<Position>,
    source_space: SpanSpace,
) -> Result<(), FieldError> {
    let attach = |mut err: FieldError| {
        err.position = position;
        err.with_record(binding.record_seq, binding.header.record_type)
            .with_offset(binding.header_span.offset)
            .with_span_space(source_space)
    };
    let parent = path.last();
    let expected_parent = parent.map(|frame| frame.group_id);
    let expected_depth = path.len() as u32;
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
    if let Some(frame) = parent {
        if frame.source_generation != binding.source_generation
            || frame.source_instance != binding.source_instance
        {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame belongs to a different source identity",
                },
            )));
        }
        if frame.source_slot != resolver.plugin().slot {
            return Err(attach(FieldError::new(
                FieldErrorKind::GroupContextMismatch {
                    reason: "group frame belongs to a different plugin slot or session",
                },
            )));
        }
        verify_record_in_group(frame, binding).map_err(attach)?;
    }
    Ok(())
}

fn verify_record_in_group(frame: &GroupFrame, binding: &RecordBinding) -> Result<(), FieldError> {
    let overflow = || FieldError::new(FieldErrorKind::OffsetOverflow);
    let body_start = frame.header_span.checked_end().ok_or_else(overflow)?;
    let frame_end = frame.total_span.checked_end().ok_or_else(overflow)?;
    let total_rec = binding.total_record_span().map_err(|_| overflow())?;
    let rec_end = total_rec.checked_end().ok_or_else(overflow)?;
    if binding.header_span.offset < body_start || rec_end > frame_end {
        return Err(FieldError::new(FieldErrorKind::GroupContextMismatch {
            reason: "record span lies outside innermost group span",
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_format::{ByteSpan, FourCc, GroupHeader};
    use ck_io::{SourceGeneration, SourceInstanceId};
    use ck_keys::{FormNamespaceClass, SessionGeneration, SessionPluginSlot};

    fn frame(offset: u64, len: u32) -> GroupFrame {
        let header = GroupHeader {
            size: len,
            label: *b"CELL",
            group_type_raw: 0,
            tail: [0; 8],
        };
        GroupFrame {
            group_id: 0,
            parent_group_id: None,
            depth: 0,
            header_span: ByteSpan::new(offset, 24),
            total_span: ByteSpan::new(offset, u64::from(len)),
            header,
            label_kind: GroupLabelKind::RecordType(FourCc(*b"CELL")),
            parent_form_id: None,
            source_generation: SourceGeneration::new(1),
            source_instance: SourceInstanceId::allocate(),
            source_slot: SessionPluginSlot::new(
                SessionGeneration::new(1),
                FormNamespaceClass::Regular,
                0,
            ),
        }
    }

    #[test]
    fn opening_group_proves_bounds_once_including_empty_child() {
        let root = frame(20, 120);
        assert!(verify_group_bounds(&root, None, 140).is_ok());
        assert!(verify_group_bounds(&frame(44, 96), Some(&root), 140).is_ok());
        assert!(verify_group_bounds(&frame(116, 24), Some(&root), 140).is_ok());
        for bad in [frame(43, 24), frame(117, 24), frame(44, 23)] {
            assert!(matches!(
                verify_group_bounds(&bad, Some(&root), 141)
                    .unwrap_err()
                    .kind,
                FieldErrorKind::GroupContextMismatch { .. }
            ));
        }
        assert!(verify_group_bounds(&root, None, 139).is_err());
        assert!(matches!(
            verify_group_bounds(&frame(u64::MAX - 20, 24), None, u64::MAX)
                .unwrap_err()
                .kind,
            FieldErrorKind::OffsetOverflow
        ));
        let mut inconsistent = frame(44, 24);
        inconsistent.total_span.len = 25;
        assert!(verify_group_bounds(&inconsistent, Some(&root), 140).is_err());
    }
}
