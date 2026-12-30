use crate::typed_inspect::{check_result_budget, edid_budget_error, result_budget_error};
use crate::{
    TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedRecordInspectOutput, TypedRecordKind, FOURCC_DNAM as DNAM, FOURCC_EDID as EDID,
    FOURCC_MNAM as MNAM, FOURCC_OBND as OBND,
};
use ck_format::FourCc;
use std::mem::size_of;

pub const FOURCC_TXST: FourCc = FourCc(*b"TXST");
const TX00: FourCc = FourCc(*b"TX00");
const TX01: FourCc = FourCc(*b"TX01");
const TX02: FourCc = FourCc(*b"TX02");
const TX03: FourCc = FourCc(*b"TX03");
const TX04: FourCc = FourCc(*b"TX04");
const TX05: FourCc = FourCc(*b"TX05");
const TX07: FourCc = FourCc(*b"TX07");
const DODT: FourCc = FourCc(*b"DODT");
pub(crate) const VERSIONS: &[u16] = &[
    60, 64, 98, 105, 109, 111, 112, 117, 118, 119, 122, 124, 126, 127, 128, 129, 130, 131,
];
const LAYOUTS: [&[FourCc]; 23] = [
    &[EDID, OBND, TX00, TX01, TX07, DODT, DNAM],
    &[EDID, OBND, DODT, DNAM, MNAM],
    &[EDID, OBND, TX00, TX01, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, TX07, DNAM],
    &[EDID, OBND, TX00, TX07, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, TX03, TX07, DODT, DNAM],
    &[EDID, OBND, DNAM, MNAM],
    &[EDID, OBND, TX00, TX01, TX03, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, TX04, DODT, DNAM],
    &[EDID, OBND, DNAM],
    &[EDID, OBND, TX00, TX01, TX04, TX07, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, TX04, TX02, TX07, DNAM],
    &[EDID, OBND, TX00, DODT, DNAM],
    &[EDID, OBND, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, TX05, TX07, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, TX03, TX07, DNAM],
    &[EDID, OBND, TX00, DNAM, MNAM],
    &[EDID, OBND, TX00, TX01, TX05, DODT, DNAM],
    &[EDID, OBND, TX00, TX01, DNAM],
    &[EDID, OBND, TX00, TX01, TX03, TX04, TX05, TX07, DNAM],
    &[EDID, OBND, TX00, TX01, TX04, TX05, TX07, DNAM],
    &[EDID, OBND, TX00, TX01, TX04, TX07, DNAM],
    &[EDID, OBND, TX00, TX01, TX05, TX07, DNAM],
];
fn orders(version: u16) -> impl Iterator<Item = &'static [FourCc]> {
    let indices: &[usize] = match version {
        60 | 105 | 119 => &[2],
        64 => &[16],
        98 => &[1, 0],
        109 | 118 | 122 => &[1],
        111 | 117 => &[0],
        112 => &[2, 0],
        124 => &[17],
        126 => &[9, 6, 1, 12, 18, 2, 19, 15, 11, 20, 21, 22, 3, 0],
        127 => &[1, 3],
        128 => &[1, 3, 0],
        129 => &[1, 0, 4],
        130 => &[6, 1, 2, 7, 14, 3, 0],
        131 => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        _ => &[],
    };
    indices.iter().map(|&i| LAYOUTS[i])
}
type Field = crate::model_data::ModelRaw<Vec<u8>>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxstV131Fields(Box<[Field]>);
impl TxstV131Fields {
    pub fn raw_fields(&self) -> impl ExactSizeIterator<Item = (TypedFieldFraming, &[u8])> {
        self.0.iter().map(|f| (f.framing, f.raw_bytes()))
    }
    pub fn raw(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.0
            .iter()
            .find(|f| &f.framing.tag.0 == tag)
            .map(Field::raw_bytes)
    }
    pub fn allocated_bytes(&self) -> usize {
        self.0.len() * size_of::<Field>() + self.0.iter().map(|f| f.raw.capacity()).sum::<usize>()
    }
}

