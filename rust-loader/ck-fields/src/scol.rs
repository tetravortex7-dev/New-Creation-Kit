use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedFieldOffset, TypedInspectError, TypedInspectErrorKind,
    TypedInspectLimits, TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_DATA,
    FOURCC_EDID, FOURCC_MODL, FOURCC_OBND, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_decode::DecodedRecordView;
use ck_format::FourCc;
use std::mem::size_of;

pub const SCOL_SUPPORTED_INTERNAL_VERSIONS: [u16; 3] = [71, 126, 131];
pub const FOURCC_SCOL: FourCc = FourCc(*b"SCOL");
pub const FOURCC_ONAM: FourCc = FourCc(*b"ONAM");
pub type ScolRaw<T> = crate::model_data::ModelRaw<T>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScolPair {
    pub onam: ScolRaw<[u8; 4]>,
    pub data: ScolRaw<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Inner {
    edid: TypedEditorId,
    obnd: ScolRaw<[u8; 12]>,
    modl: Option<ScolRaw<Vec<u8>>>,
    pairs: Vec<ScolPair>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScolV131Fields(ScolFields);
impl ScolV131Fields {
    pub fn as_fields(&self) -> &ScolFields {
        &self.0
    }
    pub fn edid(&self) -> &TypedEditorId {
        self.0.edid()
    }
    pub fn obnd(&self) -> &ScolRaw<[u8; 12]> {
        self.0.obnd()
    }
    pub fn modl(&self) -> &ScolRaw<Vec<u8>> {
        self.0.modl().expect("validated v131 MODL")
    }
    pub fn pairs(&self) -> &[ScolPair] {
        self.0.pairs()
    }
    pub fn allocated_bytes(&self) -> usize {
        self.0.allocated_bytes()
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScolFields(Box<[Inner; 1]>);
impl ScolFields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.0[0].edid
    }
    pub fn obnd(&self) -> &ScolRaw<[u8; 12]> {
        &self.0[0].obnd
    }
    pub fn modl(&self) -> Option<&ScolRaw<Vec<u8>>> {
        self.0[0].modl.as_ref()
    }
    pub fn pairs(&self) -> &[ScolPair] {
        &self.0[0].pairs
    }
    pub fn allocated_bytes(&self) -> usize {
        size_of::<Inner>()
            + self.edid().allocated_bytes()
            + self.modl().map_or(0, |m| m.raw.capacity())
            + self.0[0].pairs.capacity() * size_of::<ScolPair>()
            + self
                .pairs()
                .iter()
                .map(|p| p.data.raw.capacity())
                .sum::<usize>()
    }
}

const SINGLE: [FourCc; 3] = [FOURCC_EDID, FOURCC_OBND, FOURCC_MODL];
#[derive(Default)]
pub(crate) struct ScolAccumulator<'a> {
    single: [Option<(TypedFieldFraming, &'a [u8])>; 3],
    pending: Option<(usize, u64)>,
    pairs: usize,
    bytes: usize,
}
fn layout(
    version: u16,
    tag: FourCc,
    at: Option<(usize, u64)>,
    reason: &'static str,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedScolLayout {
            tag,
            subrecord_index: at.map(|p| p.0),
            offset: at.map(|p| p.1),
            reason,
        },
        format!("SCOL v{version} {tag} {at:?}: {reason}"),
    )
}
impl<'a> ScolAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        version: u16,
        f: TypedFieldFraming,
        h: u64,
        d: u64,
        b: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let tag = f.tag;
        let subrecord_index = f.subrecord_index;
        let at = Some((subrecord_index, h));
        let bad = |why| layout(version, tag, at, why);
        if f.extended_size {
            return Err(bad("extended_size_not_supported"));
        }
        if version != 131 && matches!(tag, FOURCC_ONAM | FOURCC_DATA) {
            return Err(bad("legacy_pairs_not_supported"));
        }
        if version == 71 && tag == FOURCC_MODL {
            return Err(bad("unexpected_modl"));
        }
        if self.pending.is_some() && tag != FOURCC_DATA {
            return Err(bad("expected_data"));
        }
        let width = |expected| {
            TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual: f.data_len,
                    offset: d,
                },
                format!("SCOL {tag} requires {expected} bytes"),
            )
        };
        if let Some(i) = SINGLE.iter().position(|&t| t == tag) {
            if self.single[i].is_some() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag,
                        subrecord_index,
                        offset: h,
                    },
                    format!("duplicate SCOL {tag}"),
                ));
            }
            if (i == 0 && subrecord_index != 0) || self.single[..i].contains(&None) {
                return Err(bad("unexpected_subrecord_order"));
            }
            if i == 1 {
                if b.len() != 12 {
                    return Err(width(12));
                }
            } else if !matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)) {
                return Err(bad(if i == 0 {
                    "invalid_edid_termination"
                } else {
                    "invalid_modl_termination"
                }));
            }
            if version == 126 && i == 2 && b.len() != 33 {
                return Err(width(33));
            }
            self.single[i] = Some((f, b));
        } else if tag == FOURCC_ONAM {
            if self.single[2].is_none() {
                return Err(bad("unexpected_subrecord_order"));
            }
            if b.len() != 4 {
                return Err(width(4));
            }
            self.pending = at;
        } else if tag == FOURCC_DATA {
            if self.pending.take().is_none() {
                return Err(bad("expected_onam"));
            }
            if b.is_empty() || b.len() % 28 != 0 {
                return Err(bad("invalid_data_length"));
            }
            self.pairs += 1;
            self.bytes += b.len();
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    pub(crate) fn finish(
        self,
        view: &DecodedRecordView<'_>,
        limits: TypedInspectLimits,
        total_subrecords: usize,
        pending: [Option<TypedOpaqueField>; MAX_TYPED_OPAQUE_FIELDS],
        count: usize,
        total_opaque_fields: usize,
    ) -> Result<TypedRecordInspectOutput, TypedInspectError> {
        let version = view.header().internal_version;
        if self.pending.is_some() {
            return Err(layout(version, FOURCC_ONAM, self.pending, "expected_data"));
        }
        let get = |i: usize| {
            self.single[i].ok_or_else(|| layout(version, SINGLE[i], None, "missing_required_field"))
        };
        let (ef, e) = get(0)?;
        let (of, o) = get(1)?;
        let model = if version == 71 { None } else { Some(get(2)?) };
        if e.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(e.len(), limits.max_edid_bytes));
        }
        let mut budget = Budget::precharge(
            limits.max_result_bytes,
            e.len(),
            model.map_or(0, |(_, m)| m.len()),
            self.bytes,
            self.pairs,
            count,
        )?;
        let edid = decode_edid(ef, e, limits.max_edid_bytes)?;
        budget.extra(edid.allocated_bytes() - e.len())?;
        let obnd = ScolRaw {
            framing: of,
            raw: o.try_into().unwrap(),
        };
        let modl = match model {
            Some((framing, b)) => Some(ScolRaw {
                framing,
                raw: budget.copy(b)?,
            }),
            None => None,
        };
        let mut opaque_fields = budget.reserve(count)?;
        opaque_fields.extend(pending.into_iter().take(count).flatten());
        let mut pairs = budget.reserve(self.pairs)?;
        if self.pairs != 0 {
            let mut onam = None;
            for sub in view.subrecords() {
                let sub = sub.expect("validated SCOL framing");
                if !matches!(sub.tag, FOURCC_ONAM | FOURCC_DATA) {
                    continue;
                }
                let framing = TypedFieldFraming {
                    subrecord_index: sub.index,
                    tag: sub.tag,
                    offset: TypedFieldOffset::SourceFile(sub.data_span.offset),
                    data_len: sub.data_span.len,
                    extended_size: false,
                };
                let b = sub
                    .data_span
                    .slice(view.subrecord_base_offset(), view.body())
                    .expect("validated SCOL span");
                if sub.tag == FOURCC_ONAM {
                    onam = Some(ScolRaw {
                        framing,
                        raw: b.try_into().unwrap(),
                    })
                } else {
                    pairs.push(ScolPair {
                        onam: onam.take().expect("validated SCOL pair"),
                        data: ScolRaw {
                            framing,
                            raw: budget.copy(b)?,
                        },
                    })
                }
            }
        }
        let mut inner = budget.reserve(1)?;
        inner.push(Inner {
            edid,
            obnd,
            modl,
            pairs,
        });
        let fields = ScolFields(inner.into_boxed_slice().try_into().unwrap());
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_SCOL,
            internal_version: view.header().internal_version,
            is_compressed: false,
            decoded_body_bytes: view.body().len() as u64,
            total_subrecords,
            fields: if version == 131 {
                TypedRecordKind::ScolV131(ScolV131Fields(fields))
            } else {
                TypedRecordKind::ScolLegacy(fields)
            },
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated: total_opaque_fields > count,
        })
    }
}
struct Budget {
    used: usize,
    limit: usize,
}
impl Budget {
    fn precharge(
        limit: usize,
        edid: usize,
        model: usize,
        data: usize,
        pairs: usize,
        opaque: usize,
    ) -> Result<Self, TypedInspectError> {
        let used = size_of::<Inner>()
            .checked_add(edid)
            .and_then(|n| n.checked_add(model))
            .and_then(|n| n.checked_add(data))
            .and_then(|n| n.checked_add(pairs.checked_mul(size_of::<ScolPair>())?))
            .and_then(|n| n.checked_add(opaque.checked_mul(size_of::<TypedOpaqueField>())?))
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        check_result_budget(used, limit)?;
        Ok(Self { used, limit })
    }
    fn extra(&mut self, n: usize) -> Result<(), TypedInspectError> {
        self.used = self
            .used
            .checked_add(n)
            .ok_or_else(|| result_budget_error(usize::MAX, self.limit))?;
        check_result_budget(self.used, self.limit)
    }
    fn reserve<T>(&mut self, n: usize) -> Result<Vec<T>, TypedInspectError> {
        let mut v = Vec::new();
        v.try_reserve_exact(n)
            .map_err(|_| result_budget_error(self.used, self.limit))?;
        self.extra((v.capacity() - n) * size_of::<T>())?;
        Ok(v)
    }
    fn copy(&mut self, b: &[u8]) -> Result<Vec<u8>, TypedInspectError> {
        let mut v = self.reserve(b.len())?;
        v.extend_from_slice(b);
        Ok(v)
    }
}

#[test]
fn scol_checked_precharge_limits() {
    let max = usize::MAX;
    let available = max - size_of::<Inner>();
    let mut exact = Budget::precharge(max, available, 0, 0, 0, 0).unwrap();
    assert_eq!(exact.used, max);
    assert!(exact.extra(1).is_err());
    for limit in [0, 12345, max] {
        for (e, m, d, p, o) in [
            (max, 0, 0, 0, 0),
            (available, 1, 0, 0, 0),
            (available, 0, 1, 0, 0),
            (available, 0, 0, 1, 0),
            (available, 0, 0, 0, 1),
            (0, 0, 0, max / size_of::<ScolPair>() + 1, 0),
            (0, 0, 0, 0, max / size_of::<TypedOpaqueField>() + 1),
        ] {
            assert!(
                matches!(Budget::precharge(limit,e,m,d,p,o).err().unwrap().kind,TypedInspectErrorKind::ResultBudgetExceeded{requested_bytes:usize::MAX,budget_bytes} if budget_bytes==limit)
            );
        }
    }
}
