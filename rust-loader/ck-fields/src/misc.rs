use std::mem::size_of;

use ck_format::{FourCc, RecordHeader};

use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_DATA, FOURCC_EDID,
    FOURCC_OBND, MAX_TYPED_OPAQUE_FIELDS,
};

pub const FOURCC_MISC: FourCc = FourCc(*b"MISC");

pub const MISC_OBND_BYTES: usize = 12;
pub const MISC_DATA_BYTES: usize = 8;
pub const MISC_SUPPORTED_INTERNAL_VERSIONS: [u16; 11] =
    [86, 111, 112, 119, 120, 126, 127, 128, 129, 130, 131];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiscRawBytes<const N: usize> {
    pub framing: TypedFieldFraming,
    raw_bytes: [u8; N],
}

impl<const N: usize> MiscRawBytes<N> {
    pub const fn raw_bytes(&self) -> &[u8; N] {
        &self.raw_bytes
    }

    pub const fn len(&self) -> usize {
        N
    }

    pub const fn is_empty(&self) -> bool {
        N == 0
    }

    pub(crate) fn decode(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
    ) -> Result<Self, TypedInspectError> {
        let Ok(raw_bytes): Result<[u8; N], _> = bytes.try_into() else {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag: framing.tag,
                    subrecord_index: framing.subrecord_index,
                    expected: N as u64,
                    actual: framing.data_len,
                    offset,
                },
                format!(
                    "{} subrecord width {} bytes does not match verified {}-byte MISC framing",
                    framing.tag, framing.data_len, N
                ),
            ));
        };
        Ok(Self { framing, raw_bytes })
    }
}

pub type MiscObnd = MiscRawBytes<MISC_OBND_BYTES>;
pub type MiscData = MiscRawBytes<MISC_DATA_BYTES>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct MiscInner {
    edid: TypedEditorId,
    obnd: MiscObnd,
    data: MiscData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MiscFields {
    inner: Box<[MiscInner; 1]>,
}

pub type MiscV131Fields = MiscFields;

impl MiscFields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.inner[0].edid
    }

    pub fn obnd(&self) -> &MiscObnd {
        &self.inner[0].obnd
    }

    pub fn data(&self) -> &MiscData {
        &self.inner[0].data
    }

    pub fn allocated_bytes(&self) -> usize {
        size_of::<MiscInner>().saturating_add(self.inner[0].edid.allocated_bytes())
    }
}

#[derive(Default)]
pub(crate) struct MiscAccumulator<'a> {
    edid: Option<(TypedFieldFraming, u64, &'a [u8])>,
    obnd: Option<(MiscObnd, u64)>,
    data: Option<(MiscData, u64)>,
}

