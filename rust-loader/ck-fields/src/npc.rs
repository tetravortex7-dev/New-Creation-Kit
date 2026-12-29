use std::mem::size_of;

use ck_format::{FourCc, RecordHeader};

use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_DATA, FOURCC_DNAM,
    FOURCC_EDID, MAX_TYPED_OPAQUE_FIELDS,
};

pub const FOURCC_NPC: FourCc = FourCc(*b"NPC_");
pub const FOURCC_OBND: FourCc = FourCc(*b"OBND");
pub const FOURCC_ACBS: FourCc = FourCc(*b"ACBS");
pub const FOURCC_AIDT: FourCc = FourCc(*b"AIDT");

pub const NPC_OBND_BYTES: usize = 12;
pub const NPC_ACBS_BYTES: usize = 20;
pub const NPC_AIDT_BYTES: usize = 24;
pub const NPC_DATA_BYTES: usize = 0;
pub const NPC_DNAM_BYTES: usize = 8;
pub const NPC_SUPPORTED_INTERNAL_VERSIONS: [u16; 4] = [127, 129, 130, 131];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpcRawBytes<const N: usize> {
    pub framing: TypedFieldFraming,
    raw_bytes: [u8; N],
}

impl<const N: usize> NpcRawBytes<N> {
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
                    "{} subrecord width {} bytes does not match verified {}-byte NPC_ framing",
                    framing.tag, framing.data_len, N
                ),
            ));
        };
        Ok(Self { framing, raw_bytes })
    }
}

pub type NpcObnd = NpcRawBytes<NPC_OBND_BYTES>;
pub type NpcAcbs = NpcRawBytes<NPC_ACBS_BYTES>;
pub type NpcAidt = NpcRawBytes<NPC_AIDT_BYTES>;
pub type NpcData = NpcRawBytes<NPC_DATA_BYTES>;
pub type NpcDnam = NpcRawBytes<NPC_DNAM_BYTES>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct NpcInner {
    edid: TypedEditorId,
    obnd: NpcObnd,
    acbs: NpcAcbs,
    aidt: NpcAidt,
    data: NpcData,
    dnam: NpcDnam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcFields {
    inner: Box<[NpcInner; 1]>,
}

pub type NpcV131Fields = NpcFields;

impl NpcFields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.inner[0].edid
    }

    pub fn obnd(&self) -> &NpcObnd {
        &self.inner[0].obnd
    }

    pub fn acbs(&self) -> &NpcAcbs {
        &self.inner[0].acbs
    }

    pub fn aidt(&self) -> &NpcAidt {
        &self.inner[0].aidt
    }

    pub fn data(&self) -> &NpcData {
        &self.inner[0].data
    }

    pub fn dnam(&self) -> &NpcDnam {
        &self.inner[0].dnam
    }

    pub fn allocated_bytes(&self) -> usize {
        size_of::<NpcInner>().saturating_add(self.inner[0].edid.allocated_bytes())
    }
}

#[derive(Default)]
pub(crate) struct NpcAccumulator<'a> {
    edid: Option<(TypedFieldFraming, u64, &'a [u8])>,
    obnd: Option<(NpcObnd, u64)>,
    acbs: Option<(NpcAcbs, u64)>,
    aidt: Option<(NpcAidt, u64)>,
    data: Option<(NpcData, u64)>,
    dnam: Option<(NpcDnam, u64)>,
}

