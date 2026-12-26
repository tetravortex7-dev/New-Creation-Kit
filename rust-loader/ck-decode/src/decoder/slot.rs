use super::*;

pub struct DecoderSlot {
    decoder: RecordDecoder,
    window: ReadWindow,
    ready: Option<(
        RecordBinding,
        DecodedPayloadKind,
        DecodedSubrecordLayout,
        RecordDecodeStats,
    )>,
}

impl DecoderSlot {
    pub fn new(decoder: RecordDecoder, window: ReadWindow) -> Self {
        Self {
            decoder,
            window,
            ready: None,
        }
    }

    pub fn release_buffers(&mut self) {
        self.ready = None;
        self.decoder.release_output_buffer();
    }

    pub fn reserve(&mut self, envelope: &VerifiedRecordEnvelope) -> Result<(), DecodeError> {
        self.ready = None;
        let b = envelope.binding();
        let streamed = b.payload_span.len > self.window.capacity() as u64;
        let d = &mut self.decoder;
        let (output, retain, offset) = if let Some(env) = b.compressed_envelope {
            d.check_compressed_limits(b, env, env.stream_span.len)?;
            let retain = streamed && d.limits.retain_streamed_compressed_original;
            (
                env.declared_uncompressed_size as u64,
                if retain { b.payload_span.len } else { 0 },
                env.stream_span.offset,
            )
        } else {
            d.check_uncompressed_limit(b)?;
            (
                if streamed { b.payload_span.len } else { 0 },
                0,
                b.payload_span.offset,
            )
        };
        if output > d.output_capacity() as u64 {
            d.output.release();
        }
        if retain > d.retained_original_capacity() as u64 {
            d.retained_original.release();
        }
        d.prepare_buffers(output, retain, offset, b)
    }

    pub fn decode<S: ByteSource + ?Sized>(
        &mut self,
        source: &S,
        envelope: &VerifiedRecordEnvelope,
        cancel: Option<&CancelToken>,
    ) -> Result<(), DecodeError> {
        self.ready = None;
        let v = self
            .decoder
            .decode_from_source(source, &mut self.window, envelope, cancel)?;
        self.ready = Some((*v.binding(), v.kind(), v.subrecord_layout(), v.stats()));
        Ok(())
    }

    pub fn view(&self) -> Option<DecodedRecordView<'_>> {
        let (b, kind, layout, stats) = self.ready?;
        let span = b.payload_span;
        let in_window = || {
            span.slice(self.window.window_start(), self.window.as_slice())
                .ok()
        };
        let body = match kind {
            DecodedPayloadKind::UncompressedBorrowed if span.len == 0 => &[][..],
            DecodedPayloadKind::UncompressedBorrowed => in_window()?,
            _ => self
                .decoder
                .output
                .as_slice(stats.produced_body_bytes as usize),
        };
        let original = match b.compressed_envelope {
            None => OriginalPayload::Uncompressed {
                payload_span: span,
                bytes: Some(body),
            },
            Some(env) => OriginalPayload::Compressed {
                payload_span: span,
                declared_uncompressed_size: env.declared_uncompressed_size,
                stream_span: env.stream_span,
                raw_payload: if span.len <= self.window.capacity() as u64 {
                    Some(in_window()?)
                } else if self.decoder.limits.retain_streamed_compressed_original {
                    Some(self.decoder.retained_original.as_slice(span.len as usize))
                } else {
                    None
                },
            },
        };
        Some(DecodedRecordView::new(
            b, kind, layout, body, original, stats,
        ))
    }
}
