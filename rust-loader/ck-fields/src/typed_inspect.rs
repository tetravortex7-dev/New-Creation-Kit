use std::borrow::Cow;

use ck_decode::{
    DecodeError, DecodeErrorKind, DecodeLimits, DecodedRecordView, DecodedSubrecordLayout,
    RecordDecoder, VerifiedRecordEnvelope, COMPRESSED_PREFIX_SIZE, DEFAULT_STREAM_CHUNK_BYTES,
};
use ck_format::{
    ByteSpan, CompressedEnvelope, FourCc, RecordEvent, RecordHeader, RecordPayload,
    RecordSemantics, SubrecordPolicy, SubrecordSizeKind, UncompressedLayout,
};
use ck_io::MemorySource;

use crate::clas::ClasAccumulator;
use crate::misc::MiscAccumulator;
use crate::npc::NpcAccumulator;
use crate::{acti::ActiAccumulator, FOURCC_ACTI};
use crate::{cont::ContAccumulator, FOURCC_CONT};
use crate::{door::DoorAccumulator, FOURCC_DOOR};
use crate::{furn::FurnAccumulator, FOURCC_FURN};
use crate::{stat::StatAccumulator, FOURCC_STAT};
use crate::{
    RaceData, RaceV131Fields, FALLOUT4_INTERNAL_VERSION, FOURCC_CLAS, FOURCC_EDID, FOURCC_MISC,
    FOURCC_NPC, FOURCC_RACE,
};

pub const FOURCC_FACT: FourCc = FourCc(*b"FACT");
pub const FOURCC_AVIF: FourCc = FourCc(*b"AVIF");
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

mod types;
pub use types::{
    AvifV131Fields, FactFields, FactV131Fields, GlobV131Fields, KywdV131Fields, TypedFieldFraming,
    TypedFieldOffset, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedRecordInspectOutput, TypedRecordKind,
};

