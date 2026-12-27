use ck_format::{
    validate_subrecords, CompressedEnvelope, RecordEvent, SubrecordPolicy, RECORD_HEADER_SIZE,
};
use ck_io::{
    read_exact_at, BudgetLease, ByteSource, CancelToken, MemorySource, ReadWindow,
    WindowBudgetTracker,
};

use crate::buffer::BoundedOutputBuffer;
use crate::envelope::{
    validate_record_envelope, verify_header_bytes, verify_prefix_bytes, VerifiedRecordEnvelope,
};
use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
use crate::types::{
    map_source_err, DecodeLimits, DecodedPayloadKind, DecodedRecordView, DecodedSubrecordLayout,
    DecoderMemoryAccounting, OriginalPayload, RecordBinding, RecordDecodeStats,
    COMPRESSED_PREFIX_SIZE,
};
use crate::zlib::{ZlibSingleStreamDecoder, STREAM_CHUNK_STACK_BYTES, ZLIB_DECODER_WORKING_BYTES};

#[derive(Debug)]
pub struct RecordDecoder {
    limits: DecodeLimits,
    zlib: ZlibSingleStreamDecoder,
    working_lease: Option<BudgetLease>,
    output: BoundedOutputBuffer,
    retained_original: BoundedOutputBuffer,
}

impl RecordDecoder {
    pub fn new(limits: DecodeLimits) -> Result<Self, DecodeError> {
        limits.validate()?;
        Ok(Self {
            limits,
            zlib: ZlibSingleStreamDecoder::new(),
            working_lease: None,
            output: BoundedOutputBuffer::new(None),
            retained_original: BoundedOutputBuffer::new(None),
        })
    }

    pub fn with_budget_tracker(
        limits: DecodeLimits,
        tracker: WindowBudgetTracker,
    ) -> Result<Self, DecodeError> {
        limits.validate()?;
        let working_lease = tracker
            .try_reserve(ZLIB_DECODER_WORKING_BYTES)
            .map_err(|e| DecodeError::from_source(e, 0))?;
        Ok(Self {
            limits,
            zlib: ZlibSingleStreamDecoder::new(),
            working_lease: Some(working_lease),
            output: BoundedOutputBuffer::new(Some(tracker.clone())),
            retained_original: BoundedOutputBuffer::new(Some(tracker)),
        })
    }

    pub const fn limits(&self) -> DecodeLimits {
        self.limits
    }

    pub fn output_capacity(&self) -> usize {
        self.output.capacity()
    }

    pub fn retained_original_capacity(&self) -> usize {
        self.retained_original.capacity()
    }

    pub const fn working_decoder_memory_bytes(&self) -> u64 {
        ZLIB_DECODER_WORKING_BYTES
    }

    pub fn leased_bytes(&self) -> u64 {
        let work = self.working_lease.as_ref().map_or(0, BudgetLease::bytes);
        work.saturating_add(self.output.leased_bytes())
            .saturating_add(self.retained_original.leased_bytes())
    }

    pub fn memory_accounting(&self) -> DecoderMemoryAccounting {
        DecoderMemoryAccounting {
            working_decoder_bytes: ZLIB_DECODER_WORKING_BYTES,
            output_buffer_capacity: self.output.capacity(),
            retained_original_capacity: self.retained_original.capacity(),
            stack_chunk_buffer_bytes: STREAM_CHUNK_STACK_BYTES,
            total_tracked_bytes: self.leased_bytes(),
        }
    }

    pub fn release_output_buffer(&mut self) {
        self.output.release();
        self.retained_original.release();
    }

    fn prepare_buffers(
        &mut self,
        output_len: u64,
        retained_len: u64,
        offset: u64,
        binding: &RecordBinding,
    ) -> Result<(), DecodeError> {
        let output_cap = self.effective_buffer_cap();
        let retain_cap = self
            .limits
            .max_compressed_stream_bytes
            .saturating_add(COMPRESSED_PREFIX_SIZE);
        let prepare = |decoder: &mut Self| {
            decoder
                .output
                .prepare(output_len, output_cap, offset, binding)?;
            if retained_len != 0 {
                decoder.retained_original.prepare(
                    retained_len,
                    retain_cap,
                    binding.payload_span.offset,
                    binding,
                )?;
            }
            Ok(())
        };
        match prepare(self) {
            Err(DecodeError {
                kind: DecodeErrorKind::Source(ck_io::SourceError::BudgetExceeded { .. }),
                ..
            }) if self.output.capacity() as u64 > output_len
                || self.retained_original.capacity() as u64 > retained_len =>
            {
                if self.output.capacity() as u64 > output_len {
                    self.output.release();
                }
                if self.retained_original.capacity() as u64 > retained_len {
                    self.retained_original.release();
                }
                prepare(self)
            }
            result => result,
        }
    }

