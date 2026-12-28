use std::borrow::Cow;
use std::fmt;

use ck_decode::{
    DecodeError, DecodeErrorKind, DecodeLimits, DecodedRecordView, DecodedSubrecordLayout,
    RecordDecoder, VerifiedRecordEnvelope, COMPRESSED_PREFIX_SIZE, DEFAULT_STREAM_CHUNK_BYTES,
};
use ck_format::{
    ByteSpan, CompressedEnvelope, FourCc, RecordEvent, RecordHeader, RecordPayload,
    RecordSemantics, SubrecordPolicy, SubrecordSizeKind, UncompressedLayout,
};
use ck_io::MemorySource;

use crate::decode_field::parse_editor_id;
use crate::{FALLOUT4_INTERNAL_VERSION, FOURCC_EDID};

pub const FOURCC_DOBJ: FourCc = FourCc(*b"DOBJ");
pub const FOURCC_DNAM: FourCc = FourCc(*b"DNAM");
pub const FOURCC_GMST: FourCc = FourCc(*b"GMST");
pub const FOURCC_GLOB: FourCc = FourCc(*b"GLOB");
pub const FOURCC_KYWD: FourCc = FourCc(*b"KYWD");
pub const FOURCC_FLTV: FourCc = FourCc(*b"FLTV");
pub const FOURCC_CNAM: FourCc = FourCc(*b"CNAM");
pub const FOURCC_TNAM: FourCc = FourCc(*b"TNAM");

pub const MAX_TYPED_BODY_BYTES: u64 = 1 << 20;
pub const MAX_TYPED_EDID_BYTES: usize = 65_536;
pub const MAX_TYPED_SUBRECORDS: usize = 8_192;
pub const MAX_TYPED_OPAQUE_FIELDS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedInspectLimits {
    pub max_body_bytes: u64,
    pub max_edid_bytes: usize,
    pub max_subrecords: usize,
    pub max_opaque_fields: usize,
    pub max_result_bytes: usize,
}

impl TypedInspectLimits {
    pub const fn default_limits() -> Self {
        Self {
            max_body_bytes: MAX_TYPED_BODY_BYTES,
            max_edid_bytes: MAX_TYPED_EDID_BYTES,
            max_subrecords: MAX_TYPED_SUBRECORDS,
            max_opaque_fields: MAX_TYPED_OPAQUE_FIELDS,
            max_result_bytes: MAX_TYPED_BODY_BYTES as usize,
        }
    }
}

