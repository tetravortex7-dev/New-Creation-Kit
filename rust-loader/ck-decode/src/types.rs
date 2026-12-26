use std::marker::PhantomData;

use ck_format::{
    ByteSpan, CompressedEnvelope, FourCc, RecordHeader, SubrecordIter, SubrecordPolicy,
    RECORD_HEADER_SIZE,
};
use ck_io::{
    read_exact_at, validate_for_publication, ByteSource, CancelToken, MemorySource, SourceError,
    SourceGeneration, SourceIdentity, SourceInstanceId,
};

use crate::envelope::{verify_header_bytes, verify_prefix_bytes};
use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};

pub const DEFAULT_MAX_SINGLE_RECORD_BYTES: u64 = 16 * 1024 * 1024;
pub const DEFAULT_MAX_DECODER_BUFFER_BYTES: u64 = 16 * 1024 * 1024;
pub const DEFAULT_MAX_COMPRESSED_STREAM_BYTES: u64 = 16 * 1024 * 1024;
pub const DEFAULT_STREAM_CHUNK_BYTES: usize = 64 * 1024;
pub const COMPRESSED_PREFIX_SIZE: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeLimits {
    pub max_single_record_bytes: u64,
    pub max_decoder_buffer_bytes: u64,
    pub max_compressed_stream_bytes: u64,
    pub stream_chunk_bytes: usize,
    pub subrecord_policy: SubrecordPolicy,
    pub retain_streamed_compressed_original: bool,
}

impl DecodeLimits {
    pub const fn load_lab_default() -> Self {
        Self {
            max_single_record_bytes: DEFAULT_MAX_SINGLE_RECORD_BYTES,
            max_decoder_buffer_bytes: DEFAULT_MAX_DECODER_BUFFER_BYTES,
            max_compressed_stream_bytes: DEFAULT_MAX_COMPRESSED_STREAM_BYTES,
            stream_chunk_bytes: DEFAULT_STREAM_CHUNK_BYTES,
            subrecord_policy: SubrecordPolicy::AllowOpaque,
            retain_streamed_compressed_original: false,
        }
    }

    pub const fn strict_subrecords() -> Self {
        Self {
            subrecord_policy: SubrecordPolicy::Strict,
            ..Self::load_lab_default()
        }
    }

