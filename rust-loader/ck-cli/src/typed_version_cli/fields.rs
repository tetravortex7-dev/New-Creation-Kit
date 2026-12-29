use super::*;

fn format_offset(offset: TypedFieldOffset) -> (&'static str, u64) {
    match offset {
        TypedFieldOffset::SourceFile(off) => ("file", off),
        TypedFieldOffset::DecodedBody(off) => ("decoded", off),
    }
}

pub(super) fn format_edid(prefix: &str, edid: &TypedEditorId) -> String {
    let (space, offset) = format_offset(edid.framing.offset);
    format!(
        "cmd=typed_field {prefix}tag=EDID index={} space={space} offset={offset} len={} extended={} nul_terminated={} interior_nul={} utf8_valid={} text={:?}",
        edid.framing.subrecord_index,
        edid.framing.data_len,
        edid.framing.extended_size,
        edid.nul_terminated(),
        edid.has_interior_nul(),
        edid.is_utf8_valid(),
        edid.text_lossy()
    )
}

pub(super) fn format_fltv(prefix: &str, fltv: &TypedFloatBits) -> String {
    let (space, offset) = format_offset(fltv.framing.offset);
    format!(
        "cmd=typed_field {prefix}tag=FLTV index={} space={space} offset={offset} len={} extended={} raw_bits={:08X} f32_view={}",
        fltv.framing.subrecord_index,
        fltv.framing.data_len,
        fltv.framing.extended_size,
        fltv.raw_bits(),
        fltv.as_f32()
    )
}

pub(super) fn format_raw_u32(prefix: &str, tag: &str, field: &TypedRawU32) -> String {
    let (space, offset) = format_offset(field.framing.offset);
    format!(
        "cmd=typed_field {prefix}tag={tag} index={} space={space} offset={offset} len={} extended={} raw_u32={:08X}",
        field.framing.subrecord_index,
        field.framing.data_len,
        field.framing.extended_size,
        field.raw_u32()
    )
}

pub(super) fn format_opaque(prefix: &str, opaque: &TypedOpaqueField) -> String {
    let (space, offset) = format_offset(opaque.framing.offset);
    format!(
        "cmd=typed_opaque {prefix}tag={} index={} space={space} offset={offset} len={} extended={}",
        opaque.framing.tag,
        opaque.framing.subrecord_index,
        opaque.framing.data_len,
        opaque.framing.extended_size
    )
}

pub(crate) fn append_fact(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::FactV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_fact {prefix}edid_present={} data_present={} crgr_present={} vend_present={} venc_present={}",
        fields.edid.is_some(),
        fields.data.is_some(),
        fields.crgr.is_some(),
        fields.vend.is_some(),
        fields.venc.is_some()
    ));
    if let Some(edid) = &fields.edid {
        lines.push(format_edid(prefix, edid));
    }
    for (tag, field) in [
        ("DATA", fields.data.as_ref()),
        ("CRGR", fields.crgr.as_ref()),
        ("VEND", fields.vend.as_ref()),
        ("VENC", fields.venc.as_ref()),
    ] {
        if let Some(value) = field {
            lines.push(format_raw_u32(prefix, tag, value));
        }
    }
}

pub(crate) fn append_avif(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::AvifV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_avif {prefix}edid_present={} nam0_present={} avfl_present={} nam1_present={}",
        fields.edid.is_some(),
        fields.nam0.is_some(),
        fields.avfl.is_some(),
        fields.nam1.is_some()
    ));
    if let Some(edid) = &fields.edid {
        lines.push(format_edid(prefix, edid));
    }
    for (tag, field) in [
        ("NAM0", fields.nam0.as_ref()),
        ("AVFL", fields.avfl.as_ref()),
        ("NAM1", fields.nam1.as_ref()),
    ] {
        if let Some(value) = field {
            lines.push(format_raw_u32(prefix, tag, value));
        }
    }
}

pub(super) fn format_coverage(coverage: TypedInspectionCoverage) -> &'static str {
    match coverage {
        TypedInspectionCoverage::PartialObservedFraming => "partial_observed_framing",
        TypedInspectionCoverage::Unavailable => "unavailable",
    }
}

pub(super) fn format_compare_coverage(coverage: TypedVersionCompareCoverage) -> &'static str {
    match coverage {
        TypedVersionCompareCoverage::KnownFieldsOnly => "known_fields_only",
        TypedVersionCompareCoverage::Unavailable => "unavailable",
    }
}

pub(super) fn format_field_diff(diff: TypedFieldDifference) -> &'static str {
    match diff {
        TypedFieldDifference::BothAbsent => "both_absent",
        TypedFieldDifference::Same => "same",
        TypedFieldDifference::DifferentValue => "different_value",
        TypedFieldDifference::AddedOnRight => "added_on_right",
        TypedFieldDifference::RemovedOnRight => "removed_on_right",
    }
}