    pub fn decode_from_memory_source<'a>(
        &'a mut self,
        source: &'a MemorySource,
        envelope: &VerifiedRecordEnvelope,
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        let binding = *envelope.binding();
        check_cancel(cancel, binding.header_span.offset, 0, &binding)?;
        envelope.verify_source(source)?;

        let raw_header = binding
            .header_span
            .slice(0, source.as_slice())
            .map_err(|err| {
                DecodeError::from_format(err).with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                )
            })?;
        verify_header_bytes(raw_header, &binding)?;

        let raw_payload = binding
            .payload_span
            .slice(0, source.as_slice())
            .map_err(|err| {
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
        check_cancel(cancel, binding.header_span.offset, 0, &binding)?;
        envelope.verify_source(source)?;
        source
            .ensure_open()
            .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;

        let strong = source.guarantee().is_strong_for_reuse();
        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
            let mut hdr_buf = [0u8; RECORD_HEADER_SIZE as usize];
            read_exact_at(source, binding.header_span.offset, &mut hdr_buf, cancel)
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
            verify_header_bytes(&hdr_buf, &binding)?;
            check_cancel(
                cancel,
                binding.header_span.offset,
                RECORD_HEADER_SIZE,
                &binding,
            )?;
        }

        let payload_len = binding.payload_span.len;
        let result = if let Some(env) = binding.compressed_envelope {
            if payload_len <= window.capacity() as u64 {
                let raw_payload = window
                    .load_exact(source, binding.payload_span.offset, payload_len, cancel)
                    .map_err(|e| map_source_err(e, &binding, binding.payload_span.offset))?;
                check_cancel(cancel, binding.payload_span.offset, payload_len, &binding)?;
                self.decode_compressed_slice(binding, env, raw_payload, cancel)
            } else {
                self.decode_compressed_streamed(source, binding, env, cancel)
            }
        } else {
            self.check_uncompressed_limit(&binding)?;
            if payload_len == 0 {
                check_cancel(cancel, binding.payload_span.offset, 0, &binding)?;
                self.build_zero_copy_uncompressed(binding, &[], cancel)
            } else if payload_len <= window.capacity() as u64 {
                let slice = window
                    .load_exact(source, binding.payload_span.offset, payload_len, cancel)
                    .map_err(|e| map_source_err(e, &binding, binding.payload_span.offset))?;
                check_cancel(cancel, binding.payload_span.offset, payload_len, &binding)?;
                self.build_zero_copy_uncompressed(binding, slice, cancel)
            } else {
                self.decode_uncompressed_buffered(source, binding, cancel)
            }
        };

        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
        }
        check_cancel(cancel, binding.header_span.offset, payload_len, &binding)?;
        result
    }

    pub(crate) fn decode_from_walk_event<'a, S: ByteSource + ?Sized>(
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

        let binding = validate_record_envelope(source.identity(), source.len(), record)?;
        let strong = source.guarantee().is_strong_for_reuse();
        if !strong {
            source
                .validate_handle()
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
            let mut hdr_buf = [0u8; RECORD_HEADER_SIZE as usize];
            read_exact_at(source, binding.header_span.offset, &mut hdr_buf, cancel)
                .map_err(|e| map_source_err(e, &binding, binding.header_span.offset))?;
            verify_header_bytes(&hdr_buf, &binding)?;
        } else if let Ok(hdr_slice) = binding.header_span.slice(win_start, win) {
            verify_header_bytes(hdr_slice, &binding)?;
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
        check_cancel(
            cancel,
            binding.header_span.offset,
            binding.payload_span.len,
            &binding,
        )?;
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
                self.build_zero_copy_uncompressed(binding, &[], cancel)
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
            self.build_zero_copy_uncompressed(binding, raw_payload, cancel)
        }
    }

    fn build_zero_copy_uncompressed<'a>(
        &self,
        binding: RecordBinding,
        slice: &'a [u8],
        cancel: Option<&CancelToken>,
    ) -> Result<DecodedRecordView<'a>, DecodeError> {
        let layout = validate_decoded_subrecords(
            slice,
            binding.payload_span.offset,
            self.limits.subrecord_policy,
            &binding,
        )?;
        check_cancel(
            cancel,
            binding.payload_span.offset,
            slice.len() as u64,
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
        self.prepare_buffers(len_u64, 0, binding.payload_span.offset, &binding)?;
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

        if let Err(err) = check_cancel(cancel, binding.payload_span.offset, len_u64, &binding) {
            self.output.clear();
            return Err(err);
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
                bytes: Some(body),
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
        verify_prefix_bytes(raw_payload, env.declared_uncompressed_size, &binding)?;

        let stream = &raw_payload[COMPRESSED_PREFIX_SIZE as usize..];
        let stream_len = stream.len() as u64;
        self.check_compressed_limits(&binding, env, stream_len)?;

        let expected_u64 = env.declared_uncompressed_size as u64;
        self.prepare_buffers(expected_u64, 0, env.stream_span.offset, &binding)?;
        let expected_usize = expected_u64 as usize;

        let outcome = match self.zlib.inflate_slice(
            stream,
            self.output.as_mut_slice(expected_usize),
            env.stream_span.offset,
            self.limits.stream_chunk_bytes,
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

        let layout = match validate_decoded_subrecords(
            self.output.as_slice(outcome.produced),
            0,
            self.limits.subrecord_policy,
            &binding,
        ) {
            Ok(layout) => layout,
            Err(err) => {
                self.output.clear();
                return Err(err);
            }
        };
        if let Err(err) = check_cancel(cancel, env.stream_span.offset, outcome.consumed, &binding) {
            self.output.clear();
            return Err(err);
        }
        let body = self.output.as_slice(outcome.produced);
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
        check_cancel(
            cancel,
            binding.payload_span.offset,
            COMPRESSED_PREFIX_SIZE,
            &binding,
        )?;
        verify_prefix_bytes(&prefix_bytes, env.declared_uncompressed_size, &binding)?;

        let stream_len = env.stream_span.len;
        self.check_compressed_limits(&binding, env, stream_len)?;

        let expected_u64 = env.declared_uncompressed_size as u64;
        let retain = self.limits.retain_streamed_compressed_original;
        self.prepare_buffers(
            expected_u64,
            if retain { binding.payload_span.len } else { 0 },
            env.stream_span.offset,
            &binding,
        )?;
        let expected_usize = expected_u64 as usize;

        let retained_total = binding.payload_span.len as usize;
        if retain {
            self.retained_original.as_mut_slice(retained_total)[..4].copy_from_slice(&prefix_bytes);
        }

        let stream_offset = env.stream_span.offset;
        let max_chunk = self.limits.stream_chunk_bytes;
        let mut retained_pos: usize = COMPRESSED_PREFIX_SIZE as usize;
        let retained_buf = &mut self.retained_original;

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
            |chunk| {
                if retain {
                    let end = retained_pos + chunk.len();
                    retained_buf.as_mut_slice(retained_total)[retained_pos..end]
                        .copy_from_slice(chunk);
                    retained_pos = end;
                }
            },
        ) {
            Ok(outcome) => outcome,
            Err(err) => {
                self.output.clear();
                self.retained_original.clear();
                return Err(err.with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                ));
            }
        };

        let layout = match validate_decoded_subrecords(
            self.output.as_slice(outcome.produced),
            0,
            self.limits.subrecord_policy,
            &binding,
        ) {
            Ok(layout) => layout,
            Err(err) => {
                self.output.clear();
                self.retained_original.clear();
                return Err(err);
            }
        };
        if let Err(err) = check_cancel(cancel, env.stream_span.offset, outcome.consumed, &binding) {
            self.output.clear();
            self.retained_original.clear();
            return Err(err);
        }
        let body = self.output.as_slice(outcome.produced);
        let raw_payload = if retain {
            Some(self.retained_original.as_slice(retained_total))
        } else {
            None
        };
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
                raw_payload,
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

fn check_cancel(
    cancel: Option<&CancelToken>,
    offset: u64,
    consumed: u64,
    binding: &RecordBinding,
) -> Result<(), DecodeError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(DecodeError::new(
            DecodeErrorCategory::Cancelled,
            DecodeErrorKind::Cancelled { consumed },
            offset,
        )
        .with_record_context(
            binding.record_seq,
            binding.header.record_type,
            binding.header.form_id,
        ));
    }
    Ok(())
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

mod slot;
pub use slot::DecoderSlot;

mod batch;
pub use batch::MemoryBatchRecord;
