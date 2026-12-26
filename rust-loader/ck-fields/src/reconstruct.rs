use ck_format::{SubrecordSizeKind, FOURCC_XXXX, XXXX_DATA_SIZE};

use crate::types::{
    FieldEntryOwned, FieldEntryView, FieldValueOwned, FieldValueView, LocalizedStringOwned,
    LocalizedStringView, RecordBodyOwned, RecordBodyView, RecordFactsOwned, RecordFactsView,
    SubrecordFraming,
};

fn write_subrecord_prefix(framing: SubrecordFraming, out: &mut Vec<u8>) {
    if let SubrecordSizeKind::Extended { extended_len, .. } = framing.size_kind {
        out.extend_from_slice(&FOURCC_XXXX.0);
        out.extend_from_slice(&XXXX_DATA_SIZE.to_le_bytes());
        out.extend_from_slice(&extended_len.to_le_bytes());
    }
    out.extend_from_slice(&framing.tag.0);
    out.extend_from_slice(&framing.raw_short_len.to_le_bytes());
}

fn parsed_body_byte_len<T>(entries: &[T], framing_of: impl Fn(&T) -> SubrecordFraming) -> usize {
    let mut total: usize = 0;
    for entry in entries {
        if let Some(span) = framing_of(entry).total_span() {
            total = total.saturating_add(usize::try_from(span.len).unwrap_or(0));
        }
    }
    total
}

pub fn reconstruct_body_from_view(facts: &RecordFactsView<'_>) -> Vec<u8> {
    match &facts.body {
        RecordBodyView::OpaqueRecord { raw_body, .. } => raw_body.to_vec(),
        RecordBodyView::Parsed { entries, .. } => {
            let cap = parsed_body_byte_len(entries, |e| e.framing());
            let mut out = Vec::with_capacity(cap);
            for entry in entries {
                match entry {
                    FieldEntryView::Opaque(opaque) => {
                        write_subrecord_prefix(opaque.framing, &mut out);
                        out.extend_from_slice(opaque.raw_bytes);
                    }
                    FieldEntryView::Known { framing, value, .. } => {
                        write_subrecord_prefix(*framing, &mut out);
                        match value {
                            FieldValueView::Hedr(hedr) => hedr.write_to(&mut out),
                            FieldValueView::EditorId(edid) => out.extend_from_slice(edid.raw_bytes),
                            FieldValueView::MasterName(bytes)
                            | FieldValueView::FixedBytes(bytes) => out.extend_from_slice(bytes),
                            FieldValueView::U64(v) => out.extend_from_slice(&v.to_le_bytes()),
                            FieldValueView::U32(v) => out.extend_from_slice(&v.to_le_bytes()),
                            FieldValueView::FormIdRef(fact) => {
                                out.extend_from_slice(&fact.raw_u32().to_le_bytes());
                            }
                            FieldValueView::FormIdArray(facts) => {
                                for fact in facts {
                                    out.extend_from_slice(&fact.raw_u32().to_le_bytes());
                                }
                            }
                            FieldValueView::LocalizedString(LocalizedStringView::Inline {
                                raw_bytes,
                            }) => out.extend_from_slice(raw_bytes),
                            FieldValueView::LocalizedString(LocalizedStringView::StringId {
                                raw_bytes,
                                ..
                            }) => out.extend_from_slice(raw_bytes),
                        }
                    }
                }
            }
            out
        }
    }
}

pub fn reconstruct_body_from_owned(facts: &RecordFactsOwned) -> Option<Vec<u8>> {
    match &facts.body {
        RecordBodyOwned::OpaqueRecord { raw_body, .. } => raw_body.clone(),
        RecordBodyOwned::Parsed { entries, .. } => {
            let cap = parsed_body_byte_len(entries, |e| e.framing());
            let mut out = Vec::with_capacity(cap);
            for entry in entries {
                match entry {
                    FieldEntryOwned::Opaque(opaque) => {
                        let bytes = opaque.raw_bytes.as_ref()?;
                        write_subrecord_prefix(opaque.framing, &mut out);
                        out.extend_from_slice(bytes);
                    }
                    FieldEntryOwned::Known { framing, value, .. } => {
                        write_subrecord_prefix(*framing, &mut out);
                        match value {
                            FieldValueOwned::Hedr(hedr) => hedr.write_to(&mut out),
                            FieldValueOwned::EditorId(edid) => {
                                out.extend_from_slice(&edid.raw_bytes)
                            }
                            FieldValueOwned::MasterName(bytes)
                            | FieldValueOwned::FixedBytes(bytes) => out.extend_from_slice(bytes),
                            FieldValueOwned::U64(v) => out.extend_from_slice(&v.to_le_bytes()),
                            FieldValueOwned::U32(v) => out.extend_from_slice(&v.to_le_bytes()),
                            FieldValueOwned::FormIdRef(fact) => {
                                out.extend_from_slice(&fact.raw_u32().to_le_bytes());
                            }
                            FieldValueOwned::FormIdArray(facts) => {
                                for fact in facts {
                                    out.extend_from_slice(&fact.raw_u32().to_le_bytes());
                                }
                            }
                            FieldValueOwned::LocalizedString(LocalizedStringOwned::Inline {
                                raw_bytes,
                            }) => out.extend_from_slice(raw_bytes),
                            FieldValueOwned::LocalizedString(LocalizedStringOwned::StringId {
                                raw_bytes,
                                ..
                            }) => out.extend_from_slice(raw_bytes),
                        }
                    }
                }
            }
            Some(out)
        }
    }
}
