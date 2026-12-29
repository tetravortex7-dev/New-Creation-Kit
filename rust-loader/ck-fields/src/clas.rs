use std::mem::size_of;

use ck_format::FourCc;

use crate::typed_inspect::{
    check_result_budget, decode_edid, decode_u32_le_exact, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedRawU32, FOURCC_DATA, FOURCC_EDID,
};

pub const FOURCC_CLAS: FourCc = FourCc(*b"CLAS");
pub const FOURCC_FULL: FourCc = FourCc(*b"FULL");
pub const FOURCC_DESC: FourCc = FourCc(*b"DESC");
pub const FOURCC_PRPS: FourCc = FourCc(*b"PRPS");
pub const CLAS_DATA_BYTES: usize = 8;
pub const CLAS_PRPS_LEN_56: usize = 56;
pub const CLAS_PRPS_LEN_64: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
enum ClasPrpsBytes {
    Len56([u8; CLAS_PRPS_LEN_56]),
    Len64([u8; CLAS_PRPS_LEN_64]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClasPrps {
    pub framing: TypedFieldFraming,
    raw_bytes: Box<[ClasPrpsBytes; 1]>,
}

impl ClasPrps {
    pub const fn allocated_bytes(&self) -> usize {
        size_of::<ClasPrpsBytes>()
    }

    pub fn raw_bytes(&self) -> &[u8] {
        match &self.raw_bytes[0] {
            ClasPrpsBytes::Len56(bytes) => bytes,
            ClasPrpsBytes::Len64(bytes) => bytes,
        }
    }

    pub fn len(&self) -> usize {
        self.raw_bytes().len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub(crate) fn check_width(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
    ) -> Result<(), TypedInspectError> {
        if bytes.len() != CLAS_PRPS_LEN_56 && bytes.len() != CLAS_PRPS_LEN_64 {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag: framing.tag,
                    subrecord_index: framing.subrecord_index,
                    expected: CLAS_PRPS_LEN_56 as u64,
                    actual: framing.data_len,
                    offset,
                },
                format!(
                    "PRPS subrecord width {} bytes does not match verified {}- or {}-byte CLAS framing",
                    framing.data_len, CLAS_PRPS_LEN_56, CLAS_PRPS_LEN_64
                ),
            ));
        }
        Ok(())
    }

