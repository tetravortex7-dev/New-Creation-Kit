use ck_format::{
    ByteSpan, CompressedEnvelope, FourCc, RecordEvent, RecordHeader, RecordPayload, SubrecordIter,
    SubrecordPolicy, FOURCC_TES4, RECORD_HEADER_SIZE,
};
use ck_io::{
    read_exact_at, ByteSource, CancelToken, SourceError, SourceGeneration, SourceIdentity,
    SourceInstanceId,
};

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
}

impl DecodeLimits {
    pub const fn load_lab_default() -> Self {
        Self {
            max_single_record_bytes: DEFAULT_MAX_SINGLE_RECORD_BYTES,
            max_decoder_buffer_bytes: DEFAULT_MAX_DECODER_BUFFER_BYTES,
            max_compressed_stream_bytes: DEFAULT_MAX_COMPRESSED_STREAM_BYTES,
            stream_chunk_bytes: DEFAULT_STREAM_CHUNK_BYTES,
            subrecord_policy: SubrecordPolicy::AllowOpaque,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRecordEnvelope {
    binding: RecordBinding,
}

impl VerifiedRecordEnvelope {
    pub fn bind(
        source_identity: &SourceIdentity,
        record: &RecordEvent,
    ) -> Result<Self, DecodeError> {
        let binding = validate_record_envelope(source_identity, record)?;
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

pub(crate) fn validate_record_envelope(
    source_identity: &SourceIdentity,
    record: &RecordEvent,
) -> Result<RecordBinding, DecodeError> {
    let header_off = record.header_span.offset;
    let ctx = |err: DecodeError| {
        err.with_record_context(record.seq, record.header.record_type, record.header.form_id)
    };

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

    let source_len = source_identity.byte_len();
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

    pub fn reconstruct_original_from_slice(
        &self,
        source_identity: &SourceIdentity,
        source_bytes: &[u8],
        max_bytes: u64,
    ) -> Result<Vec<u8>, DecodeError> {
        self.binding.verify_source_identity(source_identity)?;
        let actual_len = source_bytes.len() as u64;
        if actual_len != self.binding.source_len {
            return Err(DecodeError::new(
                DecodeErrorCategory::BindingMismatch,
                DecodeErrorKind::SourceLengthMismatch {
                    expected_len: self.binding.source_len,
                    actual_len,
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
            let raw = self.binding.payload_span.slice(0, source_bytes)?;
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

        let total_span = self.binding.total_record_span()?;
        let mut out = allocate_bounded_vec(total_span.len, max_bytes, total_span.offset)?;
        self.binding.header.write_to(&mut out);

        if let Some(raw) = self.original.borrowed_raw_payload() {
            out.extend_from_slice(raw);
            return Ok(out);
        }

        let payload_len = usize::try_from(self.binding.payload_span.len).map_err(|_| {
            DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::SizeConversionOverflow {
                    value: self.binding.payload_span.len,
                },
                self.binding.payload_span.offset,
            )
        })?;
        let header_len = out.len();
        out.resize(header_len + payload_len, 0);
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
        read_exact_at(
            source,
            self.binding.payload_span.offset,
            &mut out[header_len..],
            cancel,
        )
        .map_err(|e| DecodeError::from_source(e, self.binding.payload_span.offset))?;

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
