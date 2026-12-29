use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_EDID, FOURCC_FNAM,
    FOURCC_MODL, FOURCC_OBND, FOURCC_PNAM, FOURCC_SNAM, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_format::{FourCc, RecordHeader};
use std::mem::size_of;

pub const FOURCC_ACTI: FourCc = FourCc(*b"ACTI");
pub const FOURCC_VNAM: FourCc = FourCc(*b"VNAM");

pub const ACTI_SUPPORTED_INTERNAL_VERSIONS: [u16; 28] = [
    54, 55, 63, 76, 77, 78, 81, 86, 99, 100, 105, 106, 109, 110, 111, 112, 116, 118, 119, 120, 122,
    124, 126, 127, 128, 129, 130, 131,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiRaw<T> {
    pub framing: TypedFieldFraming,
    raw: T,
}
impl<T: AsRef<[u8]>> ActiRaw<T> {
    pub fn raw_bytes(&self) -> &[u8] {
        self.raw.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiInner {
    edid: Option<TypedEditorId>,
    obnd: ActiRaw<[u8; 12]>,
    modl: Option<ActiRaw<Vec<u8>>>,
    pnam: ActiRaw<[u8; 4]>,
    snam: Option<ActiRaw<[u8; 4]>>,
    vnam: Option<ActiRaw<[u8; 4]>>,
    fnam: ActiRaw<[u8; 2]>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiV131Fields(Box<[ActiInner; 1]>);
pub type ActiFields = ActiV131Fields;
impl ActiV131Fields {
    pub fn edid(&self) -> Option<&TypedEditorId> {
        self.0[0].edid.as_ref()
    }
    pub fn obnd(&self) -> &ActiRaw<[u8; 12]> {
        &self.0[0].obnd
    }
    pub fn modl(&self) -> Option<&ActiRaw<Vec<u8>>> {
        self.0[0].modl.as_ref()
    }
    pub fn pnam(&self) -> &ActiRaw<[u8; 4]> {
        &self.0[0].pnam
    }
    pub fn snam(&self) -> Option<&ActiRaw<[u8; 4]>> {
        self.0[0].snam.as_ref()
    }
    pub fn vnam(&self) -> Option<&ActiRaw<[u8; 4]>> {
        self.0[0].vnam.as_ref()
    }
    pub fn fnam(&self) -> &ActiRaw<[u8; 2]> {
        &self.0[0].fnam
    }
    pub fn allocated_bytes(&self) -> usize {
        size_of::<ActiInner>()
            + self.edid().map_or(0, TypedEditorId::allocated_bytes)
            + self.modl().map_or(0, |m| m.raw.capacity())
    }
}
type Source<'a> = (TypedFieldFraming, &'a [u8]);
#[derive(Default)]
pub(crate) struct ActiAccumulator<'a> {
    selected: [Option<Source<'a>>; 7],
}
const TAGS: [FourCc; 7] = [
    FOURCC_EDID,
    FOURCC_OBND,
    FOURCC_MODL,
    FOURCC_PNAM,
    FOURCC_SNAM,
    FOURCC_VNAM,
    FOURCC_FNAM,
];
impl<'a> ActiAccumulator<'a> {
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
                TypedInspectErrorKind::UnsupportedActiLayout {
                    tag,
                    subrecord_index: Some(index),
                    offset: Some(header_offset),
                    reason,
                },
                format!("ACTI v{version} {tag} at subrecord index {index}: {reason}"),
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
                format!("duplicate {tag} subrecord in ACTI"),
            ));
        }
        if (i == 4 && self.selected[5].is_some()) || (i == 5 && self.selected[4].is_some()) {
            return Err(layout("unobserved_snam_vnam_combination"));
        }
        if version != crate::FALLOUT4_INTERNAL_VERSION
            && matches!(i, 4 | 5)
            && self.selected[2].is_none()
        {
            return Err(layout("legacy_snam_vnam_without_modl"));
        }
        if (i == 0 && index != 0) || self.selected[i + 1..].iter().any(Option::is_some) {
            return Err(layout("unexpected_subrecord_order"));
        }
        if let Some(width) = [
            None,
            Some(12usize),
            None,
            Some(4),
            Some(4),
            Some(4),
            Some(2),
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
                        "{tag} width {} does not match {width}-byte ACTI framing",
                        raw.len()
                    ),
                ));
            }
        } else if !matches!(raw.split_last(),Some((&0,b)) if !b.contains(&0)) {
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
        let missing = |tag| {
            TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedActiLayout {
                    tag,
                    subrecord_index: None,
                    offset: None,
                    reason: "missing_required_field",
                },
                format!("ACTI v{ver} missing required {tag} subrecord"),
            )
        };
        let [edid, obnd, modl, pnam, snam, vnam, fnam] = self.selected;
        if ver != crate::FALLOUT4_INTERNAL_VERSION && edid.is_none() {
            return Err(missing(FOURCC_EDID));
        }
        let elen = edid.map_or(0, |(_, b)| b.len());
        let pnam = fixed_field(pnam.ok_or_else(|| missing(FOURCC_PNAM))?);
        let obnd = fixed_field(obnd.ok_or_else(|| missing(FOURCC_OBND))?);
        let fnam = fixed_field(fnam.ok_or_else(|| missing(FOURCC_FNAM))?);
        if elen > limits.max_edid_bytes {
            return Err(edid_budget_error(elen, limits.max_edid_bytes));
        }
        let budget = limits.max_result_bytes;
        let fixed = size_of::<ActiInner>();
        let opaque = opaque_count * size_of::<TypedOpaqueField>();
        let mlen = modl.map_or(0, |(_, b)| b.len());
        let minimum = fixed + opaque + elen + mlen;
        check_result_budget(minimum, budget)?;
        let edid = edid
            .map(|(framing, b)| decode_edid(framing, b, limits.max_edid_bytes))
            .transpose()?;
        let reserve_err = || result_budget_error(minimum, budget);
        let base = edid.as_ref().map_or(0, TypedEditorId::allocated_bytes) + fixed + opaque;
        check_result_budget(base + mlen, budget)?;
        let modl = if let Some((framing, b)) = modl {
            let mut raw = Vec::new();
            raw.try_reserve_exact(b.len()).map_err(|_| reserve_err())?;
            check_result_budget(base + raw.capacity(), budget)?;
            raw.extend_from_slice(b);
            Some(ActiRaw { framing, raw })
        } else {
            None
        };
        let strings = edid.as_ref().map_or(0, TypedEditorId::allocated_bytes)
            + modl.as_ref().map_or(0, |m| m.raw.capacity());
        let mut opaque_fields = Vec::new();
        opaque_fields
            .try_reserve_exact(opaque_count)
            .map_err(|_| reserve_err())?;
        let retained = strings + opaque_fields.capacity() * size_of::<TypedOpaqueField>();
        check_result_budget(retained + fixed, budget)?;
        opaque_fields.extend(opaque_pending.into_iter().take(opaque_count).flatten());
        let mut owned = Vec::new();
        owned.try_reserve_exact(1).map_err(|_| reserve_err())?;
        check_result_budget(retained + fixed * owned.capacity(), budget)?;
        owned.push(ActiInner {
            edid,
            obnd,
            modl,
            pnam,
            snam: snam.map(fixed_field),
            vnam: vnam.map(fixed_field),
            fnam,
        });
        let fields = ActiV131Fields(
            owned
                .into_boxed_slice()
                .try_into()
                .map_err(|_| reserve_err())?,
        );
        Ok(TypedRecordInspectOutput {
            record_type: header.record_type,
            internal_version: ver,
            is_compressed,
            decoded_body_bytes,
            total_subrecords,
            fields: if ver == crate::FALLOUT4_INTERNAL_VERSION {
                TypedRecordKind::ActiV131(fields)
            } else {
                TypedRecordKind::ActiLegacy(fields)
            },
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        })
    }
}

fn fixed_field<const N: usize>((framing, b): Source<'_>) -> ActiRaw<[u8; N]> {
    ActiRaw {
        framing,
        raw: b.try_into().expect("validated ACTI width"),
    }
}
