use crate::typed_inspect::{
    check_result_budget, decode_edid, edid_budget_error, result_budget_error,
};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedFieldOffset, TypedInspectError, TypedInspectErrorKind,
    TypedInspectLimits, TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind,
    FALLOUT4_INTERNAL_VERSION, FOURCC_DATA, FOURCC_EDID, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_decode::DecodedRecordView;
use ck_format::FourCc;
use std::mem::size_of;

pub const FOURCC_DEBR: FourCc = FourCc(*b"DEBR");
pub const FOURCC_MODT: FourCc = FourCc(*b"MODT");
pub const DEBR_DATA_LEN_33: usize = 33;
pub const DEBR_DATA_LEN_40: usize = 40;
pub const DEBR_MODT_LEN_68: usize = 68;
pub const DEBR_MODT_LEN_80: usize = 80;
pub type DebrRaw<T> = crate::model_data::ModelRaw<T>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebrPair {
    pub data: DebrRaw<Vec<u8>>,
    pub modt: DebrRaw<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Inner {
    edid: TypedEditorId,
    pairs: Vec<DebrPair>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebrV131Fields(Box<[Inner; 1]>);

impl DebrV131Fields {
    pub fn edid(&self) -> &TypedEditorId {
        &self.0[0].edid
    }

    pub fn pairs(&self) -> &[DebrPair] {
        &self.0[0].pairs
    }

    pub fn allocated_bytes(&self) -> usize {
        size_of::<Inner>()
            + self.edid().allocated_bytes()
            + self.0[0].pairs.capacity() * size_of::<DebrPair>()
            + self
                .pairs()
                .iter()
                .map(|p| p.data.raw.capacity() + p.modt.raw.capacity())
                .sum::<usize>()
    }
}

#[derive(Default)]
pub(crate) struct DebrAccumulator<'a> {
    edid: Option<(TypedFieldFraming, &'a [u8])>,
    pending: Option<(usize, u64, usize)>,
    pairs: usize,
    bytes: usize,
}

fn layout(tag: FourCc, at: Option<(usize, u64)>, reason: &'static str) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedDebrLayout {
            tag,
            subrecord_index: at.map(|p| p.0),
            offset: at.map(|p| p.1),
            reason,
        },
        format!("DEBR v{FALLOUT4_INTERNAL_VERSION} {tag} {at:?}: {reason}"),
    )
}

fn paired_modt_len(data_len: usize) -> Option<usize> {
    match data_len {
        DEBR_DATA_LEN_40 => Some(DEBR_MODT_LEN_68),
        DEBR_DATA_LEN_33 => Some(DEBR_MODT_LEN_80),
        _ => None,
    }
}

