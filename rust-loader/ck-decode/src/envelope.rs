use ck_format::{
    parse_record_header, ByteSpan, RecordEvent, RecordPayload, FOURCC_TES4, RECORD_HEADER_SIZE,
};
use ck_io::{read_exact_at, ByteSource, CancelToken, MemorySource, SourceIdentity};

use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
use crate::types::{map_source_err, RecordBinding, COMPRESSED_PREFIX_SIZE};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRecordEnvelope {
    binding: RecordBinding,
}

impl VerifiedRecordEnvelope {
    pub fn from_memory_source(
        source: &MemorySource,
        record: &RecordEvent,
    ) -> Result<Self, DecodeError> {
        let binding = validate_record_envelope(source.identity(), source.len(), record)?;
        let raw_hdr = binding
            .header_span
            .slice(0, source.as_slice())
            .map_err(|e| {
                DecodeError::from_format(e).with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                )
            })?;
        verify_header_bytes(raw_hdr, &binding)?;
        if let Some(env) = binding.compressed_envelope {
            let prefix_span = ByteSpan::new(binding.payload_span.offset, COMPRESSED_PREFIX_SIZE);
            let raw_prefix = prefix_span.slice(0, source.as_slice()).map_err(|e| {
                DecodeError::from_format(e).with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                )
            })?;
            verify_prefix_bytes(raw_prefix, env.declared_uncompressed_size, &binding)?;
        }
        Ok(Self { binding })
    }

    pub fn from_source<S: ByteSource + ?Sized>(
        source: &S,
        record: &RecordEvent,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, DecodeError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DecodeError::new(
                DecodeErrorCategory::Cancelled,
                DecodeErrorKind::Cancelled { consumed: 0 },
                record.header_span.offset,
            )
            .with_record_context(
                record.seq,
                record.header.record_type,
                record.header.form_id,
            ));
        }
        source.ensure_open().map_err(|e| {
            DecodeError::from_source(e, record.header_span.offset).with_record_context(
                record.seq,
                record.header.record_type,
                record.header.form_id,
            )
        })?;
        let binding = validate_record_envelope(source.identity(), source.len(), record)?;
        let strong = source.guarantee().is_strong_for_reuse();
        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }
        let mut hdr_buf = [0u8; RECORD_HEADER_SIZE as usize];
        read_exact_at(source, binding.header_span.offset, &mut hdr_buf, cancel)
            .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        verify_header_bytes(&hdr_buf, &binding)?;
        if let Some(env) = binding.compressed_envelope {
            let mut prefix_buf = [0u8; COMPRESSED_PREFIX_SIZE as usize];
            read_exact_at(source, binding.payload_span.offset, &mut prefix_buf, cancel)
                .map_err(|e| map_source_err(e, &binding, binding.payload_span.offset))?;
            verify_prefix_bytes(&prefix_buf, env.declared_uncompressed_size, &binding)?;
        }
        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DecodeError::new(
                DecodeErrorCategory::Cancelled,
                DecodeErrorKind::Cancelled { consumed: 0 },
                binding.header_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }
        Ok(Self { binding })
    }

    pub const fn binding(&self) -> &RecordBinding {
        &self.binding
    }

    pub fn verify_source<S: ByteSource + ?Sized>(&self, source: &S) -> Result<(), DecodeError> {
        self.binding.verify_source_identity(source.identity())?;
        if source.len() != self.binding.source_len {
            return Err(DecodeError::new(
                DecodeErrorCategory::BindingMismatch,
                DecodeErrorKind::SourceLengthMismatch {
                    expected_len: self.binding.source_len,
                    actual_len: source.len(),
                },
                self.binding.header_span.offset,
            )
            .with_record_context(
                self.binding.record_seq,
                self.binding.header.record_type,
                self.binding.header.form_id,
            ));
        }
        Ok(())
    }
}

pub(crate) fn verify_header_bytes(
    raw_header: &[u8],
    binding: &RecordBinding,
) -> Result<(), DecodeError> {
    let actual = parse_record_header(raw_header, binding.header_span.offset).map_err(|e| {
        DecodeError::from_format(e).with_record_context(
            binding.record_seq,
            binding.header.record_type,
            binding.header.form_id,
        )
    })?;
    if actual != binding.header {
        return Err(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::HeaderMismatch {
                expected: binding.header,
                actual,
            },
            binding.header_span.offset,
        )
        .with_record_context(
            binding.record_seq,
            binding.header.record_type,
            binding.header.form_id,
        ));
    }
    Ok(())
}

