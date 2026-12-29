use super::*;

#[allow(clippy::too_many_arguments)]
pub fn inspect_typed_record_from_memory_source(
    source: &MemorySource,
    record_seq: u64,
    parent_group_id: Option<u64>,
    depth: u32,
    header_span: ByteSpan,
    payload_span: ByteSpan,
    header: RecordHeader,
    limits: TypedInspectLimits,
) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    inspect_typed_record_in_plugin(
        source,
        record_seq,
        parent_group_id,
        depth,
        header_span,
        payload_span,
        header,
        false,
        limits,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn inspect_typed_record_in_plugin(
    source: &MemorySource,
    record_seq: u64,
    parent_group_id: Option<u64>,
    depth: u32,
    header_span: ByteSpan,
    payload_span: ByteSpan,
    header: RecordHeader,
    localized: bool,
    limits: TypedInspectLimits,
) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    check_supported_header(header)?;

    let payload = if header.is_compressed() {
        if payload_span.len < COMPRESSED_PREFIX_SIZE {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::DecodeFailed {
                    offset: payload_span.offset,
                },
                format!(
                    "compressed payload shorter than 4-byte prefix ({} bytes)",
                    payload_span.len
                ),
            ));
        }
        let prefix_span = ByteSpan::new(payload_span.offset, COMPRESSED_PREFIX_SIZE);
        let prefix = prefix_span.slice(0, source.as_slice()).map_err(|err| {
            TypedInspectError::new(
                TypedInspectErrorKind::DecodeFailed { offset: err.offset },
                format!("compressed prefix out of bounds: {err}"),
            )
        })?;
        let declared_uncompressed_size =
            u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]);
        let stream_offset = payload_span
            .offset
            .checked_add(COMPRESSED_PREFIX_SIZE)
            .ok_or_else(|| {
                TypedInspectError::new(
                    TypedInspectErrorKind::DecodeFailed {
                        offset: payload_span.offset,
                    },
                    "compressed stream offset overflow",
                )
            })?;
        let stream_span = ByteSpan::new(stream_offset, payload_span.len - COMPRESSED_PREFIX_SIZE);
        RecordPayload::Compressed(CompressedEnvelope {
            declared_uncompressed_size,
            stream_span,
        })
    } else {
        RecordPayload::Uncompressed {
            layout: UncompressedLayout::Unchecked,
        }
    };

    let event = RecordEvent {
        seq: record_seq,
        parent_group_id,
        depth,
        header_span,
        payload_span,
        header,
        payload,
        semantics: RecordSemantics::UnknownSchema,
        tes4: None,
    };

    let envelope =
        VerifiedRecordEnvelope::from_memory_source(source, &event).map_err(map_decode_error)?;
    let decode_limits = DecodeLimits {
        max_single_record_bytes: limits.max_body_bytes,
        max_decoder_buffer_bytes: limits.max_body_bytes,
        max_compressed_stream_bytes: limits.max_body_bytes,
        stream_chunk_bytes: DEFAULT_STREAM_CHUNK_BYTES,
        subrecord_policy: SubrecordPolicy::Deferred,
        retain_streamed_compressed_original: false,
    };
    let mut decoder = RecordDecoder::new(decode_limits).map_err(map_decode_error)?;
    let decoded = decoder
        .decode_from_memory_source(source, &envelope, None)
        .map_err(map_decode_error)?;
    inspect_view(&decoded, localized, limits)
}
