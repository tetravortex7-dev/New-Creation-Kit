use super::*;

pub struct MemoryBatchRecord {
    envelope: VerifiedRecordEnvelope,
    output: BoundedOutputBuffer,
    ready: Option<(
        DecodedPayloadKind,
        DecodedSubrecordLayout,
        RecordDecodeStats,
    )>,
}

impl RecordDecoder {
    pub fn reserve_memory_record(
        &self,
        envelope: VerifiedRecordEnvelope,
        tracker: &WindowBudgetTracker,
    ) -> Result<MemoryBatchRecord, DecodeError> {
        let b = envelope.binding();
        let mut output = BoundedOutputBuffer::new(b.is_compressed().then(|| tracker.clone()));
        if let Some(env) = b.compressed_envelope {
            self.check_compressed_limits(b, env, env.stream_span.len)?;
            output.prepare(
                env.declared_uncompressed_size as u64,
                self.effective_buffer_cap(),
                env.stream_span.offset,
                b,
            )?;
        } else {
            self.check_uncompressed_limit(b)?;
        }
        Ok(MemoryBatchRecord {
            envelope,
            output,
            ready: None,
        })
    }
}

impl MemoryBatchRecord {
    pub fn decode(
        &mut self,
        decoder: &mut RecordDecoder,
        source: &MemorySource,
        cancel: Option<&CancelToken>,
    ) -> Result<(), DecodeError> {
        self.ready = None;
        std::mem::swap(&mut self.output, &mut decoder.output);
        let result = decoder
            .decode_from_memory_source(source, &self.envelope, cancel)
            .map(|v| (v.kind(), v.subrecord_layout(), v.stats()));
        std::mem::swap(&mut self.output, &mut decoder.output);
        self.ready = Some(result?);
        Ok(())
    }

    pub fn view<'a>(&'a self, source: &'a MemorySource) -> Option<DecodedRecordView<'a>> {
        let (kind, layout, stats) = self.ready?;
        let binding = *self.envelope.binding();
        binding.verify_source_identity(source.identity()).ok()?;
        let span = binding.payload_span;
        let raw = span.slice(0, source.as_slice()).ok()?;
        let (body, original) = match binding.compressed_envelope {
            Some(env) => (
                self.output.as_slice(stats.produced_body_bytes as usize),
                OriginalPayload::Compressed {
                    payload_span: span,
                    declared_uncompressed_size: env.declared_uncompressed_size,
                    stream_span: env.stream_span,
                    raw_payload: Some(raw),
                },
            ),
            None => (
                raw,
                OriginalPayload::Uncompressed {
                    payload_span: span,
                    bytes: Some(raw),
                },
            ),
        };
        Some(DecodedRecordView::new(
            binding, kind, layout, body, original, stats,
        ))
    }
}