impl<'a> DebrAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        f: TypedFieldFraming,
        h: u64,
        d: u64,
        b: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let tag = f.tag;
        let subrecord_index = f.subrecord_index;
        let at = Some((subrecord_index, h));
        let bad = |why| layout(tag, at, why);
        if f.extended_size {
            return Err(bad("extended_size_not_supported"));
        }
        if let Some((_, _, data_len)) = self.pending {
            if tag != FOURCC_MODT {
                return Err(bad("expected_modt"));
            }
            self.pending = None;
            let expected = paired_modt_len(data_len).expect("validated DEBR DATA width");
            if b.len() != expected {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::WrongFieldWidth {
                        tag,
                        subrecord_index,
                        expected: expected as u64,
                        actual: f.data_len,
                        offset: d,
                    },
                    format!(
                        "DEBR MODT width {} bytes does not match paired {expected}-byte width for {data_len}-byte DATA",
                        f.data_len
                    ),
                ));
            }
            self.pairs += 1;
            self.bytes += data_len + b.len();
            return Ok(true);
        }
        if tag == FOURCC_EDID {
            if self.edid.is_some() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::DuplicateField {
                        tag,
                        subrecord_index,
                        offset: h,
                    },
                    "duplicate DEBR EDID",
                ));
            }
            if subrecord_index != 0 {
                return Err(bad("unexpected_subrecord_order"));
            }
            if !matches!(b.split_last(), Some((&0, t)) if !t.contains(&0)) {
                return Err(bad("invalid_edid_termination"));
            }
            self.edid = Some((f, b));
            return Ok(true);
        }
        if tag == FOURCC_DATA {
            if self.edid.is_none() {
                return Err(bad("unexpected_subrecord_order"));
            }
            if paired_modt_len(b.len()).is_none() {
                return Err(TypedInspectError::new(
                    TypedInspectErrorKind::WrongFieldWidth {
                        tag,
                        subrecord_index,
                        expected: DEBR_DATA_LEN_33 as u64,
                        actual: f.data_len,
                        offset: d,
                    },
                    format!(
                        "DEBR DATA width {} bytes does not match verified {DEBR_DATA_LEN_33}- or {DEBR_DATA_LEN_40}-byte framing",
                        f.data_len
                    ),
                ));
            }
            self.pending = Some((subrecord_index, h, b.len()));
            return Ok(true);
        }
        if tag == FOURCC_MODT {
            return Err(bad("expected_data"));
        }
        Ok(false)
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
        if let Some((index, offset, _)) = self.pending {
            return Err(layout(FOURCC_DATA, Some((index, offset)), "expected_modt"));
        }
        let (ef, e) = self
            .edid
            .ok_or_else(|| layout(FOURCC_EDID, None, "missing_required_field"))?;
        if self.pairs == 0 {
            return Err(layout(FOURCC_DATA, None, "missing_required_field"));
        }
        if e.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(e.len(), limits.max_edid_bytes));
        }
        let mut budget = Budget::precharge(
            limits.max_result_bytes,
            e.len(),
            self.bytes,
            self.pairs,
            count,
        )?;
        let edid = decode_edid(ef, e, limits.max_edid_bytes)?;
        budget.extra(edid.allocated_bytes() - e.len())?;
        let mut opaque_fields = budget.reserve(count)?;
        opaque_fields.extend(pending.into_iter().take(count).flatten());
        let mut pairs = budget.reserve(self.pairs)?;
        let mut pending_data = None;
        for sub in view.subrecords() {
            let sub = sub.expect("validated DEBR framing");
            if !matches!(sub.tag, FOURCC_DATA | FOURCC_MODT) {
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
                .expect("validated DEBR span");
            if sub.tag == FOURCC_DATA {
                pending_data = Some(DebrRaw {
                    framing,
                    raw: budget.copy(b)?,
                });
            } else {
                pairs.push(DebrPair {
                    data: pending_data.take().expect("validated DEBR pair"),
                    modt: DebrRaw {
                        framing,
                        raw: budget.copy(b)?,
                    },
                });
            }
        }
        let mut inner = budget.reserve(1)?;
        inner.push(Inner { edid, pairs });
        let fields = DebrV131Fields(inner.into_boxed_slice().try_into().unwrap());
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_DEBR,
            internal_version: view.header().internal_version,
            is_compressed: false,
            decoded_body_bytes: view.body().len() as u64,
            total_subrecords,
            fields: TypedRecordKind::DebrV131(fields),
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
        pair_bytes: usize,
        pairs: usize,
        opaque: usize,
    ) -> Result<Self, TypedInspectError> {
        let used = size_of::<Inner>()
            .checked_add(edid)
            .and_then(|n| n.checked_add(pair_bytes))
            .and_then(|n| n.checked_add(pairs.checked_mul(size_of::<DebrPair>())?))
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
        let excess = (v.capacity() - n)
            .checked_mul(size_of::<T>())
            .ok_or_else(|| result_budget_error(usize::MAX, self.limit))?;
        self.extra(excess)?;
        Ok(v)
    }

    fn copy(&mut self, b: &[u8]) -> Result<Vec<u8>, TypedInspectError> {
        let mut v = self.reserve(b.len())?;
        v.extend_from_slice(b);
        Ok(v)
    }
}

#[test]
fn debr_checked_precharge_limits() {
    let max = usize::MAX;
    let available = max - size_of::<Inner>();
    let mut exact = Budget::precharge(max, available, 0, 0, 0).unwrap();
    assert_eq!(exact.used, max);
    assert!(exact.extra(1).is_err());
    for limit in [0, 12345, max] {
        for (e, b, p, o) in [
            (max, 0, 0, 0),
            (available, 1, 0, 0),
            (available, 0, 1, 0),
            (available, 0, 0, 1),
            (0, 0, max / size_of::<DebrPair>() + 1, 0),
            (0, 0, 0, max / size_of::<TypedOpaqueField>() + 1),
        ] {
            assert!(matches!(
                Budget::precharge(limit, e, b, p, o).err().unwrap().kind,
                TypedInspectErrorKind::ResultBudgetExceeded {
                    requested_bytes: usize::MAX,
                    budget_bytes
                } if budget_bytes == limit
            ));
        }
    }
}