    pub fn validate(&self) -> Result<(), DecodeError> {
        if self.stream_chunk_bytes == 0 {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::InvalidLimits {
                    reason: "stream_chunk_bytes must be greater than zero",
                },
                0,
            ));
        }
        Ok(())
    }
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self::load_lab_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecoderMemoryAccounting {
    pub working_decoder_bytes: u64,
    pub output_buffer_capacity: usize,
    pub retained_original_capacity: usize,
    pub stack_chunk_buffer_bytes: usize,
    pub total_tracked_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordBinding {
    pub source_generation: SourceGeneration,
    pub source_instance: SourceInstanceId,
    pub source_len: u64,
    pub record_seq: u64,
    pub parent_group_id: Option<u64>,
    pub depth: u32,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub header: RecordHeader,
    pub compressed_envelope: Option<CompressedEnvelope>,
}

impl RecordBinding {
    pub fn verify_source_identity(&self, identity: &SourceIdentity) -> Result<(), DecodeError> {
        if self.source_generation != identity.generation()
            || self.source_instance != identity.instance_id()
        {
            return Err(DecodeError::new(
                DecodeErrorCategory::BindingMismatch,
                DecodeErrorKind::SourceBindingMismatch {
                    expected_generation: self.source_generation,
                    actual_generation: identity.generation(),
                    expected_instance: self.source_instance,
                    actual_instance: identity.instance_id(),
                },
                self.header_span.offset,
            )
            .with_record_context(
                self.record_seq,
                self.header.record_type,
                self.header.form_id,
            ));
        }
        if self.source_len != identity.byte_len() {
            return Err(DecodeError::new(
                DecodeErrorCategory::BindingMismatch,
                DecodeErrorKind::SourceLengthMismatch {
                    expected_len: self.source_len,
                    actual_len: identity.byte_len(),
                },
                self.header_span.offset,
            )
            .with_record_context(
                self.record_seq,
                self.header.record_type,
                self.header.form_id,
            ));
        }
        Ok(())
    }

    pub fn total_record_span(&self) -> Result<ByteSpan, DecodeError> {
        let len = self
            .header_span
            .len
            .checked_add(self.payload_span.len)
            .ok_or_else(|| {
                DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::OffsetOverflow {
                        offset: self.header_span.offset,
                        len: self.payload_span.len,
                    },
                    self.header_span.offset,
                )
                .with_record_context(
                    self.record_seq,
                    self.header.record_type,
                    self.header.form_id,
                )
            })?;
        Ok(ByteSpan::new(self.header_span.offset, len))
    }

    pub const fn is_compressed(&self) -> bool {
        self.compressed_envelope.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalPayload<'a> {
    Uncompressed {
        payload_span: ByteSpan,
        bytes: Option<&'a [u8]>,
    },
    Compressed {
        payload_span: ByteSpan,
        declared_uncompressed_size: u32,
        stream_span: ByteSpan,
        raw_payload: Option<&'a [u8]>,
    },
}

impl<'a> OriginalPayload<'a> {
    pub const fn payload_span(&self) -> ByteSpan {
        match self {
            Self::Uncompressed { payload_span, .. } => *payload_span,
            Self::Compressed { payload_span, .. } => *payload_span,
        }
    }

    pub const fn borrowed_raw_payload(&self) -> Option<&'a [u8]> {
        match self {
            Self::Uncompressed { bytes, .. } => *bytes,
            Self::Compressed { raw_payload, .. } => *raw_payload,
        }
    }

    pub fn borrowed_compressed_stream(&self) -> Option<&'a [u8]> {
        match self {
            Self::Compressed {
                raw_payload: Some(raw),
                ..
            } => raw.get(COMPRESSED_PREFIX_SIZE as usize..),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedPayloadKind {
    UncompressedBorrowed,
    UncompressedBuffered,
    Decompressed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedSubrecordLayout {
    Subrecords { count: usize },
    Opaque,
    Unchecked,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordDecodeStats {
    pub consumed_stream_bytes: u64,
    pub produced_body_bytes: u64,
    pub used_zero_copy: bool,
    pub decoder_output_capacity: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedRecordView<'a> {
    binding: RecordBinding,
    kind: DecodedPayloadKind,
    subrecord_layout: DecodedSubrecordLayout,
    body: &'a [u8],
    original: OriginalPayload<'a>,
    stats: RecordDecodeStats,
    _not_send_sync: PhantomData<*const ()>,
}

impl<'a> DecodedRecordView<'a> {
    pub(crate) const fn new(
        binding: RecordBinding,
        kind: DecodedPayloadKind,
        subrecord_layout: DecodedSubrecordLayout,
        body: &'a [u8],
        original: OriginalPayload<'a>,
        stats: RecordDecodeStats,
    ) -> Self {
        Self {
            binding,
            kind,
            subrecord_layout,
            body,
            original,
            stats,
            _not_send_sync: PhantomData,
        }
    }

    pub const fn binding(&self) -> &RecordBinding {
        &self.binding
    }

    pub const fn header(&self) -> &RecordHeader {
        &self.binding.header
    }

    pub const fn record_seq(&self) -> u64 {
        self.binding.record_seq
    }

    pub const fn record_type(&self) -> FourCc {
        self.binding.header.record_type
    }

    pub const fn form_id(&self) -> u32 {
        self.binding.header.form_id
    }

    pub const fn is_compressed(&self) -> bool {
        self.binding.is_compressed()
    }

    pub const fn kind(&self) -> DecodedPayloadKind {
        self.kind
    }

    pub const fn is_zero_copy(&self) -> bool {
        matches!(self.kind, DecodedPayloadKind::UncompressedBorrowed)
    }

    pub const fn subrecord_layout(&self) -> DecodedSubrecordLayout {
        self.subrecord_layout
    }

    pub const fn body(&self) -> &'a [u8] {
        self.body
    }

    pub const fn original(&self) -> &OriginalPayload<'a> {
        &self.original
    }

    pub const fn stats(&self) -> RecordDecodeStats {
        self.stats
    }

    pub const fn subrecord_base_offset(&self) -> u64 {
        if self.binding.is_compressed() {
            0
        } else {
            self.binding.payload_span.offset
        }
    }

    pub const fn subrecords(&self) -> SubrecordIter<'a> {
        SubrecordIter::new(self.body, self.subrecord_base_offset())
    }

    pub fn reconstruct_held_original(&self, max_bytes: u64) -> Result<Vec<u8>, DecodeError> {
        let raw = self.original.borrowed_raw_payload().ok_or_else(|| {
            DecodeError::new(
                DecodeErrorCategory::Unsupported,
                DecodeErrorKind::OriginalBytesNotHeld,
                self.binding.payload_span.offset,
            )
            .with_record_context(
                self.binding.record_seq,
                self.binding.header.record_type,
                self.binding.header.form_id,
            )
        })?;
        let total_span = self.binding.total_record_span()?;
        let mut out = allocate_bounded_vec(total_span.len, max_bytes, total_span.offset)?;
        self.binding.header.write_to(&mut out);
        out.extend_from_slice(raw);
        Ok(out)
    }

    pub fn reconstruct_original_from_memory_source(
        &self,
        source: &MemorySource,
        max_bytes: u64,
    ) -> Result<Vec<u8>, DecodeError> {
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

        let total_span = self.binding.total_record_span()?;
        let mut out = allocate_bounded_vec(total_span.len, max_bytes, total_span.offset)?;
        self.binding.header.write_to(&mut out);

        if let Some(raw) = self.original.borrowed_raw_payload() {
            out.extend_from_slice(raw);
        } else {
            let raw = self
                .binding
                .payload_span
                .slice(0, source.as_slice())
                .map_err(|e| {
                    DecodeError::from_format(e).with_record_context(
                        self.binding.record_seq,
                        self.binding.header.record_type,
                        self.binding.header.form_id,
                    )
                })?;
            out.extend_from_slice(raw);
        }
        Ok(out)
    }

    pub fn reconstruct_original_from_source<S: ByteSource + ?Sized>(
        &self,
        source: &S,
        cancel: Option<&CancelToken>,
        max_bytes: u64,
    ) -> Result<Vec<u8>, DecodeError> {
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
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DecodeError::new(
                DecodeErrorCategory::Cancelled,
                DecodeErrorKind::Cancelled { consumed: 0 },
                self.binding.header_span.offset,
            ));
        }

        source
            .ensure_open()
            .map_err(|e| map_source_err(e, &self.binding, self.binding.header_span.offset))?;
        source
            .validate_handle()
            .map_err(|e| map_source_err(e, &self.binding, self.binding.header_span.offset))?;
        source
            .validate_path_target()
            .map_err(|e| map_source_err(e, &self.binding, self.binding.header_span.offset))?;

        if let Some(raw) = self.original.borrowed_raw_payload() {
            let total_span = self.binding.total_record_span()?;
            let mut out = allocate_bounded_vec(total_span.len, max_bytes, total_span.offset)?;
            self.binding.header.write_to(&mut out);
            out.extend_from_slice(raw);
            return Ok(out);
        }

        validate_for_publication(source)
            .map_err(|e| map_source_err(e, &self.binding, self.binding.header_span.offset))?;

        let total_span = self.binding.total_record_span()?;
        let mut out = allocate_bounded_vec(total_span.len, max_bytes, total_span.offset)?;
        let total_usize = total_span.len as usize;
        out.resize(total_usize, 0);
        if out.capacity() as u64 > max_bytes {
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::OutputBudgetExceeded {
                    requested: out.capacity() as u64,
                    limit: max_bytes,
                },
                self.binding.header_span.offset,
            ));
        }

        read_exact_at(source, self.binding.header_span.offset, &mut out, cancel)
            .map_err(|e| map_source_err(e, &self.binding, self.binding.header_span.offset))?;

        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DecodeError::new(
                DecodeErrorCategory::Cancelled,
                DecodeErrorKind::Cancelled {
                    consumed: total_span.len,
                },
                self.binding.header_span.offset,
            ));
        }

        verify_header_bytes(&out[..RECORD_HEADER_SIZE as usize], &self.binding)?;
        if let Some(env) = self.binding.compressed_envelope {
            verify_prefix_bytes(
                &out[RECORD_HEADER_SIZE as usize..],
                env.declared_uncompressed_size,
                &self.binding,
            )?;
        }

        validate_for_publication(source)
            .map_err(|e| map_source_err(e, &self.binding, self.binding.header_span.offset))?;

        Ok(out)
    }
}

