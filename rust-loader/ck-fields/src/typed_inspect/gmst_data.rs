use super::{
    check_result_budget, decode_u32_le_exact, result_budget_error, TypedEditorId,
    TypedFieldFraming, TypedFloatBits, TypedInspectError, TypedRawU32,
};

pub(super) fn decode(
    edid: Option<&TypedEditorId>,
    localized: bool,
    framing: TypedFieldFraming,
    bytes: &[u8],
    offset: u64,
    used: usize,
    limit: usize,
) -> Result<crate::GmstData, TypedInspectError> {
    use crate::GmstData;
    let prefix = edid
        .filter(|e| {
            e.nul_terminated()
                && !e.has_interior_nul()
                && e.text_len() > 1
                && e.text_bytes().is_ascii()
        })
        .map(|e| e.text_bytes()[0]);
    let bits = || decode_u32_le_exact(framing, bytes, offset);
    Ok(match prefix {
        Some(b'f') => GmstData::Float(TypedFloatBits {
            framing,
            raw_bits: bits()?,
        }),
        Some(b'i') => GmstData::IntegerI(TypedRawU32 {
            framing,
            raw_u32: bits()?,
        }),
        Some(b's') if localized && bytes.len() == 4 => GmstData::LocalizedStringId(TypedRawU32 {
            framing,
            raw_u32: bits()?,
        }),
        Some(b'u') => GmstData::IntegerU(TypedRawU32 {
            framing,
            raw_u32: bits()?,
        }),
        _ => {
            let requested = used.saturating_add(bytes.len());
            check_result_budget(requested, limit)?;
            let mut raw = Vec::new();
            raw.try_reserve_exact(bytes.len())
                .map_err(|_| result_budget_error(requested, limit))?;
            check_result_budget(used.saturating_add(raw.capacity()), limit)?;
            raw.extend_from_slice(bytes);
            GmstData::Unsupported { framing, raw }
        }
    })
}
