use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_EDID, FOURCC_FNAM,
    FOURCC_MODL, FOURCC_OBND, FOURCC_PNAM, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_format::{FourCc, RecordHeader};
use std::mem::size_of;

pub const FOURCC_FURN: FourCc = FourCc(*b"FURN");
pub const FOURCC_MNAM: FourCc = FourCc(*b"MNAM");
pub const FOURCC_WBDT: FourCc = FourCc(*b"WBDT");
pub const FURN_WBDT_BYTES: usize = 1;
pub const FURN_WBDT2_BYTES: usize = 2;
pub const FURN_WBDT2_INTERNAL_VERSIONS: [u16; 1] = [74];
pub const FURN_WBDT1_LEGACY_INTERNAL_VERSIONS: [u16; 21] = [
    99, 101, 103, 105, 106, 109, 111, 112, 116, 118, 119, 120, 122, 123, 124, 125, 126, 127, 128,
    129, 130,
];
pub const FURN_SUPPORTED_INTERNAL_VERSIONS: [u16; 23] = [
    74, 99, 101, 103, 105, 106, 109, 111, 112, 116, 118, 119, 120, 122, 123, 124, 125, 126, 127,
    128, 129, 130, 131,
];

pub const fn furn_wbdt_width(internal_version: u16) -> Option<usize> {
    match internal_version {
        74 => Some(FURN_WBDT2_BYTES),
        99 | 101 | 103 | 105 | 106 | 109 | 111 | 112 | 116 | 118 | 119 | 120 | 122 | 123 | 124
        | 125 | 126 | 127 | 128 | 129 | 130 | 131 => Some(FURN_WBDT_BYTES),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnRaw<T> {
    pub framing: TypedFieldFraming,
    raw: T,
}
impl<T: AsRef<[u8]>> FurnRaw<T> {
    pub fn raw_bytes(&self) -> &[u8] {
        self.raw.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FurnLegacyWbdt {
    Bytes1(FurnRaw<[u8; 1]>),
    Bytes2(FurnRaw<[u8; 2]>),
}
impl FurnLegacyWbdt {
    pub const fn framing(&self) -> TypedFieldFraming {
        match self {
            Self::Bytes1(v) => v.framing,
            Self::Bytes2(v) => v.framing,
        }
    }
    pub const fn raw_bytes(&self) -> &[u8] {
        match self {
            Self::Bytes1(v) => v.raw.as_slice(),
            Self::Bytes2(v) => v.raw.as_slice(),
        }
    }
    pub const fn len(&self) -> usize {
        match self {
            Self::Bytes1(_) => FURN_WBDT_BYTES,
            Self::Bytes2(_) => FURN_WBDT2_BYTES,
        }
    }
    pub const fn is_empty(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FurnInner {
    edid: TypedEditorId,
    obnd: FurnRaw<[u8; 12]>,
    modl: FurnRaw<Vec<u8>>,
    pnam: FurnRaw<[u8; 4]>,
    fnam: FurnRaw<[u8; 2]>,
    mnam: FurnRaw<[u8; 4]>,
    wbdt: FurnRaw<[u8; 1]>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnV131Fields(Box<[FurnInner; 1]>);
impl FurnV131Fields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.0[0].edid
    }
    pub fn obnd(&self) -> &FurnRaw<[u8; 12]> {
        &self.0[0].obnd
    }
    pub fn modl(&self) -> &FurnRaw<Vec<u8>> {
        &self.0[0].modl
    }
    pub fn pnam(&self) -> &FurnRaw<[u8; 4]> {
        &self.0[0].pnam
    }
    pub fn fnam(&self) -> &FurnRaw<[u8; 2]> {
        &self.0[0].fnam
    }
    pub fn mnam(&self) -> &FurnRaw<[u8; 4]> {
        &self.0[0].mnam
    }
    pub fn wbdt(&self) -> &FurnRaw<[u8; 1]> {
        &self.0[0].wbdt
    }
    pub fn allocated_bytes(&self) -> usize {
        size_of::<FurnInner>() + self.edid().allocated_bytes() + self.modl().raw.capacity()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FurnLegacyInner {
    edid: TypedEditorId,
    obnd: FurnRaw<[u8; 12]>,
    modl: FurnRaw<Vec<u8>>,
    pnam: FurnRaw<[u8; 4]>,
    fnam: FurnRaw<[u8; 2]>,
    mnam: FurnRaw<[u8; 4]>,
    wbdt: FurnLegacyWbdt,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnLegacyFields(Box<[FurnLegacyInner; 1]>);
impl FurnLegacyFields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.0[0].edid
    }
    pub fn obnd(&self) -> &FurnRaw<[u8; 12]> {
        &self.0[0].obnd
    }
    pub fn modl(&self) -> &FurnRaw<Vec<u8>> {
        &self.0[0].modl
    }
    pub fn pnam(&self) -> &FurnRaw<[u8; 4]> {
        &self.0[0].pnam
    }
    pub fn fnam(&self) -> &FurnRaw<[u8; 2]> {
        &self.0[0].fnam
    }
    pub fn mnam(&self) -> &FurnRaw<[u8; 4]> {
        &self.0[0].mnam
    }
    pub fn wbdt(&self) -> &FurnLegacyWbdt {
        &self.0[0].wbdt
    }
    pub fn allocated_bytes(&self) -> usize {
        size_of::<FurnLegacyInner>() + self.edid().allocated_bytes() + self.modl().raw.capacity()
    }
}

type Source<'a> = (TypedFieldFraming, &'a [u8]);
#[derive(Default)]
pub(crate) struct FurnAccumulator<'a> {
    selected: [Option<Source<'a>>; 7],
}
const TAGS: [FourCc; 7] = [
    FOURCC_EDID,
    FOURCC_OBND,
    FOURCC_MODL,
    FOURCC_PNAM,
    FOURCC_FNAM,
    FOURCC_MNAM,
    FOURCC_WBDT,
];
impl<'a> FurnAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        version: u16,
        framing: TypedFieldFraming,
        header_offset: u64,
        data_offset: u64,
        raw: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let tag = framing.tag;
        let Some(i) = TAGS.iter().position(|&t| t == tag) else {
            return Ok(false);
        };
        let index = framing.subrecord_index;
        let layout = |reason| {
            TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedFurnLayout {
                    tag,
                    subrecord_index: Some(index),
                    offset: Some(header_offset),
                    reason,
                },
                format!("FURN v{version} {tag} at subrecord index {index}: {reason}"),
            )
        };
        if framing.extended_size {
            return Err(layout("extended_size_not_supported"));
        }
        if self.selected[i].is_some() {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::DuplicateField {
                    tag,
                    subrecord_index: index,
                    offset: header_offset,
                },
                format!("duplicate {tag} subrecord in FURN"),
            ));
        }
        if (i == 0 && index != 0) || self.selected[i + 1..].iter().any(Option::is_some) {
            return Err(layout("unexpected_subrecord_order"));
        }
        let wbdt_width = furn_wbdt_width(version).unwrap_or(FURN_WBDT_BYTES);
        if let Some(width) = [
            None,
            Some(12usize),
            None,
            Some(4),
            Some(2),
            Some(4),
            Some(wbdt_width),
        ][i]
        {
            if raw.len() != width {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::WrongFieldWidth {
                        tag,
                        subrecord_index: index,
                        expected: width as u64,
                        actual: framing.data_len,
                        offset: data_offset,
                    },
                    format!(
                        "{tag} width {} does not match {width}-byte FURN framing",
                        raw.len()
                    ),
                ));
            }
        } else if !matches!(raw.split_last(), Some((&0, b)) if !b.contains(&0)) {
            return Err(layout(if i == 0 {
                "invalid_edid_termination"
            } else {
                "invalid_modl_termination"
            }));
        }
        self.selected[i] = Some((framing, raw));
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
        let missing = |tag| {
            TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedFurnLayout {
                    tag,
                    subrecord_index: None,
                    offset: None,
                    reason: "missing_required_field",
                },
                format!("FURN v{ver} missing required {tag} subrecord"),
            )
        };
        let [edid, obnd, modl, pnam, fnam, mnam, wbdt] = self.selected;
        let (ef, eb) = edid.ok_or_else(|| missing(FOURCC_EDID))?;
        let obnd = fixed_field(obnd.ok_or_else(|| missing(FOURCC_OBND))?);
        let (mf, mb) = modl.ok_or_else(|| missing(FOURCC_MODL))?;
        let pnam = fixed_field(pnam.ok_or_else(|| missing(FOURCC_PNAM))?);
        let fnam = fixed_field(fnam.ok_or_else(|| missing(FOURCC_FNAM))?);
        let mnam = fixed_field(mnam.ok_or_else(|| missing(FOURCC_MNAM))?);
        let wbdt_src = wbdt.ok_or_else(|| missing(FOURCC_WBDT))?;
        if eb.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(eb.len(), limits.max_edid_bytes));
        }
        let budget = limits.max_result_bytes;
        let fixed = if is_v131 {
            size_of::<FurnInner>()
        } else {
            size_of::<FurnLegacyInner>()
        };
        let opaque = opaque_count * size_of::<TypedOpaqueField>();
        let mlen = mb.len();
        let minimum = fixed + opaque + eb.len() + mlen;
        check_result_budget(minimum, budget)?;
        let edid = decode_edid(ef, eb, limits.max_edid_bytes)?;
        let reserve_err = || result_budget_error(minimum, budget);
        let base = edid.allocated_bytes() + fixed + opaque;
        check_result_budget(base + mlen, budget)?;
        let modl = {
            let mut raw = Vec::new();
            raw.try_reserve_exact(mb.len()).map_err(|_| reserve_err())?;
            check_result_budget(base + raw.capacity(), budget)?;
            raw.extend_from_slice(mb);
            FurnRaw { framing: mf, raw }
        };
        let strings = edid.allocated_bytes() + modl.raw.capacity();
        let mut opaque_fields = Vec::new();
        opaque_fields
            .try_reserve_exact(opaque_count)
            .map_err(|_| reserve_err())?;
        let retained = strings + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
        check_result_budget(retained + fixed, budget)?;
        opaque_fields.extend(opaque_pending.into_iter().take(opaque_count).flatten());
        let fields = if is_v131 {
            let wbdt = fixed_field(wbdt_src);
            let mut owned = Vec::new();
            owned.try_reserve_exact(1).map_err(|_| reserve_err())?;
            check_result_budget(retained + fixed * owned.capacity(), budget)?;
            owned.push(FurnInner {
                edid,
                obnd,
                modl,
                pnam,
                fnam,
                mnam,
                wbdt,
            });
            TypedRecordKind::FurnV131(FurnV131Fields(
                owned
                    .into_boxed_slice()
                    .try_into()
                    .map_err(|_| reserve_err())?,
            ))
        } else {
            let wbdt = if furn_wbdt_width(ver) == Some(FURN_WBDT2_BYTES) {
                FurnLegacyWbdt::Bytes2(fixed_field(wbdt_src))
            } else {
                FurnLegacyWbdt::Bytes1(fixed_field(wbdt_src))
            };
            let mut owned = Vec::new();
            owned.try_reserve_exact(1).map_err(|_| reserve_err())?;
            check_result_budget(retained + fixed * owned.capacity(), budget)?;
            owned.push(FurnLegacyInner {
                edid,
                obnd,
                modl,
                pnam,
                fnam,
                mnam,
                wbdt,
            });
            TypedRecordKind::FurnLegacy(FurnLegacyFields(
                owned
                    .into_boxed_slice()
                    .try_into()
                    .map_err(|_| reserve_err())?,
            ))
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

fn fixed_field<const N: usize>((framing, b): Source<'_>) -> FurnRaw<[u8; N]> {
    FurnRaw {
        framing,
        raw: b.try_into().expect("validated FURN width"),
    }
}