impl Default for TypedInspectLimits {
    fn default() -> Self {
        Self::default_limits()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedFieldOffset {
    SourceFile(u64),
    DecodedBody(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedFieldFraming {
    pub subrecord_index: usize,
    pub tag: FourCc,
    pub offset: TypedFieldOffset,
    pub data_len: u64,
    pub extended_size: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedEditorId {
    pub framing: TypedFieldFraming,
    raw_bytes: Vec<u8>,
    text_len: usize,
    nul_terminated: bool,
    has_interior_nul: bool,
    utf8_valid: bool,
}

impl TypedEditorId {
    pub fn allocated_bytes(&self) -> usize {
        self.raw_bytes.capacity()
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw_bytes
    }

    pub fn text_bytes(&self) -> &[u8] {
        &self.raw_bytes[..self.text_len]
    }

    pub const fn text_len(&self) -> usize {
        self.text_len
    }

    pub const fn nul_terminated(&self) -> bool {
        self.nul_terminated
    }

    pub const fn has_interior_nul(&self) -> bool {
        self.has_interior_nul
    }

    pub const fn is_utf8_valid(&self) -> bool {
        self.utf8_valid
    }

    pub const fn is_empty_text(&self) -> bool {
        self.text_len == 0
    }

    pub fn text_utf8(&self) -> Option<&str> {
        if self.utf8_valid {
            std::str::from_utf8(self.text_bytes()).ok()
        } else {
            None
        }
    }

    pub fn text_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.text_bytes())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedFloatBits {
    pub framing: TypedFieldFraming,
    raw_bits: u32,
}

impl TypedFloatBits {
    pub const fn raw_bits(&self) -> u32 {
        self.raw_bits
    }

    pub const fn raw_bytes(&self) -> [u8; 4] {
        self.raw_bits.to_le_bytes()
    }

    pub const fn as_f32(&self) -> f32 {
        f32::from_bits(self.raw_bits)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedRawU32 {
    pub framing: TypedFieldFraming,
    raw_u32: u32,
}

impl TypedRawU32 {
    pub const fn raw_u32(&self) -> u32 {
        self.raw_u32
    }

    pub const fn raw_bytes(&self) -> [u8; 4] {
        self.raw_u32.to_le_bytes()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedOpaqueField {
    pub framing: TypedFieldFraming,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobV131Fields {
    pub edid: Option<TypedEditorId>,
    pub fltv: Option<TypedFloatBits>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KywdV131Fields {
    pub edid: Option<TypedEditorId>,
    pub cnam: Option<TypedRawU32>,
    pub tnam: Option<TypedRawU32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedRecordKind {
    DobjV131(crate::DobjV131Fields),
    GmstV131(crate::GmstV131Fields),
    GlobV131(GlobV131Fields),
    KywdV131(KywdV131Fields),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedRecordInspectOutput {
    pub record_type: FourCc,
    pub internal_version: u16,
    pub is_compressed: bool,
    pub decoded_body_bytes: u64,
    pub total_subrecords: usize,
    pub fields: TypedRecordKind,
    pub opaque_fields: Vec<TypedOpaqueField>,
    pub total_opaque_fields: usize,
    pub opaque_fields_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedInspectErrorKind {
    UnsupportedRecordType {
        record_type: FourCc,
        internal_version: u16,
    },
    UnsupportedInternalVersion {
        record_type: FourCc,
        internal_version: u16,
        supported_version: u16,
    },
    SourceMismatch,
    BodyBudgetExceeded {
        requested_bytes: u64,
        budget_bytes: u64,
    },
    EdidBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    ResultBudgetExceeded {
        requested_bytes: usize,
        budget_bytes: usize,
    },
    SubrecordCountLimitExceeded {
        limit: usize,
    },
    DecodeFailed {
        offset: u64,
    },
    MalformedSubrecordFraming {
        offset: u64,
    },
    DuplicateField {
        tag: FourCc,
        subrecord_index: usize,
        offset: u64,
    },
    WrongFieldWidth {
        tag: FourCc,
        subrecord_index: usize,
        expected: u64,
        actual: u64,
        offset: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedInspectError {
    pub kind: TypedInspectErrorKind,
    pub detail: String,
}

impl TypedInspectError {
    pub fn new(kind: TypedInspectErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for TypedInspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for TypedInspectError {}

pub const fn is_supported_typed_record_type(record_type: FourCc) -> bool {
    matches!(
        record_type,
        FOURCC_GLOB | FOURCC_KYWD | FOURCC_GMST | FOURCC_DOBJ
    )
}

fn check_supported_header(header: RecordHeader) -> Result<(), TypedInspectError> {
    if !is_supported_typed_record_type(header.record_type) {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedRecordType {
                record_type: header.record_type,
                internal_version: header.internal_version,
            },
            format!(
                "record type {} is not supported by typed GLOB/KYWD/GMST/DOBJ v{} inspector",
                header.record_type, FALLOUT4_INTERNAL_VERSION
            ),
        ));
    }
    if header.internal_version != FALLOUT4_INTERNAL_VERSION {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: header.record_type,
                internal_version: header.internal_version,
                supported_version: FALLOUT4_INTERNAL_VERSION,
            },
            format!(
                "record type {} internal version {} is not supported; only v{} is verified",
                header.record_type, header.internal_version, FALLOUT4_INTERNAL_VERSION
            ),
        ));
    }
    Ok(())
}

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
    inspect_typed_record_view(&decoded, limits)
}

pub fn inspect_typed_record_view(
    view: &DecodedRecordView<'_>,
    limits: TypedInspectLimits,
) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    let header = *view.header();
    check_supported_header(header)?;

    if view.subrecord_layout() == DecodedSubrecordLayout::Opaque {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::MalformedSubrecordFraming {
                offset: view.subrecord_base_offset(),
            },
            "record body is not valid subrecord framing",
        ));
    }

    if let DecodedSubrecordLayout::Subrecords { count } = view.subrecord_layout() {
        if count > limits.max_subrecords {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::SubrecordCountLimitExceeded {
                    limit: limits.max_subrecords,
                },
                format!(
                    "record has {count} subrecords, exceeding limit {}",
                    limits.max_subrecords
                ),
            ));
        }
    }

    let body = view.body();
    if body.len() as u64 > limits.max_body_bytes {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::BodyBudgetExceeded {
                requested_bytes: body.len() as u64,
                budget_bytes: limits.max_body_bytes,
            },
            format!(
                "decoded body {} bytes exceeds limit {} bytes",
                body.len(),
                limits.max_body_bytes
            ),
        ));
    }

    let base_offset = view.subrecord_base_offset();
    let is_compressed = view.is_compressed();
    let record_type = header.record_type;

    let mut total_subrecords: usize = 0;
    let mut edid_source: Option<(TypedFieldFraming, &[u8])> = None;
    let mut data_source = None;
    let mut fltv: Option<TypedFloatBits> = None;
    let mut cnam: Option<TypedRawU32> = None;
    let mut tnam: Option<TypedRawU32> = None;
    let mut opaque_pending = [None; MAX_TYPED_OPAQUE_FIELDS];
    let mut opaque_count = 0usize;
    let mut total_opaque_fields: usize = 0;
    let mut opaque_fields_truncated = false;

    if limits.max_subrecords == 0 && !body.is_empty() {
        return Err(subrecord_limit(0));
    }
    let body_end = base_offset.checked_add(body.len() as u64);
    for sub_res in view.subrecords() {
        let sub = sub_res.map_err(|err| {
            TypedInspectError::new(
                TypedInspectErrorKind::MalformedSubrecordFraming { offset: err.offset },
                format!("malformed subrecord framing: {err}"),
            )
        })?;

        total_subrecords += 1;
        if total_subrecords == limits.max_subrecords && sub.data_span.checked_end() != body_end {
            return Err(subrecord_limit(limits.max_subrecords));
        }

        let raw_bytes = sub.data_span.slice(base_offset, body).map_err(|err| {
            TypedInspectError::new(
                TypedInspectErrorKind::MalformedSubrecordFraming { offset: err.offset },
                format!("subrecord payload out of bounds: {err}"),
            )
        })?;

        let offset = if is_compressed {
            TypedFieldOffset::DecodedBody(sub.data_span.offset)
        } else {
            TypedFieldOffset::SourceFile(sub.data_span.offset)
        };
        let framing = TypedFieldFraming {
            subrecord_index: sub.index,
            tag: sub.tag,
            offset,
            data_len: sub.data_span.len,
            extended_size: matches!(sub.size_kind, SubrecordSizeKind::Extended { .. }),
        };

        if sub.tag == FOURCC_EDID && record_type != FOURCC_DOBJ {
            if edid_source.is_some() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag: FOURCC_EDID,
                        subrecord_index: sub.index,
                        offset: sub.header_span.offset,
                    },
                    "duplicate EDID subrecord",
                ));
            }
            edid_source = Some((framing, raw_bytes));
        } else if (record_type == FOURCC_GMST && sub.tag == crate::FOURCC_DATA)
            || (record_type == FOURCC_DOBJ && sub.tag == FOURCC_DNAM)
        {
            if data_source
                .replace((framing, raw_bytes, sub.data_span.offset))
                .is_some()
            {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag: sub.tag,
                        subrecord_index: sub.index,
                        offset: sub.header_span.offset,
                    },
                    format!("duplicate {} subrecord in {record_type}", sub.tag),
                ));
            }
        } else if record_type == FOURCC_GLOB && sub.tag == FOURCC_FLTV {
            if fltv.is_some() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag: FOURCC_FLTV,
                        subrecord_index: sub.index,
                        offset: sub.header_span.offset,
                    },
                    "duplicate FLTV subrecord in GLOB",
                ));
            }
            let raw_bits = decode_u32_le_exact(framing, raw_bytes, sub.data_span.offset)?;
            fltv = Some(TypedFloatBits { framing, raw_bits });
        } else if record_type == FOURCC_KYWD && sub.tag == FOURCC_CNAM {
            if cnam.is_some() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag: FOURCC_CNAM,
                        subrecord_index: sub.index,
                        offset: sub.header_span.offset,
                    },
                    "duplicate CNAM subrecord in KYWD",
                ));
            }
            let raw_u32 = decode_u32_le_exact(framing, raw_bytes, sub.data_span.offset)?;
            cnam = Some(TypedRawU32 { framing, raw_u32 });
        } else if record_type == FOURCC_KYWD && sub.tag == FOURCC_TNAM {
            if tnam.is_some() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag: FOURCC_TNAM,
                        subrecord_index: sub.index,
                        offset: sub.header_span.offset,
                    },
                    "duplicate TNAM subrecord in KYWD",
                ));
            }
            let raw_u32 = decode_u32_le_exact(framing, raw_bytes, sub.data_span.offset)?;
            tnam = Some(TypedRawU32 { framing, raw_u32 });
        } else {
            total_opaque_fields += 1;
            if opaque_count < limits.max_opaque_fields.min(MAX_TYPED_OPAQUE_FIELDS) {
                opaque_pending[opaque_count] = Some(TypedOpaqueField { framing });
                opaque_count += 1;
            } else {
                opaque_fields_truncated = true;
            }
        }
    }

    let edid_len = edid_source.map_or(0, |(_, bytes)| bytes.len());
    if edid_len > limits.max_edid_bytes {
        return Err(edid_budget_error(edid_len, limits.max_edid_bytes));
    }
    let opaque_bytes = opaque_count * std::mem::size_of::<TypedOpaqueField>();
    check_result_budget(
        edid_len.saturating_add(opaque_bytes),
        limits.max_result_bytes,
    )?;
    let edid = edid_source
        .map(|(framing, bytes)| decode_edid(framing, bytes, limits.max_edid_bytes))
        .transpose()?;
    let edid_capacity = edid.as_ref().map_or(0, TypedEditorId::allocated_bytes);
    check_result_budget(
        edid_capacity.saturating_add(opaque_bytes),
        limits.max_result_bytes,
    )?;
    let mut opaque_fields = Vec::new();
    opaque_fields.try_reserve_exact(opaque_count).map_err(|_| {
        result_budget_error(
            edid_capacity.saturating_add(opaque_bytes),
            limits.max_result_bytes,
        )
    })?;
    check_result_budget(
        edid_capacity
            .saturating_add(opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>()),
        limits.max_result_bytes,
    )?;
    opaque_fields.extend(opaque_pending.into_iter().take(opaque_count).flatten());

    let fields = if record_type == FOURCC_DOBJ {
        let used = opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>();
        let dnam = data_source
            .map(|(frame, bytes, offset)| {
                crate::DobjDnam::decode(frame, bytes, offset, used, limits.max_result_bytes)
            })
            .transpose()?;
        TypedRecordKind::DobjV131(crate::DobjV131Fields { dnam })
    } else if record_type == FOURCC_GMST {
        let data = data_source
            .map(|(framing, bytes, offset)| {
                use crate::GmstData;
                let prefix = edid
                    .as_ref()
                    .filter(|e| {
                        e.nul_terminated()
                            && !e.has_interior_nul()
                            && e.text_len() > 1
                            && e.text_bytes().is_ascii()
                    })
                    .map(|e| e.text_bytes()[0]);
                let bits = || decode_u32_le_exact(framing, bytes, offset);
                Ok(match prefix {
                    Some(b'f') => GmstData::Float(TypedFloatBits {
                        framing,
                        raw_bits: bits()?,
                    }),
                    Some(b'i') => GmstData::IntegerI(TypedRawU32 {
                        framing,
                        raw_u32: bits()?,
                    }),
                    Some(b'u') => GmstData::IntegerU(TypedRawU32 {
                        framing,
                        raw_u32: bits()?,
                    }),
                    _ => {
                        let used = edid_capacity.saturating_add(
                            opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>(),
                        );
                        let requested = used.saturating_add(bytes.len());
                        check_result_budget(requested, limits.max_result_bytes)?;
                        let mut raw = Vec::new();
                        raw.try_reserve_exact(bytes.len())
                            .map_err(|_| result_budget_error(requested, limits.max_result_bytes))?;
                        check_result_budget(
                            used.saturating_add(raw.capacity()),
                            limits.max_result_bytes,
                        )?;
                        raw.extend_from_slice(bytes);
                        GmstData::Unsupported { framing, raw }
                    }
                })
            })
            .transpose()?;
        TypedRecordKind::GmstV131(crate::GmstV131Fields { edid, data })
    } else if record_type == FOURCC_GLOB {
        TypedRecordKind::GlobV131(GlobV131Fields { edid, fltv })
    } else {
        TypedRecordKind::KywdV131(KywdV131Fields { edid, cnam, tnam })
    };

    Ok(TypedRecordInspectOutput {
        record_type,
        internal_version: header.internal_version,
        is_compressed,
        decoded_body_bytes: body.len() as u64,
        total_subrecords,
        fields,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
    })
}

