use crate::typed_inspect::{check_result_budget, edid_budget_error, result_budget_error};
use crate::{
    TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedRecordInspectOutput, TypedRecordKind, FOURCC_EDID as EDID, FOURCC_OBND as OBND,
};
use ck_format::FourCc;
use std::mem::size_of;

pub const FOURCC_SOUN: FourCc = FourCc(*b"SOUN");
const SDSC: FourCc = FourCc(*b"SDSC");
const REPT: FourCc = FourCc(*b"REPT");
const ORDER: [FourCc; 4] = [EDID, OBND, SDSC, REPT];
pub(crate) const VERSIONS: &[u16] = &[
    57, 59, 63, 64, 76, 83, 84, 90, 95, 97, 98, 105, 106, 109, 111, 112, 113, 116, 118, 119, 120,
    126, 127, 128, 129, 130, 131,
];

const fn allows_bare(version: u16) -> bool {
    matches!(
        version,
        57 | 59
            | 63
            | 64
            | 76
            | 83
            | 84
            | 90
            | 95
            | 97
            | 98
            | 105
            | 106
            | 109
            | 111
            | 112
            | 116
            | 118
            | 119
            | 120
            | 126
            | 127
            | 128
            | 129
            | 130
            | 131
    )
}

const fn rept_width(version: u16) -> Option<u64> {
    match version {
        112 => Some(8),
        113 | 116 | 118 | 126 | 127 | 128 | 129 | 130 | 131 => Some(9),
        _ => None,
    }
}

type Field = crate::model_data::ModelRaw<Vec<u8>>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SounV131Fields(Box<[Field]>);
impl SounV131Fields {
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
pub(crate) struct SounAccumulator<'a> {
    selected: [Option<Source<'a>>; 4],
}

fn layout(
    version: u16,
    tag: FourCc,
    at: Option<(usize, u64)>,
    reason: &'static str,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedSounLayout {
            tag,
            subrecord_index: at.map(|a| a.0),
            offset: at.map(|a| a.1),
            reason,
        },
        format!("SOUN v{version} {tag} {at:?}: {reason}"),
    )
}

impl<'a> SounAccumulator<'a> {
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
                format!("duplicate SOUN {tag}"),
            ));
        }

        if ORDER.get(subrecord_index) != Some(&tag)
            || (tag == REPT && rept_width(version).is_none())
        {
            return Err(bad("unexpected_subrecord_order"));
        }
        let expected = match tag {
            OBND => 12,
            SDSC => 4,
            REPT => rept_width(version).unwrap(),
            _ => {
                if !matches!(b.split_last(), Some((&0, text)) if !text.contains(&0)) {
                    return Err(bad("invalid_edid_termination"));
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
                format!("SOUN {tag} requires {expected} bytes"),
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
        let min_subrecords = if allows_bare(version) { 3 } else { 4 };
        if total_subrecords < min_subrecords {
            return Err(layout(
                version,
                ORDER[total_subrecords],
                None,
                "missing_required_field",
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
        let fields = SounV131Fields(fields.into_boxed_slice());
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_SOUN,
            internal_version: version,
            is_compressed: false,
            decoded_body_bytes,
            total_subrecords,
            fields: if version == 131 {
                TypedRecordKind::SounV131(fields)
            } else {
                TypedRecordKind::SounLegacy(fields)
            },
            opaque_fields: Vec::new(),
            total_opaque_fields: 0,
            opaque_fields_truncated: false,
        })
    }
}
