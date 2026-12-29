use std::mem::size_of;

use ck_format::{FourCc, RecordHeader};

use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_DNAM, FOURCC_EDID,
    FOURCC_OBND, MAX_TYPED_OPAQUE_FIELDS,
};

pub const FOURCC_STAT: FourCc = FourCc(*b"STAT");

pub const STAT_OBND_BYTES: usize = 12;
pub const STAT_DNAM_BYTES: usize = 16;
pub const STAT_DNAM8_BYTES: usize = 8;
pub const FOURCC_MODL: FourCc = FourCc(*b"MODL");

pub const STAT_DNAM8_INTERNAL_VERSIONS: [u16; 18] = [
    25, 34, 35, 41, 57, 59, 60, 63, 71, 76, 84, 87, 90, 98, 99, 100, 105, 106,
];
pub const STAT_DNAM16_LEGACY_INTERNAL_VERSIONS: [u16; 14] = [
    108, 109, 111, 118, 119, 120, 122, 124, 125, 126, 127, 128, 129, 130,
];
pub const STAT_SUPPORTED_INTERNAL_VERSIONS: [u16; 33] = [
    25, 34, 35, 41, 57, 59, 60, 63, 71, 76, 84, 87, 90, 98, 99, 100, 105, 106, 108, 109, 111, 118,
    119, 120, 122, 124, 125, 126, 127, 128, 129, 130, 131,
];

pub const fn stat_dnam_width(internal_version: u16) -> Option<usize> {
    match internal_version {
        25 | 34 | 35 | 41 | 57 | 59 | 60 | 63 | 71 | 76 | 84 | 87 | 90 | 98 | 99 | 100 | 105
        | 106 => Some(STAT_DNAM8_BYTES),
        108 | 109 | 111 | 118 | 119 | 120 | 122 | 124 | 125 | 126 | 127 | 128 | 129 | 130 | 131 => {
            Some(STAT_DNAM_BYTES)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatRawBytes<const N: usize> {
    pub framing: TypedFieldFraming,
    raw_bytes: [u8; N],
}

impl<const N: usize> StatRawBytes<N> {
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
                    "{} subrecord width {} bytes does not match verified {}-byte STAT framing",
                    framing.tag, framing.data_len, N
                ),
            ));
        };
        Ok(Self { framing, raw_bytes })
    }
}

pub type StatObnd = StatRawBytes<STAT_OBND_BYTES>;
pub type StatDnam = StatRawBytes<STAT_DNAM_BYTES>;
pub type StatDnam8 = StatRawBytes<STAT_DNAM8_BYTES>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatLegacyDnam {
    Bytes8(StatDnam8),
    Bytes16(StatDnam),
}

impl StatLegacyDnam {
    pub const fn framing(&self) -> TypedFieldFraming {
        match self {
            Self::Bytes8(v) => v.framing,
            Self::Bytes16(v) => v.framing,
        }
    }

    pub const fn raw_bytes(&self) -> &[u8] {
        match self {
            Self::Bytes8(v) => v.raw_bytes().as_slice(),
            Self::Bytes16(v) => v.raw_bytes().as_slice(),
        }
    }

    pub const fn len(&self) -> usize {
        match self {
            Self::Bytes8(_) => STAT_DNAM8_BYTES,
            Self::Bytes16(_) => STAT_DNAM_BYTES,
        }
    }