fn subrecord_limit(limit: usize) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::SubrecordCountLimitExceeded { limit },
        format!("record body exceeds {limit} subrecords"),
    )
}

pub(crate) fn result_budget_error(
    requested_bytes: usize,
    budget_bytes: usize,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        format!("typed result requires {requested_bytes} dynamic bytes; {budget_bytes} available"),
    )
}

pub(crate) fn check_result_budget(
    requested: usize,
    budget: usize,
) -> Result<(), TypedInspectError> {
    if requested > budget {
        Err(result_budget_error(requested, budget))
    } else {
        Ok(())
    }
}

fn edid_budget_error(requested_bytes: usize, budget_bytes: usize) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        format!("EDID length {requested_bytes} bytes exceeds limit {budget_bytes} bytes"),
    )
}

fn decode_edid(
    framing: TypedFieldFraming,
    raw_bytes: &[u8],
    max_edid_bytes: usize,
) -> Result<TypedEditorId, TypedInspectError> {
    if raw_bytes.len() > max_edid_bytes {
        return Err(edid_budget_error(raw_bytes.len(), max_edid_bytes));
    }
    let parsed = parse_editor_id(raw_bytes);
    let utf8_valid = std::str::from_utf8(parsed.text_bytes).is_ok();
    let mut owned = Vec::new();
    owned.try_reserve_exact(raw_bytes.len()).map_err(|_| {
        TypedInspectError::new(
            TypedInspectErrorKind::EdidBudgetExceeded {
                requested_bytes: raw_bytes.len(),
                budget_bytes: max_edid_bytes,
            },
            "failed to allocate EDID buffer",
        )
    })?;
    owned.extend_from_slice(raw_bytes);
    Ok(TypedEditorId {
        framing,
        raw_bytes: owned,
        text_len: parsed.text_bytes.len(),
        nul_terminated: parsed.nul_terminated,
        has_interior_nul: parsed.has_interior_nul,
        utf8_valid,
    })
}