impl<'a> NpcAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        internal_version: u16,
        framing: TypedFieldFraming,
        header_offset: u64,
        data_offset: u64,
        raw_bytes: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let is_selected = matches!(
            framing.tag,
            FOURCC_EDID | FOURCC_OBND | FOURCC_ACBS | FOURCC_AIDT | FOURCC_DATA | FOURCC_DNAM
        );
        if !is_selected {
            return Ok(false);
        }
        if framing.extended_size {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedNpcLayout {
                    tag: framing.tag,
                    subrecord_index: Some(framing.subrecord_index),
                    offset: Some(header_offset),
                    reason: "extended_size_not_supported",
                },
                format!(
                    "NPC_ v{internal_version} does not support XXXX extended size on selected {} subrecord",
                    framing.tag
                ),
            ));
        }
        match framing.tag {
            FOURCC_EDID => {
                if self.edid.is_some() {
                    return Err(duplicate_npc(
                        FOURCC_EDID,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.edid = Some((framing, header_offset, raw_bytes));
            }
            FOURCC_OBND => {
                if self.obnd.is_some() {
                    return Err(duplicate_npc(
                        FOURCC_OBND,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.obnd = Some((
                    NpcObnd::decode(framing, raw_bytes, data_offset)?,
                    header_offset,
                ));
            }
            FOURCC_ACBS => {
                if self.acbs.is_some() {
                    return Err(duplicate_npc(
                        FOURCC_ACBS,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.acbs = Some((
                    NpcAcbs::decode(framing, raw_bytes, data_offset)?,
                    header_offset,
                ));
            }
            FOURCC_AIDT => {
                if self.aidt.is_some() {
                    return Err(duplicate_npc(
                        FOURCC_AIDT,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.aidt = Some((
                    NpcAidt::decode(framing, raw_bytes, data_offset)?,
                    header_offset,
                ));
            }
            FOURCC_DATA => {
                if self.data.is_some() {
                    return Err(duplicate_npc(
                        FOURCC_DATA,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.data = Some((
                    NpcData::decode(framing, raw_bytes, data_offset)?,
                    header_offset,
                ));
            }
            FOURCC_DNAM => {
                if self.dnam.is_some() {
                    return Err(duplicate_npc(
                        FOURCC_DNAM,
                        framing.subrecord_index,
                        header_offset,
                    ));
                }
                self.dnam = Some((
                    NpcDnam::decode(framing, raw_bytes, data_offset)?,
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
            return Err(missing_npc(FOURCC_EDID, ver));
        };
        let Some((obnd, obnd_hdr)) = self.obnd else {
            return Err(missing_npc(FOURCC_OBND, ver));
        };
        let Some((acbs, acbs_hdr)) = self.acbs else {
            return Err(missing_npc(FOURCC_ACBS, ver));
        };
        let Some((aidt, aidt_hdr)) = self.aidt else {
            return Err(missing_npc(FOURCC_AIDT, ver));
        };
        let Some((data, data_hdr)) = self.data else {
            return Err(missing_npc(FOURCC_DATA, ver));
        };
        let Some((dnam, dnam_hdr)) = self.dnam else {
            return Err(missing_npc(FOURCC_DNAM, ver));
        };

        let mut slots = [
            (edid_framing.subrecord_index, FOURCC_EDID, edid_hdr),
            (obnd.framing.subrecord_index, FOURCC_OBND, obnd_hdr),
            (acbs.framing.subrecord_index, FOURCC_ACBS, acbs_hdr),
            (aidt.framing.subrecord_index, FOURCC_AIDT, aidt_hdr),
            (data.framing.subrecord_index, FOURCC_DATA, data_hdr),
            (dnam.framing.subrecord_index, FOURCC_DNAM, dnam_hdr),
        ];
        let expected = [
            FOURCC_EDID,
            FOURCC_OBND,
            FOURCC_ACBS,
            FOURCC_AIDT,
            FOURCC_DATA,
            FOURCC_DNAM,
        ];
        slots.sort_unstable_by_key(|(idx, _, _)| *idx);
        for i in 0..expected.len() {
            let (actual_idx, actual_tag, actual_hdr) = slots[i];
            if actual_tag != expected[i] {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::UnsupportedNpcLayout {
                        tag: actual_tag,
                        subrecord_index: Some(actual_idx),
                        offset: Some(actual_hdr),
                        reason: "unexpected_subrecord_order",
                    },
                    format!(
                        "NPC_ v{ver} expected {} in relative order, found {} at subrecord index {}",
                        expected[i], actual_tag, actual_idx
                    ),
                ));
            }
        }
        if slots[0].0 != 0 {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedNpcLayout {
                    tag: FOURCC_EDID,
                    subrecord_index: Some(slots[0].0),
                    offset: Some(slots[0].2),
                    reason: "unexpected_subrecord_order",
                },
                format!(
                    "NPC_ v{ver} requires EDID at subrecord index 0, found index {}",
                    slots[0].0
                ),
            ));
        }

        if edid_bytes.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(edid_bytes.len(), limits.max_edid_bytes));
        }
        let inner_alloc = size_of::<NpcInner>();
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
        owned.push(NpcInner {
            edid,
            obnd,
            acbs,
            aidt,
            data,
            dnam,
        });
        let inner: Box<[NpcInner; 1]> = owned
            .into_boxed_slice()
            .try_into()
            .map_err(|_| result_budget_error(requested_inner, limits.max_result_bytes))?;
        let npc_fields = NpcFields { inner };
        let fields = if ver == crate::FALLOUT4_INTERNAL_VERSION {
            TypedRecordKind::NpcV131(npc_fields)
        } else {
            TypedRecordKind::NpcLegacy(npc_fields)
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

fn duplicate_npc(tag: FourCc, subrecord_index: usize, offset: u64) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index,
            offset,
        },
        format!("duplicate {tag} subrecord in NPC_"),
    )
}

fn missing_npc(tag: FourCc, version: u16) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedNpcLayout {
            tag,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        },
        format!("NPC_ v{version} missing required {tag} subrecord"),
    )
}