fn allocate_bounded_vec(len: u64, max_bytes: u64, offset: u64) -> Result<Vec<u8>, DecodeError> {
    if len > max_bytes {
        return Err(DecodeError::new(
            DecodeErrorCategory::LimitExceeded,
            DecodeErrorKind::OutputBudgetExceeded {
                requested: len,
                limit: max_bytes,
            },
            offset,
        ));
    }
    let len_usize = usize::try_from(len).map_err(|_| {
        DecodeError::new(
            DecodeErrorCategory::LimitExceeded,
            DecodeErrorKind::SizeConversionOverflow { value: len },
            offset,
        )
    })?;
    let mut out = Vec::new();
    out.try_reserve_exact(len_usize).map_err(|_| {
        DecodeError::new(
            DecodeErrorCategory::LimitExceeded,
            DecodeErrorKind::AllocationFailed {
                requested: len_usize,
            },
            offset,
        )
    })?;
    if out.capacity() as u64 > max_bytes {
        return Err(DecodeError::new(
            DecodeErrorCategory::LimitExceeded,
            DecodeErrorKind::OutputBudgetExceeded {
                requested: out.capacity() as u64,
                limit: max_bytes,
            },
            offset,
        ));
    }
    Ok(out)
}

pub(crate) fn map_source_err(
    err: SourceError,
    binding: &RecordBinding,
    offset: u64,
) -> DecodeError {
    DecodeError::from_source(err, offset).with_record_context(
        binding.record_seq,
        binding.header.record_type,
        binding.header.form_id,
    )
}
