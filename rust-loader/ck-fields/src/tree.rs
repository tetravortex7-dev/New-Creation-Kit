use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedRecordInspectOutput, TypedRecordKind, FOURCC_CNAM, FOURCC_EDID, FOURCC_MODL, FOURCC_MODT,
    FOURCC_OBND,
};
use ck_format::FourCc;
use std::mem::size_of;

pub const FOURCC_TREE: FourCc = FourCc(*b"TREE");
pub const FOURCC_PFPC: FourCc = FourCc(*b"PFPC");
const ORDER: [FourCc; 6] = [
    FOURCC_EDID,
    FOURCC_OBND,
    FOURCC_MODL,
    FOURCC_MODT,
    FOURCC_PFPC,
    FOURCC_CNAM,
];
pub type TreeRaw<T> = crate::model_data::ModelRaw<T>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Inner {
    edid: TypedEditorId,
    obnd: TreeRaw<[u8; 12]>,
    modl: TreeRaw<Vec<u8>>,
    modt: TreeRaw<[u8; 16]>,
    pfpc: TreeRaw<[u8; 4]>,
    cnam: TreeRaw<[u8; 48]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeV126Fields(Box<[Inner; 1]>);
impl TreeV126Fields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.0[0].edid
    }
    pub fn obnd(&self) -> &TreeRaw<[u8; 12]> {
        &self.0[0].obnd
    }
    pub fn modl(&self) -> &TreeRaw<Vec<u8>> {
        &self.0[0].modl
    }
    pub fn modt(&self) -> &TreeRaw<[u8; 16]> {
        &self.0[0].modt
    }
    pub fn pfpc(&self) -> &TreeRaw<[u8; 4]> {
        &self.0[0].pfpc
    }
    pub fn cnam(&self) -> &TreeRaw<[u8; 48]> {
        &self.0[0].cnam
    }
    pub fn allocated_bytes(&self) -> usize {
        size_of::<Inner>() + self.edid().allocated_bytes() + self.modl().raw.capacity()
    }
    pub fn raw_fields(&self) -> [(TypedFieldFraming, &[u8]); 6] {
        [
            (self.edid().framing, self.edid().raw_bytes()),
            (self.obnd().framing, self.obnd().raw_bytes()),
            (self.modl().framing, self.modl().raw_bytes()),
            (self.modt().framing, self.modt().raw_bytes()),
            (self.pfpc().framing, self.pfpc().raw_bytes()),
            (self.cnam().framing, self.cnam().raw_bytes()),
        ]
    }
}

type Source<'a> = (TypedFieldFraming, &'a [u8]);
#[derive(Default)]
pub(crate) struct TreeAccumulator<'a> {
    selected: [Option<Source<'a>>; 6],
}

fn layout(tag: FourCc, at: Option<(usize, u64)>, reason: &'static str) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedTreeLayout {
            tag,
            subrecord_index: at.map(|a| a.0),
            offset: at.map(|a| a.1),
            reason,
        },
        format!("TREE v126 {tag} {at:?}: {reason}"),
    )
}

fn fixed<const N: usize>((framing, bytes): Source<'_>) -> TreeRaw<[u8; N]> {
    TreeRaw {
        framing,
        raw: bytes.try_into().expect("validated TREE field width"),
    }
}

impl<'a> TreeAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        f: TypedFieldFraming,
        h: u64,
        d: u64,
        b: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let tag = f.tag;
        let subrecord_index = f.subrecord_index;
        let bad = |why| layout(tag, Some((subrecord_index, h)), why);
        if f.extended_size {
            return Err(bad("extended_size_not_supported"));
        }
        if self
            .selected
            .iter()
            .flatten()
            .any(|(prev, _)| prev.tag == tag)
        {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset: h,
                },
                format!("duplicate TREE {tag}"),
            ));
        }
        if ORDER.get(subrecord_index) != Some(&tag) {
            return Err(bad("unexpected_subrecord_order"));
        }
        if matches!(tag, FOURCC_EDID | FOURCC_MODL) {
            if !matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)) {
                return Err(bad(if tag == FOURCC_EDID {
                    "invalid_edid_termination"
                } else {
                    "invalid_modl_termination"
                }));
            }
        } else {
            let expected = match tag {
                FOURCC_OBND => 12,
                FOURCC_MODT => 16,
                FOURCC_PFPC => 4,
                FOURCC_CNAM => 48,
                _ => unreachable!(),
            };
            if f.data_len != expected {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::WrongFieldWidth {
                        tag,
                        subrecord_index,
                        offset: d,
                        expected,
                        actual: f.data_len,
                    },
                    format!("TREE {tag} requires {expected} bytes"),
                ));
            }
        }
        self.selected[subrecord_index] = Some((f, b));
        Ok(true)
    }

    pub(crate) fn finish(
        self,
        limits: TypedInspectLimits,
        decoded_body_bytes: u64,
    ) -> Result<TypedRecordInspectOutput, TypedInspectError> {
        if let Some(i) = self.selected.iter().position(Option::is_none) {
            return Err(layout(ORDER[i], None, "missing_required_field"));
        }
        let [(ef, e), obnd, (mf, m), modt, pfpc, cnam] = self.selected.map(Option::unwrap);
        if e.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(e.len(), limits.max_edid_bytes));
        }
        let limit = limits.max_result_bytes;
        let charge = |n: usize, a: usize, b: usize| {
            let used = n
                .checked_mul(size_of::<Inner>())
                .and_then(|x| x.checked_add(a))
                .and_then(|x| x.checked_add(b))
                .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
            check_result_budget(used, limit)?;
            Ok::<_, TypedInspectError>(used)
        };
        let minimum = charge(1, e.len(), m.len())?;
        let failed = || result_budget_error(minimum, limit);
        let edid = decode_edid(ef, e, limits.max_edid_bytes)?;
        charge(1, edid.allocated_bytes(), m.len())?;
        let mut raw = Vec::new();
        raw.try_reserve_exact(m.len()).map_err(|_| failed())?;
        charge(1, edid.allocated_bytes(), raw.capacity())?;
        raw.extend_from_slice(m);
        let mut owned = Vec::new();
        owned.try_reserve_exact(1).map_err(|_| failed())?;
        charge(owned.capacity(), edid.allocated_bytes(), raw.capacity())?;
        owned.push(Inner {
            edid,
            obnd: fixed(obnd),
            modl: TreeRaw { framing: mf, raw },
            modt: fixed(modt),
            pfpc: fixed(pfpc),
            cnam: fixed(cnam),
        });
        let fields = TreeV126Fields(owned.into_boxed_slice().try_into().map_err(|_| failed())?);
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_TREE,
            internal_version: 126,
            is_compressed: false,
            decoded_body_bytes,
            total_subrecords: ORDER.len(),
            fields: TypedRecordKind::TreeV126(fields),
            opaque_fields: Vec::new(),
            total_opaque_fields: 0,
            opaque_fields_truncated: false,
        })
    }
}