impl<'a> MiscAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        internal_version: u16,
        framing: TypedFieldFraming,
        header_offset: u64,
        data_offset: u64,
        raw_bytes: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let is_selected = matches!(framing.tag, FOURCC_EDID | FOURCC_OBND | FOURCC_DATA);
        if !is_selected {
            return Ok(false);
        }
        if framing.extended_size {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedMiscLayout {
                    tag: framing.tag,
                    subrecord_index: Some(framing.subrecord_index),
                    offset: Some(header_offset),
                    reason: "extended_size_not_supported",
                },
                format!(
                    "MISC v{internal_version} does not support XXXX extended size on selected {} subrecord",
                    framing.tag
                ),
            ));
        }
        match framing.tag {
            FOURCC_EDID => {
                if self.edid.is_some() {
                    return Err(duplicate_misc(
                        FOURCC_EDID,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.edid = Some((framing, header_offset, raw_bytes));
            }
            FOURCC_OBND => {
                if self.obnd.is_some() {
                    return Err(duplicate_misc(
                        FOURCC_OBND,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.obnd = Some((
                    MiscObnd::decode(framing, raw_bytes, data_offset)?,
                    header_offset,
                ));
            }
            FOURCC_DATA => {
                if self.data.is_some() {
                    return Err(duplicate_misc(
                        FOURCC_DATA,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.data = Some((
                    MiscData::decode(framing, raw_bytes, data_offset)?,
                    header_offset,
                ));
            }
            _ => unreachable!(),
        }
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish(
        self,
        opaque_pending: [Option<TypedOpaqueField>; MAX_TYPED_OPAQUE_FIELDS],
        opaque_count: usize,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
        header: RecordHeader,
        is_compressed: bool,
        decoded_body_bytes: u64,
        total_subrecords: usize,
        limits: TypedInspectLimits,
    ) -> Result<TypedRecordInspectOutput, TypedInspectError> {
        let ver = header.internal_version;
        let Some((edid_framing, edid_hdr, edid_bytes)) = self.edid else {
            return Err(missing_misc(FOURCC_EDID, ver));
        };
        let Some((obnd, obnd_hdr)) = self.obnd else {
            return Err(missing_misc(FOURCC_OBND, ver));
        };
        let Some((data, data_hdr)) = self.data else {
            return Err(missing_misc(FOURCC_DATA, ver));
        };

        let mut slots = [
            (edid_framing.subrecord_index, FOURCC_EDID, edid_hdr),
            (obnd.framing.subrecord_index, FOURCC_OBND, obnd_hdr),
            (data.framing.subrecord_index, FOURCC_DATA, data_hdr),
        ];
        let expected = [FOURCC_EDID, FOURCC_OBND, FOURCC_DATA];
        slots.sort_unstable_by_key(|(idx, _, _)| *idx);
        for i in 0..expected.len() {
            let (actual_idx, actual_tag, actual_hdr) = slots[i];
            if actual_tag != expected[i] {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::UnsupportedMiscLayout {
                        tag: actual_tag,
                        subrecord_index: Some(actual_idx),
                        offset: Some(actual_hdr),
                        reason: "unexpected_subrecord_order",
                    },
                    format!(
                        "MISC v{ver} expected {} in relative order, found {} at subrecord index {}",
                        expected[i], actual_tag, actual_idx
                    ),
                ));
            }
        }
        if slots[0].0 != 0 {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedMiscLayout {
                    tag: FOURCC_EDID,
                    subrecord_index: Some(slots[0].0),
                    offset: Some(slots[0].2),
                    reason: "unexpected_subrecord_order",
                },
                format!(
                    "MISC v{ver} requires EDID at subrecord index 0, found index {}",
                    slots[0].0
                ),
            ));
        }

        if edid_bytes.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(edid_bytes.len(), limits.max_edid_bytes));
        }
        if !matches!(edid_bytes.split_last(), Some((&0, body)) if !body.contains(&0)) {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedMiscLayout {
                    tag: FOURCC_EDID,
                    subrecord_index: Some(edid_framing.subrecord_index),
                    offset: Some(edid_hdr),
                    reason: "invalid_edid_termination",
                },
                format!(
                    "MISC v{ver} requires exactly one trailing NUL and no interior NUL in EDID"
                ),
            ));
        }
        let inner_alloc = size_of::<MiscInner>();
        let opaque_bytes = opaque_count.saturating_mul(size_of::<TypedOpaqueField>());
        let est_total = edid_bytes
            .len()
            .saturating_add(opaque_bytes)
            .saturating_add(inner_alloc);
        check_result_budget(est_total, limits.max_result_bytes)?;

        let edid = decode_edid(edid_framing, edid_bytes, limits.max_edid_bytes)?;
        let edid_cap = edid.allocated_bytes();
        check_result_budget(
            edid_cap
                .saturating_add(opaque_bytes)
                .saturating_add(inner_alloc),
            limits.max_result_bytes,
        )?;

        let mut opaque_fields = Vec::new();
        opaque_fields.try_reserve_exact(opaque_count).map_err(|_| {
            result_budget_error(
                edid_cap
                    .saturating_add(opaque_bytes)
                    .saturating_add(inner_alloc),
                limits.max_result_bytes,
            )
        })?;
        let opaque_cap_bytes = opaque_fields
            .capacity()
            .saturating_mul(size_of::<TypedOpaqueField>());
        let requested_inner = edid_cap
            .saturating_add(opaque_cap_bytes)
            .saturating_add(inner_alloc);
        check_result_budget(requested_inner, limits.max_result_bytes)?;
        opaque_fields.extend(opaque_pending.into_iter().take(opaque_count).flatten());

        let mut owned = Vec::new();
        owned
            .try_reserve_exact(1)
            .map_err(|_| result_budget_error(requested_inner, limits.max_result_bytes))?;
        let actual_inner_cap = owned.capacity().saturating_mul(inner_alloc);
        check_result_budget(
            edid_cap
                .saturating_add(opaque_cap_bytes)
                .saturating_add(actual_inner_cap),
            limits.max_result_bytes,
        )?;
        owned.push(MiscInner { edid, obnd, data });
        let inner: Box<[MiscInner; 1]> = owned
            .into_boxed_slice()
            .try_into()
            .map_err(|_| result_budget_error(requested_inner, limits.max_result_bytes))?;
        let misc_fields = MiscFields { inner };
        let fields = if ver == crate::FALLOUT4_INTERNAL_VERSION {
            TypedRecordKind::MiscV131(misc_fields)
        } else {
            TypedRecordKind::MiscLegacy(misc_fields)
        };

        Ok(TypedRecordInspectOutput {
            record_type: header.record_type,
            internal_version: ver,
            is_compressed,
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        })
    }
}

fn duplicate_misc(tag: FourCc, subrecord_index: usize, offset: u64) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index,
            offset,
        },
        format!("duplicate {tag} subrecord in MISC"),
    )
}

fn missing_misc(tag: FourCc, version: u16) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedMiscLayout {
            tag,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        },
        format!("MISC v{version} missing required {tag} subrecord"),
    )
}
