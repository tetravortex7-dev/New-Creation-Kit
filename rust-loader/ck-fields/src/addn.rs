use crate::typed_inspect::{check_result_budget, edid_budget_error, result_budget_error};
use crate::{
    TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedRecordInspectOutput, TypedRecordKind, FOURCC_DATA as DATA, FOURCC_DNAM as DNAM,
    FOURCC_EDID as EDID, FOURCC_MODL as MODL, FOURCC_MODT as MODT, FOURCC_OBND as OBND,
    FOURCC_SNAM as SNAM,
};
use ck_format::FourCc;
use std::mem::size_of;

pub const FOURCC_ADDN: FourCc = FourCc(*b"ADDN");
const LNAM: FourCc = FourCc(*b"LNAM");
pub(crate) const VERSIONS: &[u16] = &[
    72, 96, 99, 109, 111, 112, 116, 118, 119, 120, 122, 124, 126, 127, 128, 129, 130, 131,
];
const LAYOUTS: [&[FourCc]; 6] = [
    &[EDID, OBND, DATA, LNAM, DNAM],
    &[EDID, OBND, MODL, MODT, DATA, DNAM],
    &[EDID, OBND, MODL, MODT, DATA, LNAM, DNAM],
    &[EDID, OBND, MODL, MODT, DATA, SNAM, DNAM],
    &[EDID, OBND, MODL, MODT, DATA, SNAM, LNAM, DNAM],
    &[EDID, OBND, DATA, DNAM],
];
fn widths(version: u16, order: usize) -> &'static [u64] {
    match (version, order) {
        (131, 0)
        | (96 | 109 | 111 | 112 | 116 | 118 | 119 | 120 | 122 | 126 | 127 | 128 | 129 | 130, 0)
        | (128, 5) => &[0],
        (131, 1..=4) => &[20, 32, 44, 56, 68, 80, 92],
        (72, 1) => &[12],
        (99, 1) => &[64],
        (122, 1) => &[28, 40, 52, 64, 76, 88, 100],
        (124, 1) => &[52],
        (126, 1) => &[28, 40, 44, 52, 56, 64, 76, 88],
        (127, 1) => &[44, 68],
        (128, 1) | (129 | 130, 3) => &[44],
        (130, 1) => &[32, 44, 56, 68],
        (119 | 120, 2) => &[16],
        (122, 2) => &[40, 52],
        (126, 2) => &[16, 20, 32, 40, 64, 88],
        (127, 2) => &[20, 68],
        (129, 2) => &[68],
        (130, 2) => &[20],
        _ => &[],
    }
}

type Field = crate::model_data::ModelRaw<Vec<u8>>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddnV131Fields(Box<[Field]>);
impl AddnV131Fields {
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
pub(crate) struct AddnAccumulator<'a> {
    selected: [Option<Source<'a>>; 8],
}

fn layout(
    version: u16,
    tag: FourCc,
    at: Option<(usize, u64)>,
    reason: &'static str,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedAddnLayout {
            tag,
            subrecord_index: at.map(|a| a.0),
            offset: at.map(|a| a.1),
            reason,
        },
        format!("ADDN v{version} {tag} {at:?}: {reason}"),
    )
}

impl<'a> AddnAccumulator<'a> {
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
                format!("duplicate ADDN {tag}"),
            ));
        }

        if !LAYOUTS.iter().enumerate().any(|(i, order)| {
            (version != 131 || i != 5)
                && (version == 131 || i != 4)
                && order.get(subrecord_index) == Some(&tag)
                && self.matches_prefix(order)
        }) {
            return Err(bad("unexpected_subrecord_order"));
        }
        let expected = match tag {
            OBND => 12,
            DATA | SNAM | LNAM | DNAM => 4,
            MODT => {
                if !(1..=4).any(|i| widths(version, i).contains(&f.data_len)) {
                    return Err(bad("unobserved_modt_width"));
                }
                f.data_len
            }
            _ => {
                if !matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)) {
                    return Err(bad(match tag {
                        EDID => "invalid_edid_termination",
                        _ => "invalid_modl_termination",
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
                format!("ADDN {tag} requires {expected} bytes"),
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
        let modt_width = self
            .selected
            .iter()
            .flatten()
            .find(|(f, _)| f.tag == MODT)
            .map(|(f, _)| f.data_len);
        let Some(index) = LAYOUTS
            .iter()
            .position(|order| order.len() == total_subrecords && self.matches_prefix(order))
        else {
            let missing = LAYOUTS
                .iter()
                .enumerate()
                .find(|(idx, order)| {
                    self.matches_prefix(order)
                        && match modt_width {
                            Some(w) => widths(version, *idx).contains(&w),
                            None => !widths(version, *idx).is_empty(),
                        }
                })
                .and_then(|(_, order)| order.get(total_subrecords))
                .copied();
            if version != 131 && missing.is_none() {
                return Err(layout(
                    version,
                    FOURCC_ADDN,
                    None,
                    "unobserved_version_layout_width",
                ));
            }
            return Err(layout(
                version,
                missing.unwrap_or(DNAM),
                None,
                "missing_required_field",
            ));
        };
        let width = modt_width.unwrap_or(0);
        if !widths(version, index).contains(&width) {
            return Err(layout(
                version,
                FOURCC_ADDN,
                None,
                "unobserved_version_layout_width",
            ));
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
        let fields = AddnV131Fields(fields.into_boxed_slice());
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_ADDN,
            internal_version: version,
            is_compressed: false,
            decoded_body_bytes,
            total_subrecords,
            fields: if version == 131 {
                TypedRecordKind::AddnV131(fields)
            } else {
                TypedRecordKind::AddnLegacy(fields)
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
