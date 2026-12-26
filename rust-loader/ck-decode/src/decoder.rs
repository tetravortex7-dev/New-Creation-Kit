use ck_format::{validate_subrecords, CompressedEnvelope, RecordEvent, SubrecordPolicy};
use ck_io::{
    read_exact_at, ByteSource, CancelToken, ReadWindow, SourceIdentity, WindowBudgetTracker,
};

use crate::buffer::BoundedOutputBuffer;
use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
use crate::types::{
    map_source_err, validate_record_envelope, DecodeLimits, DecodedPayloadKind, DecodedRecordView,
    DecodedSubrecordLayout, OriginalPayload, RecordBinding, RecordDecodeStats,
    VerifiedRecordEnvelope, COMPRESSED_PREFIX_SIZE,
};
use crate::zlib::ZlibSingleStreamDecoder;

#[derive(Debug)]
pub struct RecordDecoder {
    limits: DecodeLimits,
    zlib: ZlibSingleStreamDecoder,
    output: BoundedOutputBuffer,
}

impl RecordDecoder {
    pub fn new(limits: DecodeLimits) -> Result<Self, DecodeError> {
        limits.validate()?;
        Ok(Self {
            limits,
            zlib: ZlibSingleStreamDecoder::new(),
            output: BoundedOutputBuffer::new(None),
        })
    }

    pub fn with_budget_tracker(
        limits: DecodeLimits,
        tracker: WindowBudgetTracker,
    ) -> Result<Self, DecodeError> {
        limits.validate()?;
        Ok(Self {
            limits,
            zlib: ZlibSingleStreamDecoder::new(),
            output: BoundedOutputBuffer::new(Some(tracker)),
        })
    }

    pub const fn limits(&self) -> DecodeLimits {
        self.limits
    }

    pub fn output_capacity(&self) -> usize {
        self.output.capacity()
    }

    pub fn leased_bytes(&self) -> u64 {
        self.output.leased_bytes()
    }

    pub fn release_output_buffer(&mut self) {
        self.output.release();
    }

    pub fn decode_from_slice<'a>(
        &'a mut self,
        source_identity: &SourceIdentity,
        source_bytes: &'a [u8],
        record: &RecordEvent,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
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

        let binding = validate_record_envelope(source_identity, record)?;
        let actual_len = source_bytes.len() as u64;
        if actual_len != binding.source_len {
            return Err(DecodeError::new(
                DecodeErrorCategory::BindingMismatch,
                DecodeErrorKind::SourceLengthMismatch {
                    expected_len: binding.source_len,
                    actual_len,
                },
                binding.header_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        let raw_payload = binding.payload_span.slice(0, source_bytes).map_err(|err| {
            DecodeError::from_format(err).with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            )
        })?;

        self.decode_raw_payload_slice(binding, raw_payload, cancel)
    }

    pub fn decode_from_source<'a, S: ByteSource + ?Sized>(
        &'a mut self,
        source: &S,
        window: &'a mut ReadWindow,
        envelope: &VerifiedRecordEnvelope,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        let binding = *envelope.binding();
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

        envelope.verify_source(source)?;
        source
            .ensure_open()
            .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;

        let strong = source.guarantee().is_strong_for_reuse();
        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }

