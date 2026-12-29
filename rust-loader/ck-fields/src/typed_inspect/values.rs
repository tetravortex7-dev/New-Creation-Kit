use super::*;
use crate::decode_field::parse_editor_id;

pub(super) fn edid_budget_error(requested_bytes: usize, budget_bytes: usize) -> TypedInspectError {
    TypedInspectError::new(
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        format!("EDID length {requested_bytes} bytes exceeds limit {budget_bytes} bytes"),
    )
}

pub(super) fn decode_edid(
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

pub(super) fn decode_u32_le_exact(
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
