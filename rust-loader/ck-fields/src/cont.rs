use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_DATA, FOURCC_EDID,
    FOURCC_MODL, FOURCC_OBND, FOURCC_SNAM, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_format::{FourCc, RecordHeader};
use std::mem::size_of;

pub const FOURCC_CONT: FourCc = FourCc(*b"CONT");
pub const FOURCC_QNAM: FourCc = FourCc(*b"QNAM");
pub const CONT_SUPPORTED_INTERNAL_VERSIONS: [u16; 6] = [121, 127, 128, 129, 130, 131];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContRaw<T> {
    pub framing: TypedFieldFraming,
    raw: T,
}
impl<T: AsRef<[u8]>> ContRaw<T> {
    pub fn raw_bytes(&self) -> &[u8] {
        self.raw.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ContInner {
    edid: TypedEditorId,
    obnd: ContRaw<[u8; 12]>,
    modl: ContRaw<Vec<u8>>,
    snam: Option<ContRaw<[u8; 4]>>,
    qnam: Option<ContRaw<[u8; 4]>>,
    data: ContRaw<[u8; 5]>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContV131Fields(Box<[ContInner; 1]>);
pub type ContFields = ContV131Fields;
impl ContV131Fields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.0[0].edid
    }
    pub fn obnd(&self) -> &ContRaw<[u8; 12]> {
        &self.0[0].obnd
    }
    pub fn modl(&self) -> &ContRaw<Vec<u8>> {
        &self.0[0].modl
    }
    pub fn snam(&self) -> Option<&ContRaw<[u8; 4]>> {
        self.0[0].snam.as_ref()
    }
    pub fn qnam(&self) -> Option<&ContRaw<[u8; 4]>> {
        self.0[0].qnam.as_ref()
    }
    pub fn data(&self) -> &ContRaw<[u8; 5]> {
        &self.0[0].data
    }
    pub fn allocated_bytes(&self) -> usize {
        size_of::<ContInner>() + self.edid().allocated_bytes() + self.modl().raw.capacity()
    }
}
type Source<'a> = (TypedFieldFraming, &'a [u8]);
#[derive(Default)]
pub(crate) struct ContAccumulator<'a> {
    selected: [Option<Source<'a>>; 6],
}
const TAGS: [FourCc; 6] = [
    FOURCC_EDID,
    FOURCC_OBND,
    FOURCC_MODL,
    FOURCC_DATA,
    FOURCC_SNAM,
    FOURCC_QNAM,
];
impl<'a> ContAccumulator<'a> {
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
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index: Some(index),
                    offset: Some(header_offset),
                    reason,
                },
                format!("CONT v{version} {tag} at subrecord index {index}: {reason}"),
            )
        };
        if version != crate::FALLOUT4_INTERNAL_VERSION && matches!(i, 4 | 5) {
            return Err(layout("legacy_snam_qnam_not_supported"));
        }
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
                format!("duplicate {tag} subrecord in CONT"),
            ));
        }
        if (i == 0 && index != 0) || self.selected[i + 1..].iter().any(Option::is_some) {
            return Err(layout("unexpected_subrecord_order"));
        }
        if let Some(width) = [None, Some(12usize), None, Some(5), Some(4), Some(4)][i] {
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
                        "{tag} width {} does not match {width}-byte CONT framing",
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
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index: None,
                    offset: None,
                    reason: "missing_required_field",
                },
                format!("CONT v{ver} missing required {tag} subrecord"),
            )
        };
        let [edid, obnd, modl, data, snam, qnam] = self.selected;
        if snam.is_some() != qnam.is_some() {
            let (tag, (frame, _)) = snam
                .map(|s| (FOURCC_SNAM, s))
                .or_else(|| qnam.map(|q| (FOURCC_QNAM, q)))
                .expect("one member present");
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index: Some(frame.subrecord_index),
                    offset: None,
                    reason: "unpaired_snam_qnam",
                },
                format!("CONT v{ver}: SNAM and QNAM must occur together"),
            ));
        }
        let (mf, mb) = modl.ok_or_else(|| missing(FOURCC_MODL))?;
        let (ef, eb) = edid.ok_or_else(|| missing(FOURCC_EDID))?;
        let obnd = fixed_field(obnd.ok_or_else(|| missing(FOURCC_OBND))?);
        let data = fixed_field(data.ok_or_else(|| missing(FOURCC_DATA))?);
        if eb.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(eb.len(), limits.max_edid_bytes));
        }
        let budget = limits.max_result_bytes;
        let fixed = size_of::<ContInner>();
        let opaque = opaque_count * size_of::<TypedOpaqueField>();
        let mlen = mb.len();
        let minimum = fixed + opaque + eb.len() + mlen;
        check_result_budget(minimum, budget)?;
        let edid = decode_edid(ef, eb, limits.max_edid_bytes)?;
        let reserve_err = || result_budget_error(minimum, budget);
        let base = edid.allocated_bytes() + fixed + opaque;
        check_result_budget(base + mlen, budget)?;
        let modl = {
            let (framing, b) = (mf, mb);
            let mut raw = Vec::new();
            raw.try_reserve_exact(b.len()).map_err(|_| reserve_err())?;
            check_result_budget(base + raw.capacity(), budget)?;
            raw.extend_from_slice(b);
            ContRaw { framing, raw }
        };
        let strings = edid.allocated_bytes() + modl.raw.capacity();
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
        owned.push(ContInner {
            edid,
            obnd,
            modl,
            snam: snam.map(fixed_field),
            qnam: qnam.map(fixed_field),
            data,
        });
        let fields = ContV131Fields(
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
                TypedRecordKind::ContV131(fields)
            } else {
                TypedRecordKind::ContLegacy(fields)
            },
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        })
    }
}

fn fixed_field<const N: usize>((framing, b): Source<'_>) -> ContRaw<[u8; N]> {
    ContRaw {
        framing,
        raw: b.try_into().expect("validated CONT width"),
    }
}
