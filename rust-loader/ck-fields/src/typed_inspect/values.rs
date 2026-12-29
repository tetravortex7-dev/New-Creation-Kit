use super::*;
use crate::decode_field::parse_editor_id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedEditorId {
    pub framing: TypedFieldFraming,
    raw_bytes: Vec<u8>,
    text_len: usize,
    nul_terminated: bool,
    has_interior_nul: bool,
    utf8_valid: bool,
}

impl TypedEditorId {
    pub fn allocated_bytes(&self) -> usize {
        self.raw_bytes.capacity()
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw_bytes
    }

    pub fn text_bytes(&self) -> &[u8] {
        &self.raw_bytes[..self.text_len]
    }

    pub const fn text_len(&self) -> usize {
        self.text_len
    }

    pub const fn nul_terminated(&self) -> bool {
        self.nul_terminated
    }

    pub const fn has_interior_nul(&self) -> bool {
        self.has_interior_nul
    }

    pub const fn is_utf8_valid(&self) -> bool {
        self.utf8_valid
    }

    pub const fn is_empty_text(&self) -> bool {
        self.text_len == 0
    }

    pub fn text_utf8(&self) -> Option<&str> {
        if self.utf8_valid {
            std::str::from_utf8(self.text_bytes()).ok()
        } else {
            None
        }
    }

    pub fn text_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.text_bytes())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedFloatBits {
    pub framing: TypedFieldFraming,
    pub(super) raw_bits: u32,
}

impl TypedFloatBits {
    pub const fn raw_bits(&self) -> u32 {
        self.raw_bits
    }

    pub const fn raw_bytes(&self) -> [u8; 4] {
        self.raw_bits.to_le_bytes()
    }

    pub const fn as_f32(&self) -> f32 {
        f32::from_bits(self.raw_bits)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedRawU32 {
    pub framing: TypedFieldFraming,
    pub(crate) raw_u32: u32,
}

impl TypedRawU32 {
    pub fn with_raw_u32(self, raw_u32: u32) -> Self {
        Self { raw_u32, ..self }
    }
    pub const fn raw_u32(&self) -> u32 {
        self.raw_u32
    }

    pub const fn raw_bytes(&self) -> [u8; 4] {
        self.raw_u32.to_le_bytes()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedOpaqueField {
    pub framing: TypedFieldFraming,
}

pub(crate) fn edid_budget_error(requested_bytes: usize, budget_bytes: usize) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        format!("EDID length {requested_bytes} bytes exceeds limit {budget_bytes} bytes"),
    )
}

pub(crate) fn decode_edid(
    framing: TypedFieldFraming,
    raw_bytes: &[u8],
    max_edid_bytes: usize,
) -> Result<TypedEditorId, TypedInspectError> {
    if raw_bytes.len() > max_edid_bytes {
        return Err(edid_budget_error(raw_bytes.len(), max_edid_bytes));
    }
    let parsed = parse_editor_id(raw_bytes);
    let utf8_valid = std::str::from_utf8(parsed.text_bytes).is_ok();
    let mut owned = Vec::new();
    owned.try_reserve_exact(raw_bytes.len()).map_err(|_| {
        TypedInspectError::new(
            TypedInspectErrorKind::EdidBudgetExceeded {
                requested_bytes: raw_bytes.len(),
                budget_bytes: max_edid_bytes,
            },
            "failed to allocate EDID buffer",
        )
    })?;
    owned.extend_from_slice(raw_bytes);
    Ok(TypedEditorId {
        framing,
        raw_bytes: owned,
        text_len: parsed.text_bytes.len(),
        nul_terminated: parsed.nul_terminated,
        has_interior_nul: parsed.has_interior_nul,
        utf8_valid,
    })
}

pub(crate) fn decode_u32_le_exact(
    framing: TypedFieldFraming,
    raw_bytes: &[u8],
    data_offset: u64,
) -> Result<u32, TypedInspectError> {
    if raw_bytes.len() != 4 {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::WrongFieldWidth {
                tag: framing.tag,
                subrecord_index: framing.subrecord_index,
                expected: 4,
                actual: framing.data_len,
                offset: data_offset,
            },
            format!(
                "{} subrecord width {} bytes does not match verified 4-byte framing",
                framing.tag, framing.data_len
            ),
        ));
    }
    Ok(u32::from_le_bytes([
        raw_bytes[0],
        raw_bytes[1],
        raw_bytes[2],
        raw_bytes[3],
    ]))
}

pub(crate) fn result_budget_error(
    requested_bytes: usize,
    budget_bytes: usize,
) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        format!("typed result requires {requested_bytes} dynamic bytes; {budget_bytes} available"),
    )
}

pub(crate) fn check_result_budget(
    requested: usize,
    budget: usize,
) -> Result<(), TypedInspectError> {
    if requested > budget {
        Err(result_budget_error(requested, budget))
    } else {
        Ok(())
    }
}