    pub const fn is_empty(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatModl {
    pub framing: TypedFieldFraming,
    raw_bytes: Vec<u8>,
}

impl StatModl {
    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw_bytes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StatInner {
    edid: Option<TypedEditorId>,
    obnd: StatObnd,
    modl: Option<StatModl>,
    dnam: StatDnam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatV131Fields {
    inner: Box<[StatInner; 1]>,
}

impl StatV131Fields {
    pub fn edid(&self) -> Option<&TypedEditorId> {
        self.inner[0].edid.as_ref()
    }

    pub fn obnd(&self) -> &StatObnd {
        &self.inner[0].obnd
    }

    pub fn modl(&self) -> Option<&StatModl> {
        self.inner[0].modl.as_ref()
    }

    pub fn dnam(&self) -> &StatDnam {
        &self.inner[0].dnam
    }

    pub fn allocated_bytes(&self) -> usize {
        size_of::<StatInner>()
            + self.edid().map_or(0, TypedEditorId::allocated_bytes)
            + self.modl().map_or(0, |m| m.raw_bytes.capacity())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StatLegacyInner {
    edid: TypedEditorId,
    obnd: StatObnd,
    modl: Option<StatModl>,
    dnam: StatLegacyDnam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatLegacyFields {
    inner: Box<[StatLegacyInner; 1]>,
}

impl StatLegacyFields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.inner[0].edid
    }

    pub fn obnd(&self) -> &StatObnd {
        &self.inner[0].obnd
    }

    pub fn modl(&self) -> Option<&StatModl> {
        self.inner[0].modl.as_ref()
    }

    pub fn dnam(&self) -> &StatLegacyDnam {
        &self.inner[0].dnam
    }

    pub fn allocated_bytes(&self) -> usize {
        size_of::<StatLegacyInner>()
            + self.inner[0].edid.allocated_bytes()
            + self.modl().map_or(0, |m| m.raw_bytes.capacity())
    }
}

#[derive(Default)]
pub(crate) struct StatAccumulator<'a> {
    edid: Option<(TypedFieldFraming, &'a [u8])>,
    obnd: Option<StatObnd>,
    modl: Option<(TypedFieldFraming, &'a [u8])>,
    dnam: Option<StatLegacyDnam>,
}

impl<'a> StatAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        internal_version: u16,
        framing: TypedFieldFraming,
        header_offset: u64,
        data_offset: u64,
        raw_bytes: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let tag = framing.tag;
        let index = framing.subrecord_index;
        let (duplicate, misplaced) = match tag {
            FOURCC_EDID => (self.edid.is_some(), index != 0),
            FOURCC_OBND => (
                self.obnd.is_some(),
                self.modl.is_some() || self.dnam.is_some(),
            ),
            FOURCC_MODL => (self.modl.is_some(), self.dnam.is_some()),
            FOURCC_DNAM => (self.dnam.is_some(), false),
            _ => return Ok(false),
        };
        let layout = |reason| {
            TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedStatLayout {
                    tag,
                    subrecord_index: Some(index),
                    offset: Some(header_offset),
                    reason,
                },
                format!("STAT v{internal_version} {tag} at subrecord index {index}: {reason}"),
            )
        };
        if framing.extended_size {
            return Err(layout("extended_size_not_supported"));
        }
        if duplicate {
            return Err(duplicate_stat(tag, index, header_offset));
        }
        if misplaced {
            return Err(layout("unexpected_subrecord_order"));
        }
        match tag {
            FOURCC_EDID | FOURCC_MODL => {
                if !matches!(raw_bytes.split_last(), Some((&0, body)) if !body.contains(&0)) {
                    return Err(layout(if tag == FOURCC_EDID {
                        "invalid_edid_termination"
                    } else {
                        "invalid_modl_termination"
                    }));
                }
                let slot = if tag == FOURCC_EDID {
                    &mut self.edid
                } else {
                    &mut self.modl
                };
                *slot = Some((framing, raw_bytes));
            }
            FOURCC_OBND => self.obnd = Some(StatObnd::decode(framing, raw_bytes, data_offset)?),
            FOURCC_DNAM => {
                self.dnam = Some(
                    if stat_dnam_width(internal_version) == Some(STAT_DNAM8_BYTES) {
                        StatLegacyDnam::Bytes8(StatDnam8::decode(framing, raw_bytes, data_offset)?)
                    } else {
                        StatLegacyDnam::Bytes16(StatDnam::decode(framing, raw_bytes, data_offset)?)
                    },
                );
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
        let is_v131 = ver == crate::FALLOUT4_INTERNAL_VERSION;

        if !is_v131 && self.edid.is_none() {
            return Err(missing_stat(FOURCC_EDID, ver));
        }
        let obnd = self.obnd.ok_or_else(|| missing_stat(FOURCC_OBND, ver))?;
        let dnam = self.dnam.ok_or_else(|| missing_stat(FOURCC_DNAM, ver))?;
        let edid_len = self.edid.map_or(0, |(_, b)| b.len());
        if edid_len > limits.max_edid_bytes {
            return Err(edid_budget_error(edid_len, limits.max_edid_bytes));
        }
        let modl_len = self.modl.map_or(0, |(_, b)| b.len());
        let inner_alloc = if is_v131 {
            size_of::<StatInner>()
        } else {
            size_of::<StatLegacyInner>()
        };
        let opaque_bytes = opaque_count * size_of::<TypedOpaqueField>();
        let budget = limits.max_result_bytes;
        let minimum = inner_alloc + opaque_bytes + edid_len + modl_len;
        check_result_budget(minimum, budget)?;
        let edid = self
            .edid
            .map(|(framing, b)| decode_edid(framing, b, limits.max_edid_bytes))
            .transpose()?;
        let edid_cap = edid.as_ref().map_or(0, TypedEditorId::allocated_bytes);
        let requested = inner_alloc + opaque_bytes + edid_cap + modl_len;
        check_result_budget(requested, budget)?;
        let modl = if let Some((framing, b)) = self.modl {
            let mut raw_bytes = Vec::new();
            raw_bytes
                .try_reserve_exact(b.len())
                .map_err(|_| result_budget_error(requested, budget))?;
            check_result_budget(
                inner_alloc + opaque_bytes + edid_cap + raw_bytes.capacity(),
                budget,
            )?;
            raw_bytes.extend_from_slice(b);
            Some(StatModl { framing, raw_bytes })
        } else {
            None
        };
        let dynamic = edid_cap + modl.as_ref().map_or(0, |m| m.raw_bytes.capacity());
        let mut opaque_fields = Vec::new();
        opaque_fields
            .try_reserve_exact(opaque_count)
            .map_err(|_| result_budget_error(dynamic + inner_alloc + opaque_bytes, budget))?;
        let retained = dynamic + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
        check_result_budget(retained + inner_alloc, budget)?;
        opaque_fields.extend(opaque_pending.into_iter().take(opaque_count).flatten());
        let fields = if is_v131 {
            let StatLegacyDnam::Bytes16(dnam) = dnam else {
                unreachable!();
            };
            let mut owned = Vec::new();
            owned
                .try_reserve_exact(1)
                .map_err(|_| result_budget_error(retained + inner_alloc, budget))?;
            check_result_budget(retained + owned.capacity() * inner_alloc, budget)?;
            owned.push(StatInner {
                edid,
                obnd,
                modl,
                dnam,
            });
            let inner = owned
                .into_boxed_slice()
                .try_into()
                .map_err(|_| result_budget_error(retained + inner_alloc, budget))?;
            TypedRecordKind::StatV131(StatV131Fields { inner })
        } else {
            let Some(edid) = edid else {
                unreachable!();
            };
            let mut owned = Vec::new();
            owned
                .try_reserve_exact(1)
                .map_err(|_| result_budget_error(retained + inner_alloc, budget))?;
            check_result_budget(retained + owned.capacity() * inner_alloc, budget)?;
            owned.push(StatLegacyInner {
                edid,
                obnd,
                modl,
                dnam,
            });
            let inner = owned
                .into_boxed_slice()
                .try_into()
                .map_err(|_| result_budget_error(retained + inner_alloc, budget))?;
            TypedRecordKind::StatLegacy(StatLegacyFields { inner })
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

fn duplicate_stat(tag: FourCc, subrecord_index: usize, offset: u64) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index,
            offset,
        },
        format!("duplicate {tag} subrecord in STAT"),
    )
}

fn missing_stat(tag: FourCc, version: u16) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedStatLayout {
            tag,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        },
        format!("STAT v{version} missing required {tag} subrecord"),
    )
}