    pub(crate) fn decode(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
        used: usize,
        limit: usize,
    ) -> Result<Self, TypedInspectError> {
        Self::check_width(framing, bytes, offset)?;
        let alloc_bytes = size_of::<ClasPrpsBytes>();
        let requested = used.saturating_add(alloc_bytes);
        check_result_budget(requested, limit)?;
        let value = if bytes.len() == CLAS_PRPS_LEN_56 {
            let mut arr = [0u8; CLAS_PRPS_LEN_56];
            arr.copy_from_slice(bytes);
            ClasPrpsBytes::Len56(arr)
        } else {
            let mut arr = [0u8; CLAS_PRPS_LEN_64];
            arr.copy_from_slice(bytes);
            ClasPrpsBytes::Len64(arr)
        };
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(1)
            .map_err(|_| result_budget_error(requested, limit))?;
        check_result_budget(
            used.saturating_add(owned.capacity().saturating_mul(alloc_bytes)),
            limit,
        )?;
        owned.push(value);
        let raw_bytes: Box<[ClasPrpsBytes; 1]> = owned
            .into_boxed_slice()
            .try_into()
            .map_err(|_| result_budget_error(requested, limit))?;
        Ok(Self { framing, raw_bytes })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClasData {
    pub framing: TypedFieldFraming,
    raw_bytes: [u8; CLAS_DATA_BYTES],
}

impl ClasData {
    pub const fn raw_bytes(&self) -> &[u8; CLAS_DATA_BYTES] {
        &self.raw_bytes
    }

    pub(crate) fn decode(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
    ) -> Result<Self, TypedInspectError> {
        let Ok(raw_bytes): Result<[u8; CLAS_DATA_BYTES], _> = bytes.try_into() else {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag: framing.tag,
                    subrecord_index: framing.subrecord_index,
                    expected: CLAS_DATA_BYTES as u64,
                    actual: framing.data_len,
                    offset,
                },
                format!(
                    "DATA subrecord width {} bytes does not match verified {}-byte CLAS framing",
                    framing.data_len, CLAS_DATA_BYTES
                ),
            ));
        };
        Ok(Self { framing, raw_bytes })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClasV131Fields {
    pub edid: TypedEditorId,
    pub full: Option<TypedRawU32>,
    pub desc: TypedRawU32,
    pub prps: ClasPrps,
    pub data: ClasData,
}

#[derive(Default)]
pub(crate) struct ClasAccumulator<'a> {
    edid: Option<(TypedFieldFraming, u64, &'a [u8])>,
    full: Option<(TypedRawU32, u64)>,
    desc: Option<(TypedRawU32, u64)>,
    prps: Option<(TypedFieldFraming, u64, u64, &'a [u8])>,
    data: Option<(ClasData, u64)>,
}

impl<'a> ClasAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        framing: TypedFieldFraming,
        header_offset: u64,
        data_offset: u64,
        raw_bytes: &'a [u8],
    ) -> Result<(), TypedInspectError> {
        if framing.extended_size {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedClasLayout {
                    tag: framing.tag,
                    subrecord_index: Some(framing.subrecord_index),
                    offset: Some(header_offset),
                    reason: "extended_size_not_supported",
                },
                format!(
                    "CLAS v131 does not support XXXX extended size on {} subrecord",
                    framing.tag
                ),
            ));
        }
        match framing.tag {
            FOURCC_EDID => {
                if self.edid.is_some() {
                    return Err(duplicate_clas(
                        FOURCC_EDID,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.edid = Some((framing, header_offset, raw_bytes));
            }
            FOURCC_FULL => {
                if self.full.is_some() {
                    return Err(duplicate_clas(
                        FOURCC_FULL,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                let raw_u32 = decode_u32_le_exact(framing, raw_bytes, data_offset)?;
                self.full = Some((TypedRawU32 { framing, raw_u32 }, header_offset));
            }
            FOURCC_DESC => {
                if self.desc.is_some() {
                    return Err(duplicate_clas(
                        FOURCC_DESC,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                let raw_u32 = decode_u32_le_exact(framing, raw_bytes, data_offset)?;
                self.desc = Some((TypedRawU32 { framing, raw_u32 }, header_offset));
            }
            FOURCC_PRPS => {
                if self.prps.is_some() {
                    return Err(duplicate_clas(
                        FOURCC_PRPS,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                ClasPrps::check_width(framing, raw_bytes, data_offset)?;
                self.prps = Some((framing, header_offset, data_offset, raw_bytes));
            }
            FOURCC_DATA => {
                if self.data.is_some() {
                    return Err(duplicate_clas(
                        FOURCC_DATA,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                let data = ClasData::decode(framing, raw_bytes, data_offset)?;
                self.data = Some((data, header_offset));
            }
            other => {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::UnsupportedClasLayout {
                        tag: other,
                        subrecord_index: Some(framing.subrecord_index),
                        offset: Some(header_offset),
                        reason: "unexpected_subrecord_tag",
                    },
                    format!("CLAS v131 does not support unverified subrecord {other}"),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn finish(
        self,
        limits: TypedInspectLimits,
    ) -> Result<ClasV131Fields, TypedInspectError> {
        let Some((edid_framing, edid_hdr, edid_bytes)) = self.edid else {
            return Err(missing_clas(FOURCC_EDID));
        };
        let Some((desc, desc_hdr)) = self.desc else {
            return Err(missing_clas(FOURCC_DESC));
        };
        let Some((prps_framing, prps_hdr, prps_data_off, prps_bytes)) = self.prps else {
            return Err(missing_clas(FOURCC_PRPS));
        };
        let Some((data, data_hdr)) = self.data else {
            return Err(missing_clas(FOURCC_DATA));
        };

        let mut slots = [
            (edid_framing.subrecord_index, edid_framing.tag, edid_hdr),
            (desc.framing.subrecord_index, desc.framing.tag, desc_hdr),
            (prps_framing.subrecord_index, prps_framing.tag, prps_hdr),
            (data.framing.subrecord_index, data.framing.tag, data_hdr),
            (usize::MAX, FOURCC_FULL, 0),
        ];
        let (expected_tags, count): ([FourCc; 5], usize) = if let Some((full, full_hdr)) = self.full
        {
            slots[4] = (full.framing.subrecord_index, full.framing.tag, full_hdr);
            (
                [
                    FOURCC_EDID,
                    FOURCC_FULL,
                    FOURCC_DESC,
                    FOURCC_PRPS,
                    FOURCC_DATA,
                ],
                5,
            )
        } else {
            (
                [
                    FOURCC_EDID,
                    FOURCC_DESC,
                    FOURCC_PRPS,
                    FOURCC_DATA,
                    FOURCC_DATA,
                ],
                4,
            )
        };
        slots[..count].sort_unstable_by_key(|(idx, _, _)| *idx);
        for expected_idx in 0..count {
            let (actual_idx, actual_tag, actual_hdr) = slots[expected_idx];
            if actual_idx != expected_idx || actual_tag != expected_tags[expected_idx] {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::UnsupportedClasLayout {
                        tag: actual_tag,
                        subrecord_index: Some(actual_idx),
                        offset: Some(actual_hdr),
                        reason: "unexpected_subrecord_order",
                    },
                    format!(
                        "CLAS v131 expected {} at subrecord index {}, found {}",
                        expected_tags[expected_idx], expected_idx, actual_tag
                    ),
                ));
            }
        }

        if edid_bytes.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(edid_bytes.len(), limits.max_edid_bytes));
        }
        let prps_alloc = size_of::<ClasPrpsBytes>();
        check_result_budget(
            edid_bytes.len().saturating_add(prps_alloc),
            limits.max_result_bytes,
        )?;
        let edid = decode_edid(edid_framing, edid_bytes, limits.max_edid_bytes)?;
        let prps = ClasPrps::decode(
            prps_framing,
            prps_bytes,
            prps_data_off,
            edid.allocated_bytes(),
            limits.max_result_bytes,
        )?;

        Ok(ClasV131Fields {
            edid,
            full: self.full.map(|(f, _)| f),
            desc,
            prps,
            data,
        })
    }
}

fn duplicate_clas(tag: FourCc, subrecord_index: usize, offset: u64) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index,
            offset,
        },
        format!("duplicate {tag} subrecord in CLAS"),
    )
}

fn missing_clas(tag: FourCc) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedClasLayout {
            tag,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        },
        format!("CLAS v131 missing required {tag} subrecord"),
    )
}