type Source<'a> = (TypedFieldFraming, &'a [u8]);
#[derive(Default)]
pub(crate) struct TxstAccumulator<'a> {
    selected: [Option<Source<'a>>; 9],
}

fn layout(
    version: u16,
    tag: FourCc,
    at: Option<(usize, u64)>,
    reason: &'static str,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedTxstLayout {
            tag,
            subrecord_index: at.map(|a| a.0),
            offset: at.map(|a| a.1),
            reason,
        },
        format!("TXST v{version} {tag} {at:?}: {reason}"),
    )
}

impl<'a> TxstAccumulator<'a> {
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
        let bad = |why| layout(version, tag, Some((subrecord_index, h)), why);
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
                format!("duplicate TXST {tag}"),
            ));
        }

        if !orders(version)
            .any(|order| order.get(subrecord_index) == Some(&tag) && self.matches_prefix(order))
        {
            return Err(bad("unexpected_subrecord_order"));
        }
        let expected = match tag {
            OBND => 12,
            DODT => 36,
            DNAM => 2,
            _ => {
                if !matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)) {
                    return Err(bad(match tag {
                        EDID => "invalid_edid_termination",
                        MNAM => "invalid_mnam_termination",
                        _ => "invalid_tx_termination",
                    }));
                }
                f.data_len
            }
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
                format!("TXST {tag} requires {expected} bytes"),
            ));
        }
        self.selected[subrecord_index] = Some((f, b));
        Ok(true)
    }

    pub(crate) fn finish(
        self,
        version: u16,
        limits: TypedInspectLimits,
        decoded_body_bytes: u64,
    ) -> Result<TypedRecordInspectOutput, TypedInspectError> {
        let total_subrecords = self.selected.iter().flatten().count();
        if !orders(version)
            .any(|order| order.len() == total_subrecords && self.matches_prefix(order))
        {
            let missing = if version != 131 {
                orders(version)
                    .find(|o| self.matches_prefix(o))
                    .and_then(|o| o.get(total_subrecords))
                    .copied()
                    .unwrap_or(FOURCC_TXST)
            } else {
                match total_subrecords {
                    0 => EDID,
                    1 => OBND,
                    _ => DNAM,
                }
            };
            return Err(layout(version, missing, None, "missing_required_field"));
        }
        let edid = self.selected[0].unwrap().1;
        if edid.len() > limits.max_edid_bytes {
            return Err(edid_budget_error(edid.len(), limits.max_edid_bytes));
        }
        let limit = limits.max_result_bytes;
        let payload: usize = self.selected.iter().flatten().map(|(_, b)| b.len()).sum();
        let mut used = total_subrecords * size_of::<Field>() + payload;
        check_result_budget(used, limit)?;
        let mut fields = Vec::new();
        fields
            .try_reserve_exact(total_subrecords)
            .map_err(|_| result_budget_error(used, limit))?;
        used = fields.capacity() * size_of::<Field>() + payload;
        check_result_budget(used, limit)?;
        for (framing, bytes) in self.selected.into_iter().flatten() {
            let mut raw = Vec::new();
            raw.try_reserve_exact(bytes.len())
                .map_err(|_| result_budget_error(used, limit))?;
            used += raw.capacity() - bytes.len();
            check_result_budget(used, limit)?;
            raw.extend_from_slice(bytes);
            fields.push(Field { framing, raw });
        }
        let fields = TxstV131Fields(fields.into_boxed_slice());
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_TXST,
            internal_version: version,
            is_compressed: false,
            decoded_body_bytes,
            total_subrecords,
            fields: if version == 131 {
                TypedRecordKind::TxstV131(fields)
            } else {
                TypedRecordKind::TxstLegacy(fields)
            },
            opaque_fields: Vec::new(),
            total_opaque_fields: 0,
            opaque_fields_truncated: false,
        })
    }

    fn matches_prefix(&self, order: &[FourCc]) -> bool {
        self.selected
            .iter()
            .flatten()
            .enumerate()
            .all(|(i, (f, _))| order.get(i) == Some(&f.tag))
    }
}
