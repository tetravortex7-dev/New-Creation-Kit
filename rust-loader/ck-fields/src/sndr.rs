use crate::typed_inspect::{check_result_budget, edid_budget_error, result_budget_error};
use crate::{
    TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedInspectLimits,
    TypedOpaqueField, TypedRecordInspectOutput, TypedRecordKind, FOURCC_CNAM as CNAM,
    FOURCC_EDID as EDID, FOURCC_ONAM as ONAM, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_format::FourCc;
use std::mem::size_of;

pub const FOURCC_SNDR: FourCc = FourCc(*b"SNDR");
pub const FOURCC_GNAM: FourCc = FourCc(*b"GNAM");
pub const FOURCC_LNAM: FourCc = FourCc(*b"LNAM");

type Field = crate::model_data::ModelRaw<Vec<u8>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SndrV131Fields(Box<[Field]>);

impl SndrV131Fields {
    pub fn raw_fields(&self) -> impl ExactSizeIterator<Item = (TypedFieldFraming, &[u8])> {
        self.0.iter().map(|f| (f.framing, f.raw_bytes()))
    }

    pub fn raw(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.0
            .iter()
            .find(|f| &f.framing.tag.0 == tag)
            .map(Field::raw_bytes)
    }

    pub fn field(&self, tag: &[u8; 4]) -> Option<(TypedFieldFraming, &[u8])> {
        self.0
            .iter()
            .find(|f| &f.framing.tag.0 == tag)
            .map(|f| (f.framing, f.raw_bytes()))
    }

    pub fn allocated_bytes(&self) -> usize {
        self.0.len() * size_of::<Field>() + self.0.iter().map(|f| f.raw.capacity()).sum::<usize>()
    }
}

type Source<'a> = (TypedFieldFraming, &'a [u8]);

#[derive(Default)]
pub(crate) struct SndrAccumulator<'a> {
    selected: [Option<Source<'a>>; 5],
    count: usize,
}

fn layout(
    version: u16,
    tag: FourCc,
    at: Option<(usize, u64)>,
    reason: &'static str,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::UnsupportedSndrLayout {
            tag,
            subrecord_index: at.map(|a| a.0),
            offset: at.map(|a| a.1),
            reason,
        },
        format!("SNDR v{version} {tag} {at:?}: {reason}"),
    )
}

impl<'a> SndrAccumulator<'a> {
    pub(crate) fn push(
        &mut self,
        version: u16,
        f: TypedFieldFraming,
        h: u64,
        d: u64,
        b: &'a [u8],
    ) -> Result<bool, TypedInspectError> {
        let tag = f.tag;
        if !matches!(tag, EDID | CNAM | FOURCC_GNAM | ONAM | FOURCC_LNAM) {
            return Ok(false);
        }
        let subrecord_index = f.subrecord_index;
        let bad = |why| layout(version, tag, Some((subrecord_index, h)), why);
        if f.extended_size {
            return Err(bad("extended_size_not_supported"));
        }
        if self.selected[..self.count]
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
                format!("duplicate SNDR {tag}"),
            ));
        }
        if tag == EDID {
            if !matches!(b.split_last(), Some((&0, text)) if !text.contains(&0)) {
                return Err(bad("invalid_edid_termination"));
            }
        } else if f.data_len != 4 || b.len() != 4 {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    offset: d,
                    expected: 4,
                    actual: f.data_len,
                },
                format!("SNDR {tag} requires 4 bytes"),
            ));
        }
        self.selected[self.count] = Some((f, b));
        self.count += 1;
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish(
        self,
        version: u16,
        opaque_pending: [Option<TypedOpaqueField>; MAX_TYPED_OPAQUE_FIELDS],
        opaque_count: usize,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
        decoded_body_bytes: u64,
        total_subrecords: usize,
        limits: TypedInspectLimits,
    ) -> Result<TypedRecordInspectOutput, TypedInspectError> {
        let mut tags = [FOURCC_SNDR; 5];
        for (slot, (frame, _)) in tags
            .iter_mut()
            .zip(self.selected[..self.count].iter().flatten())
        {
            *slot = frame.tag;
        }
        let edid = self.selected[..self.count]
            .iter()
            .flatten()
            .find(|(f, _)| f.tag == EDID)
            .map(|(_, bytes)| *bytes);
        if edid.is_none() && !(version == 130 && tags[..self.count] == [CNAM]) {
            return Err(layout(version, EDID, None, "missing_required_field"));
        }
        if !tags[..self.count].contains(&CNAM) {
            return Err(layout(version, CNAM, None, "missing_required_field"));
        }
        if version != crate::FALLOUT4_INTERNAL_VERSION
            && !crate::sndr_legacy::observed(version, &tags[..self.count])
        {
            return Err(layout(
                version,
                FOURCC_SNDR,
                None,
                "unobserved_legacy_selected_layout",
            ));
        }
        if let Some(edid) = edid {
            if edid.len() > limits.max_edid_bytes {
                return Err(edid_budget_error(edid.len(), limits.max_edid_bytes));
            }
        }
        let limit = limits.max_result_bytes;
        let selected_count = self.count;
        let payload = self.selected[..selected_count]
            .iter()
            .flatten()
            .try_fold(0usize, |acc, (_, b)| acc.checked_add(b.len()))
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        let opaque_bytes = opaque_count
            .checked_mul(size_of::<TypedOpaqueField>())
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        let fields_bytes = selected_count
            .checked_mul(size_of::<Field>())
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        let minimum = fields_bytes
            .checked_add(payload)
            .and_then(|n| n.checked_add(opaque_bytes))
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        check_result_budget(minimum, limit)?;

        let mut fields = Vec::new();
        fields
            .try_reserve_exact(selected_count)
            .map_err(|_| result_budget_error(minimum, limit))?;
        let mut used = fields
            .capacity()
            .checked_mul(size_of::<Field>())
            .and_then(|n| n.checked_add(payload))
            .and_then(|n| n.checked_add(opaque_bytes))
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        check_result_budget(used, limit)?;

        for (framing, bytes) in self.selected.into_iter().take(selected_count).flatten() {
            let mut raw = Vec::new();
            raw.try_reserve_exact(bytes.len())
                .map_err(|_| result_budget_error(used, limit))?;
            used = used
                .checked_add(raw.capacity() - bytes.len())
                .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
            check_result_budget(used, limit)?;
            raw.extend_from_slice(bytes);
            fields.push(Field { framing, raw });
        }

        let mut opaque_fields = Vec::new();
        opaque_fields
            .try_reserve_exact(opaque_count)
            .map_err(|_| result_budget_error(used, limit))?;
        let actual_opaque = opaque_fields
            .capacity()
            .checked_mul(size_of::<TypedOpaqueField>())
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        used = used
            .checked_sub(opaque_bytes)
            .and_then(|n| n.checked_add(actual_opaque))
            .ok_or_else(|| result_budget_error(usize::MAX, limit))?;
        check_result_budget(used, limit)?;
        opaque_fields.extend(opaque_pending.into_iter().take(opaque_count).flatten());

        let fields = SndrV131Fields(fields.into_boxed_slice());
        Ok(TypedRecordInspectOutput {
            record_type: FOURCC_SNDR,
            internal_version: version,
            is_compressed: false,
            decoded_body_bytes,
            total_subrecords,
            fields: if version == crate::FALLOUT4_INTERNAL_VERSION {
                TypedRecordKind::SndrV131(fields)
            } else {
                TypedRecordKind::SndrLegacy(fields)
            },
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        })
    }
}
