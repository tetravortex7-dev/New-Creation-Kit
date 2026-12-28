use crate::typed_inspect::{check_result_budget, result_budget_error};
use crate::{TypedFieldFraming, TypedInspectError, TypedInspectErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DobjEntry {
    pub code: [u8; 4],
    pub raw_u32: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DobjDnam {
    pub framing: TypedFieldFraming,
    pub entries: Vec<DobjEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DobjV131Fields {
    pub dnam: Option<DobjDnam>,
}

impl DobjDnam {
    pub fn allocated_bytes(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<DobjEntry>()
    }

    pub(crate) fn decode(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
        used: usize,
        limit: usize,
    ) -> Result<Self, TypedInspectError> {
        let chunks = bytes.chunks_exact(8);
        let tail = chunks.remainder().len();
        if tail != 0 {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag: framing.tag,
                    subrecord_index: framing.subrecord_index,
                    expected: 8,
                    actual: tail as u64,
                    offset: offset + (bytes.len() - tail) as u64,
                },
                "incomplete 8-byte DOBJ DNAM entry",
            ));
        }
        let requested = used.saturating_add(
            chunks
                .len()
                .saturating_mul(std::mem::size_of::<DobjEntry>()),
        );
        check_result_budget(requested, limit)?;
        let mut field = Self {
            framing,
            entries: Vec::new(),
        };
        field
            .entries
            .try_reserve_exact(chunks.len())
            .map_err(|_| result_budget_error(requested, limit))?;
        check_result_budget(used.saturating_add(field.allocated_bytes()), limit)?;
        field.entries.extend(chunks.map(|v| DobjEntry {
            code: [v[0], v[1], v[2], v[3]],
            raw_u32: u32::from_le_bytes([v[4], v[5], v[6], v[7]]),
        }));
        Ok(field)
    }
}