pub(crate) fn verify_prefix_bytes(
    raw_prefix: &[u8],
    expected_declared: u32,
    binding: &RecordBinding,
) -> Result<(), DecodeError> {
    if raw_prefix.len() < COMPRESSED_PREFIX_SIZE as usize {
        return Err(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::TruncatedCompressedPrefix {
                available: raw_prefix.len() as u64,
            },
            binding.payload_span.offset,
        )
        .with_record_context(
            binding.record_seq,
            binding.header.record_type,
            binding.header.form_id,
        ));
    }
    let actual = u32::from_le_bytes([raw_prefix[0], raw_prefix[1], raw_prefix[2], raw_prefix[3]]);
    if actual != expected_declared {
        return Err(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::PrefixLengthMismatch {
                envelope_declared: expected_declared,
                raw_prefix: actual,
            },
            binding.payload_span.offset,
        )
        .with_record_context(
            binding.record_seq,
            binding.header.record_type,
            binding.header.form_id,
        ));
    }
    Ok(())
}

pub(crate) fn validate_record_envelope(
    source_identity: &SourceIdentity,
    source_len: u64,
    record: &RecordEvent,
) -> Result<RecordBinding, DecodeError> {
    let header_off = record.header_span.offset;
    let ctx = |err: DecodeError| {
        err.with_record_context(record.seq, record.header.record_type, record.header.form_id)
    };

    if source_identity.byte_len() != source_len {
        return Err(ctx(DecodeError::new(
            DecodeErrorCategory::BindingMismatch,
            DecodeErrorKind::SourceLengthMismatch {
                expected_len: source_identity.byte_len(),
                actual_len: source_len,
            },
            header_off,
        )));
    }

    if record.header_span.len != RECORD_HEADER_SIZE {
        return Err(ctx(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::EnvelopeMismatch {
                reason: "record header span length must equal 24 bytes",
            },
            header_off,
        )));
    }

    let header_end = record.header_span.checked_end().ok_or_else(|| {
        ctx(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::OffsetOverflow {
                offset: record.header_span.offset,
                len: record.header_span.len,
            },
            header_off,
        ))
    })?;

    if header_end != record.payload_span.offset {
        return Err(ctx(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::EnvelopeMismatch {
                reason: "payload span must start immediately after record header",
            },
            header_off,
        )));
    }

    if record.payload_span.len != record.header.data_size as u64 {
        return Err(ctx(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::EnvelopeMismatch {
                reason: "payload span length does not match header data_size",
            },
            header_off,
        )));
    }

    let payload_end = record.payload_span.checked_end().ok_or_else(|| {
        ctx(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::OffsetOverflow {
                offset: record.payload_span.offset,
                len: record.payload_span.len,
            },
            record.payload_span.offset,
        ))
    })?;

    if payload_end > source_len {
        return Err(ctx(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::EnvelopeOutOfBounds {
                span_offset: record.payload_span.offset,
                span_len: record.payload_span.len,
                source_len,
            },
            record.payload_span.offset,
        )));
    }

    let compressed_envelope = if record.header.is_compressed() {
        if record.header.record_type == FOURCC_TES4 {
            return Err(ctx(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::CompressedTes4NotAllowed,
                header_off,
            )));
        }
        let env = match record.payload {
            RecordPayload::Compressed(env) => env,
            RecordPayload::Uncompressed { .. } => {
                return Err(ctx(DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::EnvelopeMismatch {
                        reason: "compressed flag set on uncompressed payload variant",
                    },
                    header_off,
                )));
            }
        };
        if record.payload_span.len < COMPRESSED_PREFIX_SIZE {
            return Err(ctx(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::TruncatedCompressedPrefix {
                    available: record.payload_span.len,
                },
                record.payload_span.offset,
            )));
        }
        if record.payload_span.len == COMPRESSED_PREFIX_SIZE {
            return Err(ctx(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::EmptyCompressedStream,
                record.payload_span.offset,
            )));
        }
        let expected_stream_offset = record
            .payload_span
            .offset
            .checked_add(COMPRESSED_PREFIX_SIZE)
            .ok_or_else(|| {
                ctx(DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::OffsetOverflow {
                        offset: record.payload_span.offset,
                        len: COMPRESSED_PREFIX_SIZE,
                    },
                    record.payload_span.offset,
                ))
            })?;
        let expected_stream_len = record.payload_span.len - COMPRESSED_PREFIX_SIZE;
        if env.stream_span.offset != expected_stream_offset
            || env.stream_span.len != expected_stream_len
        {
            return Err(ctx(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::EnvelopeMismatch {
                    reason: "compressed stream span does not match payload span minus prefix",
                },
                env.stream_span.offset,
            )));
        }
        Some(env)
    } else {
        match record.payload {
            RecordPayload::Uncompressed { .. } => None,
            RecordPayload::Compressed(_) => {
                return Err(ctx(DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::EnvelopeMismatch {
                        reason: "compressed payload variant without compressed flag",
                    },
                    header_off,
                )));
            }
        }
    };

    Ok(RecordBinding {
        source_generation: source_identity.generation(),
        source_instance: source_identity.instance_id(),
        source_len,
        record_seq: record.seq,
        parent_group_id: record.parent_group_id,
        depth: record.depth,
        header_span: record.header_span,
        payload_span: record.payload_span,
        header: record.header,
        compressed_envelope,
    })
}