pub const fn is_supported_typed_record_type(record_type: FourCc) -> bool {
    matches!(
        record_type,
        FOURCC_GLOB
            | FOURCC_KYWD
            | FOURCC_GMST
            | FOURCC_DOBJ
            | FOURCC_AVIF
            | FOURCC_FACT
            | FOURCC_RACE
            | FOURCC_CLAS
            | FOURCC_NPC
            | FOURCC_MISC
            | FOURCC_FURN
            | FOURCC_CONT
            | FOURCC_ACTI
            | FOURCC_DOOR
            | FOURCC_STAT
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
                "record type {} is not supported by typed GLOB/KYWD/GMST/DOBJ/AVIF/FACT/RACE/CLAS/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN v{} inspector",
                header.record_type, FALLOUT4_INTERNAL_VERSION
            ),
        ));
    }
    if let Some(reason) =
        crate::unsupported_version_reason(header.record_type, header.internal_version)
    {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: header.record_type,
                internal_version: header.internal_version,
                supported_version: FALLOUT4_INTERNAL_VERSION,
                supported_versions: crate::supported_internal_versions(header.record_type),
            },
            format!(
                "record type {} internal version {} is not supported ({})",
                header.record_type, header.internal_version, reason
            ),
        ));
    }
    if header.record_type == FOURCC_CONT && header.is_compressed() {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: FOURCC_CONT,
                subrecord_index: None,
                offset: None,
                reason: "compressed_cont_not_supported",
            },
            format!(
                "CONT v{} compressed record not supported",
                header.internal_version
            ),
        ));
    }
    if header.record_type == FOURCC_FURN && header.is_compressed() {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedFurnLayout {
                tag: FOURCC_FURN,
                subrecord_index: None,
                offset: None,
                reason: "compressed_furn_not_supported",
            },
            format!(
                "FURN v{} compressed record not supported",
                header.internal_version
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

pub fn inspect_typed_record_view(
    view: &DecodedRecordView<'_>,
    limits: TypedInspectLimits,
) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    inspect_view(view, false, limits)
}

mod gmst_data;

fn inspect_view(
    view: &DecodedRecordView<'_>,
    localized: bool,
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
    let mut clas = ClasAccumulator::default();
    let mut npc = NpcAccumulator::default();
    let mut furn = FurnAccumulator::default();
    let mut cont = ContAccumulator::default();
    let mut acti = ActiAccumulator::default();
    let mut door = DoorAccumulator::default();
    let mut stat = StatAccumulator::default();
    let mut misc = MiscAccumulator::default();
    let mut edid_source: Option<(TypedFieldFraming, &[u8])> = None;
    let mut data_source = None;
    let mut fltv: Option<TypedFloatBits> = None;
    let (mut data, mut crgr, mut vend, mut venc) = (None, None, None, None);
    let (mut bod2, mut pnam, mut unam) = (None, None, None);
    let (mut nam0, mut avfl, mut nam1) = (None, None, None);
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

        if record_type == FOURCC_CLAS {
            clas.push(
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?;
            continue;
        }
        let selected = match record_type {
            FOURCC_NPC => Some(npc.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            FOURCC_MISC => Some(misc.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            FOURCC_FURN => Some(furn.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            FOURCC_CONT => Some(cont.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            FOURCC_ACTI => Some(acti.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            FOURCC_DOOR => Some(door.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            FOURCC_STAT => Some(stat.push(
                header.internal_version,
                framing,
                sub.header_span.offset,
                sub.data_span.offset,
                raw_bytes,
            )?),
            _ => None,
        };
        if let Some(selected) = selected {
            if !selected {
                total_opaque_fields += 1;
                if opaque_count < limits.max_opaque_fields.min(MAX_TYPED_OPAQUE_FIELDS) {
                    opaque_pending[opaque_count] = Some(TypedOpaqueField { framing });
                    opaque_count += 1;
                } else {
                    opaque_fields_truncated = true;
                }
            }
            continue;
        }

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
            || (record_type == FOURCC_RACE && sub.tag == crate::FOURCC_DATA)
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
            if record_type == FOURCC_RACE {
                RaceData::check_width(framing, raw_bytes, sub.data_span.offset)?;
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
        } else {
            let slot = match (record_type, &sub.tag.0) {
                (FOURCC_KYWD, b"CNAM") => Some(&mut cnam),
                (FOURCC_KYWD, b"TNAM") => Some(&mut tnam),
                (FOURCC_FACT, b"DATA") => Some(&mut data),
                (FOURCC_FACT, b"CRGR") => Some(&mut crgr),
                (FOURCC_FACT, b"VEND") => Some(&mut vend),
                (FOURCC_FACT, b"VENC") => Some(&mut venc),
                (FOURCC_AVIF, b"NAM0") => Some(&mut nam0),
                (FOURCC_AVIF, b"AVFL") => Some(&mut avfl),
                (FOURCC_AVIF, b"NAM1") => Some(&mut nam1),
                (FOURCC_RACE, b"BOD2") => Some(&mut bod2),
                (FOURCC_RACE, b"PNAM") => Some(&mut pnam),
                (FOURCC_RACE, b"UNAM") => Some(&mut unam),
                _ => None,
            };
            if let Some(slot) = slot {
                if slot.is_some() {
                    return Err(TypedInspectError::new(
                        TypedInspectErrorKind::DuplicateField {
                            tag: sub.tag,
                            subrecord_index: sub.index,
                            offset: sub.header_span.offset,
                        },
                        format!("duplicate {} subrecord in {record_type}", sub.tag),
                    ));
                }
                let raw_u32 = decode_u32_le_exact(framing, raw_bytes, sub.data_span.offset)?;
                *slot = Some(TypedRawU32 { framing, raw_u32 });
                continue;
            }
            total_opaque_fields += 1;
            if opaque_count < limits.max_opaque_fields.min(MAX_TYPED_OPAQUE_FIELDS) {
                opaque_pending[opaque_count] = Some(TypedOpaqueField { framing });
                opaque_count += 1;
            } else {
                opaque_fields_truncated = true;
            }
        }
    }

    if record_type == FOURCC_CLAS {
        let fields = clas.finish(limits)?;
        return Ok(TypedRecordInspectOutput {
            record_type,
            internal_version: header.internal_version,
            is_compressed,
            decoded_body_bytes: body.len() as u64,
            total_subrecords,
            fields: TypedRecordKind::ClasV131(fields),
            opaque_fields: Vec::new(),
            total_opaque_fields: 0,
            opaque_fields_truncated: false,
        });
    }
    if record_type == FOURCC_NPC {
        return npc.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }
    if record_type == FOURCC_FURN {
        return furn.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }
    if record_type == FOURCC_CONT {
        return cont.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }

    if record_type == FOURCC_ACTI {
        return acti.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }

    if record_type == FOURCC_DOOR {
        return door.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }

    if record_type == FOURCC_STAT {
        return stat.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }

    if record_type == FOURCC_MISC {
        return misc.finish(
            opaque_pending,
            opaque_count,
            total_opaque_fields,
            opaque_fields_truncated,
            header,
            is_compressed,
            body.len() as u64,
            total_subrecords,
            limits,
        );
    }

    if record_type == FOURCC_FACT && header.internal_version != FALLOUT4_INTERNAL_VERSION {
        crate::fact::check_layout(
            header.internal_version,
            edid_source.is_some(),
            data.is_some(),
            crgr.is_some(),
            vend.is_some(),
            venc.is_some(),
        )?;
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

    let fields = if record_type == FOURCC_RACE {
        let used = edid_capacity
            .saturating_add(opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>());
        let data = data_source
            .map(|(framing, bytes, offset)| {
                RaceData::decode(framing, bytes, offset, used, limits.max_result_bytes)
            })
            .transpose()?;
        TypedRecordKind::RaceV131(RaceV131Fields {
            edid,
            data,
            bod2,
            pnam,
            unam,
        })
    } else if record_type == FOURCC_FACT {
        let fields = FactFields {
            edid,
            data,
            crgr,
            vend,
            venc,
        };
        if header.internal_version == FALLOUT4_INTERNAL_VERSION {
            TypedRecordKind::FactV131(fields)
        } else {
            TypedRecordKind::FactLegacy(fields)
        }
    } else if record_type == FOURCC_AVIF {
        TypedRecordKind::AvifV131(AvifV131Fields {
            edid,
            nam0,
            avfl,
            nam1,
        })
    } else if record_type == FOURCC_DOBJ {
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
                let used = edid_capacity.saturating_add(
                    opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>(),
                );
                gmst_data::decode(
                    edid.as_ref(),
                    localized,
                    framing,
                    bytes,
                    offset,
                    used,
                    limits.max_result_bytes,
                )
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

mod values;
pub(crate) use values::{decode_edid, decode_u32_le_exact, edid_budget_error};
pub use values::{TypedEditorId, TypedFloatBits, TypedOpaqueField, TypedRawU32};
mod decode_error;
use decode_error::map_decode_error;