        let payload_len = binding.payload_span.len;
        let result = if let Some(env) = binding.compressed_envelope {
            if payload_len <= window.capacity() as u64 {
                let raw_payload = window
                    .load_exact(source, binding.payload_span.offset, payload_len, cancel)
                    .map_err(|e| map_source_err(e, &binding, binding.payload_span.offset))?;
                self.decode_compressed_slice(binding, env, raw_payload, cancel)
            } else {
                self.decode_compressed_streamed(source, binding, env, cancel)
            }
        } else {
            self.check_uncompressed_limit(&binding)?;
            if payload_len == 0 {
                self.build_zero_copy_uncompressed(binding, &[])
            } else if payload_len <= window.capacity() as u64 {
                let slice = window
                    .load_exact(source, binding.payload_span.offset, payload_len, cancel)
                    .map_err(|e| map_source_err(e, &binding, binding.payload_span.offset))?;
                self.build_zero_copy_uncompressed(binding, slice)
            } else {
                self.decode_uncompressed_buffered(source, binding, cancel)
            }
        };

        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }

        result
    }

    pub fn decode_from_walk_event<'a, S: ByteSource + ?Sized>(
        &'a mut self,
        source: &S,
        win_start: u64,
        win: &'a [u8],
        record: &RecordEvent,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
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

        let binding = validate_record_envelope(source.identity(), record)?;
        if source.len() != binding.source_len {
            return Err(DecodeError::new(
                DecodeErrorCategory::BindingMismatch,
                DecodeErrorKind::SourceLengthMismatch {
                    expected_len: binding.source_len,
                    actual_len: source.len(),
                },
                binding.header_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        let strong = source.guarantee().is_strong_for_reuse();
        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }

        let result = if let Ok(raw_payload) = binding.payload_span.slice(win_start, win) {
            if strong || binding.payload_span.len == 0 {
                self.decode_raw_payload_slice(binding, raw_payload, cancel)
            } else {
                self.decode_from_source_without_window(source, binding, cancel)
            }
        } else {
            self.decode_from_source_without_window(source, binding, cancel)
        };

        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }

        result
    }

    fn decode_from_source_without_window<'a, S: ByteSource + ?Sized>(
        &'a mut self,
        source: &S,
        binding: RecordBinding,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        if let Some(env) = binding.compressed_envelope {
            self.decode_compressed_streamed(source, binding, env, cancel)
        } else {
            self.check_uncompressed_limit(&binding)?;
            if binding.payload_span.len == 0 {
                self.build_zero_copy_uncompressed(binding, &[])
            } else {
                self.decode_uncompressed_buffered(source, binding, cancel)
            }
        }
    }

    fn decode_raw_payload_slice<'a>(
        &'a mut self,
        binding: RecordBinding,
        raw_payload: &'a [u8],
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        if let Some(env) = binding.compressed_envelope {
            self.decode_compressed_slice(binding, env, raw_payload, cancel)
        } else {
            self.check_uncompressed_limit(&binding)?;
            self.build_zero_copy_uncompressed(binding, raw_payload)
        }
    }

    fn build_zero_copy_uncompressed<'a>(
        &self,
        binding: RecordBinding,
        slice: &'a [u8],
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        let layout = validate_decoded_subrecords(
            slice,
            binding.payload_span.offset,
            self.limits.subrecord_policy,
            &binding,
        )?;
        let stats = RecordDecodeStats {
            consumed_stream_bytes: 0,
            produced_body_bytes: slice.len() as u64,
            used_zero_copy: true,
            decoder_output_capacity: self.output.capacity(),
        };
        Ok(DecodedRecordView::new(
            binding,
            DecodedPayloadKind::UncompressedBorrowed,
            layout,
            slice,
            OriginalPayload::Uncompressed {
                payload_span: binding.payload_span,
                bytes: Some(slice),
            },
            stats,
        ))
    }

    fn decode_uncompressed_buffered<'a, S: ByteSource + ?Sized>(
        &'a mut self,
        source: &S,
        binding: RecordBinding,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        let len_u64 = binding.payload_span.len;
        let cap_limit = self.effective_buffer_cap();
        self.output
            .prepare(len_u64, cap_limit, binding.payload_span.offset, &binding)?;
        let len_usize = len_u64 as usize;
        if let Err(err) = read_exact_at(
            source,
            binding.payload_span.offset,
            self.output.as_mut_slice(len_usize),
            cancel,
        ) {
            self.output.clear();
            return Err(map_source_err(err, &binding, binding.payload_span.offset));
        }

        let body = self.output.as_slice(len_usize);
        let layout = validate_decoded_subrecords(
            body,
            binding.payload_span.offset,
            self.limits.subrecord_policy,
            &binding,
        )?;
        let stats = RecordDecodeStats {
            consumed_stream_bytes: 0,
            produced_body_bytes: len_u64,
            used_zero_copy: false,
            decoder_output_capacity: self.output.capacity(),
        };
        Ok(DecodedRecordView::new(
            binding,
            DecodedPayloadKind::UncompressedBuffered,
            layout,
            body,
            OriginalPayload::Uncompressed {
                payload_span: binding.payload_span,
                bytes: None,
            },
            stats,
        ))
    }

    fn decode_compressed_slice<'a>(
        &'a mut self,
        binding: RecordBinding,
        env: CompressedEnvelope,
        raw_payload: &'a [u8],
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        if raw_payload.len() < COMPRESSED_PREFIX_SIZE as usize {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::TruncatedCompressedPrefix {
                    available: raw_payload.len() as u64,
                },
                binding.payload_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        let raw_prefix = u32::from_le_bytes([
            raw_payload[0],
            raw_payload[1],
            raw_payload[2],
            raw_payload[3],
        ]);
        if raw_prefix != env.declared_uncompressed_size {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::PrefixLengthMismatch {
                    envelope_declared: env.declared_uncompressed_size,
                    raw_prefix,
                },
                binding.payload_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        let stream = &raw_payload[COMPRESSED_PREFIX_SIZE as usize..];
        let stream_len = stream.len() as u64;
        self.check_compressed_limits(&binding, env, stream_len)?;

        let expected_u64 = env.declared_uncompressed_size as u64;
        let cap_limit = self.effective_buffer_cap();
        self.output
            .prepare(expected_u64, cap_limit, env.stream_span.offset, &binding)?;
        let expected_usize = expected_u64 as usize;

        let outcome = match self.zlib.inflate_slice(
            stream,
            self.output.as_mut_slice(expected_usize),
            env.stream_span.offset,
            cancel,
        ) {
            Ok(outcome) => outcome,
            Err(err) => {
                self.output.clear();
                return Err(err.with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                ));
            }
        };

        let body = self.output.as_slice(outcome.produced);
        let layout = validate_decoded_subrecords(body, 0, self.limits.subrecord_policy, &binding)?;
        let stats = RecordDecodeStats {
            consumed_stream_bytes: outcome.consumed,
            produced_body_bytes: outcome.produced as u64,
            used_zero_copy: false,
            decoder_output_capacity: self.output.capacity(),
        };
        Ok(DecodedRecordView::new(
            binding,
            DecodedPayloadKind::Decompressed,
            layout,
            body,
            OriginalPayload::Compressed {
                payload_span: binding.payload_span,
                declared_uncompressed_size: env.declared_uncompressed_size,
                stream_span: env.stream_span,
                raw_payload: Some(raw_payload),
            },
            stats,
        ))
    }

    fn decode_compressed_streamed<'a, S: ByteSource + ?Sized>(
        &'a mut self,
        source: &S,
        binding: RecordBinding,
        env: CompressedEnvelope,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        let mut prefix_bytes = [0u8; 4];
        read_exact_at(
            source,
            binding.payload_span.offset,
            &mut prefix_bytes,
            cancel,
        )
        .map_err(|e| map_source_err(e, &binding, binding.payload_span.offset))?;

        let raw_prefix = u32::from_le_bytes(prefix_bytes);
        if raw_prefix != env.declared_uncompressed_size {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::PrefixLengthMismatch {
                    envelope_declared: env.declared_uncompressed_size,
                    raw_prefix,
                },
                binding.payload_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        let stream_len = env.stream_span.len;
        self.check_compressed_limits(&binding, env, stream_len)?;

        let expected_u64 = env.declared_uncompressed_size as u64;
        let cap_limit = self.effective_buffer_cap();
        self.output
            .prepare(expected_u64, cap_limit, env.stream_span.offset, &binding)?;
        let expected_usize = expected_u64 as usize;

        let stream_offset = env.stream_span.offset;
        let max_chunk = self.limits.stream_chunk_bytes;
        let outcome = match self.zlib.inflate_chunked(
            stream_len,
            self.output.as_mut_slice(expected_usize),
            stream_offset,
            max_chunk,
            cancel,
            |rel_off, req_len, dst| {
                let abs_off = stream_offset.checked_add(rel_off).ok_or_else(|| {
                    DecodeError::new(
                        DecodeErrorCategory::Malformed,
                        DecodeErrorKind::OffsetOverflow {
                            offset: stream_offset,
                            len: rel_off,
                        },
                        stream_offset,
                    )
                })?;
                let req_usize = usize::try_from(req_len).map_err(|_| {
                    DecodeError::new(
                        DecodeErrorCategory::LimitExceeded,
                        DecodeErrorKind::SizeConversionOverflow { value: req_len },
                        abs_off,
                    )
                })?;
                read_exact_at(source, abs_off, &mut dst[..req_usize], cancel)
                    .map_err(|e| map_source_err(e, &binding, abs_off))?;
                Ok(req_usize)
            },
        ) {
            Ok(outcome) => outcome,
            Err(err) => {
                self.output.clear();
                return Err(err.with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                ));
            }
        };

        let body = self.output.as_slice(outcome.produced);
        let layout = validate_decoded_subrecords(body, 0, self.limits.subrecord_policy, &binding)?;
        let stats = RecordDecodeStats {
            consumed_stream_bytes: outcome.consumed,
            produced_body_bytes: outcome.produced as u64,
            used_zero_copy: false,
            decoder_output_capacity: self.output.capacity(),
        };
        Ok(DecodedRecordView::new(
            binding,
            DecodedPayloadKind::Decompressed,
            layout,
            body,
            OriginalPayload::Compressed {
                payload_span: binding.payload_span,
                declared_uncompressed_size: env.declared_uncompressed_size,
                stream_span: env.stream_span,
                raw_payload: None,
            },
            stats,
        ))
    }

    const fn effective_buffer_cap(&self) -> u64 {
        if self.limits.max_single_record_bytes < self.limits.max_decoder_buffer_bytes {
            self.limits.max_single_record_bytes
        } else {
            self.limits.max_decoder_buffer_bytes
        }
    }

    fn check_uncompressed_limit(&self, binding: &RecordBinding) -> Result<(), DecodeError> {
        let len = binding.payload_span.len;
        if len > self.limits.max_single_record_bytes {
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::OutputBudgetExceeded {
                    requested: len,
                    limit: self.limits.max_single_record_bytes,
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

    fn check_compressed_limits(
        &self,
        binding: &RecordBinding,
        env: CompressedEnvelope,
        stream_len: u64,
    ) -> Result<(), DecodeError> {
        if stream_len == 0 {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::EmptyCompressedStream,
                env.stream_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }
        if stream_len > self.limits.max_compressed_stream_bytes {
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::CompressedStreamBudgetExceeded {
                    requested: stream_len,
                    limit: self.limits.max_compressed_stream_bytes,
                },
                env.stream_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }
        let expected_u64 = env.declared_uncompressed_size as u64;
        if expected_u64 > self.limits.max_single_record_bytes {
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::OutputBudgetExceeded {
                    requested: expected_u64,
                    limit: self.limits.max_single_record_bytes,
                },
                binding.payload_span.offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }
        if expected_u64 > self.limits.max_decoder_buffer_bytes {
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::OutputBudgetExceeded {
                    requested: expected_u64,
                    limit: self.limits.max_decoder_buffer_bytes,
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
}

fn validate_decoded_subrecords(
    body: &[u8],
    base_offset: u64,
    policy: SubrecordPolicy,
    binding: &RecordBinding,
) -> Result<DecodedSubrecordLayout, DecodeError> {
    match policy {
        SubrecordPolicy::Deferred => Ok(DecodedSubrecordLayout::Unchecked),
        SubrecordPolicy::Strict => match validate_subrecords(body, base_offset) {
            Ok(count) => Ok(DecodedSubrecordLayout::Subrecords { count }),
            Err(err) => Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::SubrecordValidationFailed(
                    err.with_record_seq(Some(binding.record_seq)),
                ),
                base_offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            )),
        },
        SubrecordPolicy::AllowOpaque => match validate_subrecords(body, base_offset) {
            Ok(count) => Ok(DecodedSubrecordLayout::Subrecords { count }),
            Err(_) => Ok(DecodedSubrecordLayout::Opaque),
        },
    }
}