fn decode_u32_le_exact(
    framing: TypedFieldFraming,
    raw_bytes: &[u8],
    data_offset: u64,
) -> Result<u32, TypedInspectError> {
    if raw_bytes.len() != 4 {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::WrongFieldWidth {
                tag: framing.tag,
                subrecord_index: framing.subrecord_index,
                expected: 4,
                actual: framing.data_len,
                offset: data_offset,
            },
            format!(
                "{} subrecord width {} bytes does not match verified 4-byte framing",
                framing.tag, framing.data_len
            ),
        ));
    }
    Ok(u32::from_le_bytes([
        raw_bytes[0],
        raw_bytes[1],
        raw_bytes[2],
        raw_bytes[3],
    ]))
}

fn map_decode_error(err: DecodeError) -> TypedInspectError {
    let detail = err.to_string();
    let kind = match err.kind {
        DecodeErrorKind::OutputBudgetExceeded { requested, limit }
        | DecodeErrorKind::CompressedStreamBudgetExceeded { requested, limit } => {
            TypedInspectErrorKind::BodyBudgetExceeded {
                requested_bytes: requested,
                budget_bytes: limit,
            }
        }
        DecodeErrorKind::SubrecordValidationFailed(fmt_err) => {
            TypedInspectErrorKind::MalformedSubrecordFraming {
                offset: fmt_err.offset,
            }
        }
        DecodeErrorKind::SourceBindingMismatch { .. }
        | DecodeErrorKind::SourceLengthMismatch { .. }
        | DecodeErrorKind::HeaderMismatch { .. }
        | DecodeErrorKind::EnvelopeMismatch { .. }
        | DecodeErrorKind::EnvelopeOutOfBounds { .. } => TypedInspectErrorKind::SourceMismatch,
        _ => TypedInspectErrorKind::DecodeFailed { offset: err.offset },
    };
    TypedInspectError::new(kind, detail)
}
