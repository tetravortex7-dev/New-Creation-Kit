use super::*;

pub(crate) fn format_offset(offset: TypedFieldOffset) -> (&'static str, u64) {
    match offset {
        TypedFieldOffset::SourceFile(off) => ("file", off),
        TypedFieldOffset::DecodedBody(off) => ("decoded", off),
    }
}

pub(crate) fn format_edid(prefix: &str, edid: &TypedEditorId) -> String {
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

pub(crate) fn format_fltv(prefix: &str, fltv: &TypedFloatBits) -> String {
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

pub(crate) fn format_raw_u32(prefix: &str, tag: &str, field: &TypedRawU32) -> String {
    let (space, offset) = format_offset(field.framing.offset);
    format!(
        "cmd=typed_field {prefix}tag={tag} index={} space={space} offset={offset} len={} extended={} raw_u32={:08X}",
        field.framing.subrecord_index,
        field.framing.data_len,
        field.framing.extended_size,
        field.raw_u32()
    )
}

pub(crate) fn format_opaque(prefix: &str, opaque: &TypedOpaqueField) -> String {
    let (space, offset) = format_offset(opaque.framing.offset);
    format!(
        "cmd=typed_opaque {prefix}tag={} index={} space={space} offset={offset} len={} extended={}",
        opaque.framing.tag,
        opaque.framing.subrecord_index,
        opaque.framing.data_len,
        opaque.framing.extended_size
    )
}

pub(super) fn format_raw_hex(
    prefix: &str,
    tag: impl std::fmt::Display,
    framing: ck_document::TypedFieldFraming,
    bytes: &[u8],
) -> String {
    use std::fmt::Write;
    let (space, offset) = format_offset(framing.offset);
    let mut line = format!(
        "cmd=typed_field {prefix}tag={tag} index={} space={space} offset={offset} len={} extended={} raw_hex=",
        framing.subrecord_index, framing.data_len, framing.extended_size
    );
    line.reserve(bytes.len() * 2);
    for byte in bytes {
        write!(line, "{byte:02X}").unwrap();
    }
    line
}

pub(crate) fn format_supported_versions(versions: &[u16]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (i, v) in versions.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        write!(out, "{v}").unwrap();
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn append_stat_common(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    edid: Option<&TypedEditorId>,
    obnd: &ck_document::StatObnd,
    modl: Option<&ck_document::StatModl>,
    dnam_framing: ck_document::TypedFieldFraming,
    dnam_bytes: &[u8],
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_stat {prefix}edid_present={} obnd_present=true modl_present={} dnam_present=true",
        edid.is_some(),
        modl.is_some()
    ));
    if let Some(e) = edid {
        lines.push(format_edid(prefix, e));
    }
    lines.push(format_raw_hex(
        prefix,
        "OBND",
        obnd.framing,
        obnd.raw_bytes(),
    ));
    if let Some(m) = modl {
        lines.push(format_raw_hex(prefix, "MODL", m.framing, m.raw_bytes()));
    }
    lines.push(format_raw_hex(prefix, "DNAM", dnam_framing, dnam_bytes));
}

pub(crate) fn append_stat(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::StatV131Fields,
    opaque: usize,
    truncated: bool,
) {
    append_stat_common(
        lines,
        prefix,
        decoded,
        total,
        fields.edid(),
        fields.obnd(),
        fields.modl(),
        fields.dnam().framing,
        fields.dnam().raw_bytes(),
        opaque,
        truncated,
    );
}

pub(crate) fn append_stat_legacy(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::StatLegacyFields,
    opaque: usize,
    truncated: bool,
) {
    append_stat_common(
        lines,
        prefix,
        decoded,
        total,
        Some(fields.edid()),
        fields.obnd(),
        fields.modl(),
        fields.dnam().framing(),
        fields.dnam().raw_bytes(),
        opaque,
        truncated,
    );
}

#[allow(clippy::too_many_arguments)]
fn append_furn_common(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    edid: &TypedEditorId,
    raw_fields: [(ck_document::TypedFieldFraming, &[u8]); 6],
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_furn {prefix}edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true mnam_present=true wbdt_present=true"
    ));
    lines.push(format_edid(prefix, edid));
    for (frame, raw) in raw_fields {
        lines.push(format_raw_hex(prefix, frame.tag, frame, raw));
    }
}

pub(crate) fn append_flor(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::FlorV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_flor {prefix}edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true pfig_present=true snam_present=true"
    ));
    lines.push(format_edid(prefix, fields.edid()));
    for (frame, raw) in [
        (fields.obnd().framing, fields.obnd().raw_bytes()),
        (fields.modl().framing, fields.modl().raw_bytes()),
        (fields.pnam().framing, fields.pnam().raw_bytes()),
        (fields.fnam().framing, fields.fnam().raw_bytes()),
        (fields.pfig().framing, fields.pfig().raw_bytes()),
        (fields.snam().framing, fields.snam().raw_bytes()),
    ] {
        lines.push(format_raw_hex(prefix, frame.tag, frame, raw));
    }
}

pub(crate) fn append_model_data<const N: usize>(
    command: &str,
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_fields::ModelFields<N>,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd={command} {prefix}edid_present=true obnd_present=true modl_present=true data_present=true"
    ));
    lines.push(format_edid(prefix, fields.edid()));
    for (frame, raw) in [
        (fields.obnd().framing, fields.obnd().raw_bytes()),
        (fields.modl().framing, fields.modl().raw_bytes()),
        (fields.data().framing, fields.data().raw_bytes()),
    ] {
        lines.push(format_raw_hex(prefix, frame.tag, frame, raw));
    }
}

pub(crate) fn append_furn(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::FurnV131Fields,
    opaque: usize,
    truncated: bool,
) {
    append_furn_common(
        lines,
        prefix,
        decoded,
        total,
        fields.edid(),
        [
            (fields.obnd().framing, fields.obnd().raw_bytes()),
            (fields.modl().framing, fields.modl().raw_bytes()),
            (fields.pnam().framing, fields.pnam().raw_bytes()),
            (fields.fnam().framing, fields.fnam().raw_bytes()),
            (fields.mnam().framing, fields.mnam().raw_bytes()),
            (fields.wbdt().framing, fields.wbdt().raw_bytes()),
        ],
        opaque,
        truncated,
    );
}

pub(crate) fn append_furn_legacy(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::FurnLegacyFields,
    opaque: usize,
    truncated: bool,
) {
    append_furn_common(
        lines,
        prefix,
        decoded,
        total,
        fields.edid(),
        [
            (fields.obnd().framing, fields.obnd().raw_bytes()),
            (fields.modl().framing, fields.modl().raw_bytes()),
            (fields.pnam().framing, fields.pnam().raw_bytes()),
            (fields.fnam().framing, fields.fnam().raw_bytes()),
            (fields.mnam().framing, fields.mnam().raw_bytes()),
            (fields.wbdt().framing(), fields.wbdt().raw_bytes()),
        ],
        opaque,
        truncated,
    );
}

pub(crate) fn append_cont(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::ContFields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!("cmd=typed_cont {prefix}edid_present=true obnd_present=true modl_present=true data_present=true snam_present={} qnam_present={}",fields.snam().is_some(),fields.qnam().is_some()));
    lines.push(format_edid(prefix, fields.edid()));
    for (frame, raw) in [
        Some((fields.obnd().framing, fields.obnd().raw_bytes())),
        Some((fields.modl().framing, fields.modl().raw_bytes())),
        Some((fields.data().framing, fields.data().raw_bytes())),
        fields.snam().map(|v| (v.framing, v.raw_bytes())),
        fields.qnam().map(|v| (v.framing, v.raw_bytes())),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(format_raw_hex(prefix, frame.tag, frame, raw));
    }
}

pub(crate) fn append_acti(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::ActiV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!("cmd=typed_acti {prefix}edid_present={} obnd_present=true modl_present={} pnam_present=true snam_present={} vnam_present={} fnam_present=true",fields.edid().is_some(),fields.modl().is_some(),fields.snam().is_some(),fields.vnam().is_some()));
    if let Some(edid) = fields.edid() {
        lines.push(format_edid(prefix, edid));
    }
    for (frame, raw) in [
        Some((fields.obnd().framing, fields.obnd().raw_bytes())),
        fields.modl().map(|v| (v.framing, v.raw_bytes())),
        Some((fields.pnam().framing, fields.pnam().raw_bytes())),
        fields.snam().map(|v| (v.framing, v.raw_bytes())),
        fields.vnam().map(|v| (v.framing, v.raw_bytes())),
        Some((fields.fnam().framing, fields.fnam().raw_bytes())),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(format_raw_hex(prefix, frame.tag, frame, raw));
    }
}

pub(crate) fn append_door(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::DoorFields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!("cmd=typed_door {prefix}edid_present=true obnd_present=true modl_present={} snam_present={} anam_present={} fnam_present=true",fields.modl().is_some(),fields.snam().is_some(),fields.anam().is_some()));
    lines.push(format_edid(prefix, fields.edid()));
    for (frame, raw) in [
        Some((fields.obnd().framing, fields.obnd().raw_bytes())),
        fields.modl().map(|v| (v.framing, v.raw_bytes())),
        fields.snam().map(|v| (v.framing, v.raw_bytes())),
        fields.anam().map(|v| (v.framing, v.raw_bytes())),
        Some((fields.fnam().framing, fields.fnam().raw_bytes())),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(format_raw_hex(prefix, frame.tag, frame, raw));
    }
}

pub(crate) fn append_misc(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::MiscFields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_misc {prefix}edid_present=true obnd_present=true data_present=true"
    ));
    lines.push(format_edid(prefix, fields.edid()));
    lines.push(format_raw_hex(
        prefix,
        "OBND",
        fields.obnd().framing,
        fields.obnd().raw_bytes(),
    ));
    lines.push(format_raw_hex(
        prefix,
        "DATA",
        fields.data().framing,
        fields.data().raw_bytes(),
    ));
}

pub(crate) fn append_npc(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::NpcFields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_npc {prefix}edid_present=true obnd_present=true acbs_present=true aidt_present=true data_present=true dnam_present=true"
    ));
    lines.push(format_edid(prefix, fields.edid()));
    lines.push(format_raw_hex(
        prefix,
        "OBND",
        fields.obnd().framing,
        fields.obnd().raw_bytes(),
    ));
    lines.push(format_raw_hex(
        prefix,
        "ACBS",
        fields.acbs().framing,
        fields.acbs().raw_bytes(),
    ));
    lines.push(format_raw_hex(
        prefix,
        "AIDT",
        fields.aidt().framing,
        fields.aidt().raw_bytes(),
    ));
    lines.push(format_raw_hex(
        prefix,
        "DATA",
        fields.data().framing,
        fields.data().raw_bytes(),
    ));
    lines.push(format_raw_hex(
        prefix,
        "DNAM",
        fields.dnam().framing,
        fields.dnam().raw_bytes(),
    ));
}

pub(crate) fn append_clas(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::ClasV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_clas {prefix}edid_present=true full_present={} desc_present=true prps_present=true data_present=true",
        fields.full.is_some()
    ));
    lines.push(format_edid(prefix, &fields.edid));
    if let Some(full) = &fields.full {
        lines.push(format_raw_u32(prefix, "FULL", full));
    }
    lines.push(format_raw_u32(prefix, "DESC", &fields.desc));
    lines.push(format_raw_hex(
        prefix,
        "PRPS",
        fields.prps.framing,
        fields.prps.raw_bytes(),
    ));
    lines.push(format_raw_hex(
        prefix,
        "DATA",
        fields.data.framing,
        fields.data.raw_bytes(),
    ));
}

pub(crate) fn append_race(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::RaceV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_race {prefix}edid_present={} data_present={} bod2_present={} pnam_present={} unam_present={}",
        fields.edid.is_some(),
        fields.data.is_some(),
        fields.bod2.is_some(),
        fields.pnam.is_some(),
        fields.unam.is_some()
    ));
    if let Some(edid) = &fields.edid {
        lines.push(format_edid(prefix, edid));
    }
    if let Some(data) = &fields.data {
        lines.push(format_raw_hex(
            prefix,
            "DATA",
            data.framing,
            data.raw_bytes(),
        ));
    }
    for (tag, field) in [
        ("BOD2", fields.bod2.as_ref()),
        ("PNAM", fields.pnam.as_ref()),
        ("UNAM", fields.unam.as_ref()),
    ] {
        if let Some(value) = field {
            lines.push(format_raw_u32(prefix, tag, value));
        }
    }
}

pub(crate) fn append_fact(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::FactFields,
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

pub(crate) fn append_dobj(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_document::DobjV131Fields,
    opaque: usize,
    truncated: bool,
) {
    use std::fmt::Write;
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_dobj {prefix}dnam_present={}",
        fields.dnam.is_some()
    ));
    if let Some(dnam) = &fields.dnam {
        let f = dnam.framing;
        let (space, offset) = format_offset(f.offset);
        let mut line = format!("cmd=typed_field {prefix}tag=DNAM index={} space={space} offset={offset} len={} extended={} count={} entries=", f.subrecord_index, f.data_len, f.extended_size, dnam.entries.len());
        line.reserve(18 * dnam.entries.len());
        for (i, entry) in dnam.entries.iter().enumerate() {
            if i != 0 {
                line.push(',');
            }
            for byte in entry.code {
                write!(line, "{byte:02X}").unwrap();
            }
            write!(line, ":{:08X}", entry.raw_u32).unwrap();
        }
        lines.push(line);
    }
}

pub(crate) fn append_scol(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_fields::ScolFields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_scol {prefix}edid_present=true obnd_present=true modl_present={} pair_count={}",
        fields.modl().is_some(),
        fields.pairs().len()
    ));
    lines.push(format_edid(prefix, fields.edid()));
    let mut push = |frame: ck_document::TypedFieldFraming, b: &[u8]| {
        lines.push(format_raw_hex(prefix, frame.tag, frame, b))
    };
    push(fields.obnd().framing, fields.obnd().raw_bytes());
    if let Some(m) = fields.modl() {
        push(m.framing, m.raw_bytes());
    }
    for pair in fields.pairs() {
        push(pair.onam.framing, pair.onam.raw_bytes());
        push(pair.data.framing, pair.data.raw_bytes());
    }
}

pub(crate) fn append_debr(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_fields::DebrV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!(
        "cmd=typed_debr {prefix}edid_present=true pair_count={}",
        fields.pairs().len()
    ));
    lines.push(format_edid(prefix, fields.edid()));
    for pair in fields.pairs() {
        lines.push(format_raw_hex(
            prefix,
            pair.data.framing.tag,
            pair.data.framing,
            pair.data.raw_bytes(),
        ));
        lines.push(format_raw_hex(
            prefix,
            pair.modt.framing.tag,
            pair.modt.framing,
            pair.modt.raw_bytes(),
        ));
    }
}

pub(crate) fn append_tree(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_fields::TreeV126Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"));
    lines.push(format!("cmd=typed_tree {prefix}edid_present=true"));
    for (framing, bytes) in fields.raw_fields() {
        lines.push(format_raw_hex(prefix, framing.tag, framing, bytes));
    }
}

pub(crate) fn append_txst(
    lines: &mut Vec<String>,
    prefix: &str,
    fields: &ck_fields::TxstV131Fields,
    decoded: u64,
) {
    let total = fields.raw_fields().len();
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields=0 opaque_truncated=false"));
    lines.push(format!("cmd=typed_txst {prefix}edid_present=true"));
    for (framing, bytes) in fields.raw_fields() {
        lines.push(format_raw_hex(prefix, framing.tag, framing, bytes));
    }
}

pub(crate) fn append_soun(
    lines: &mut Vec<String>,
    prefix: &str,
    fields: &ck_fields::SounV131Fields,
    decoded: u64,
) {
    let total = fields.raw_fields().len();
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields=0 opaque_truncated=false"));
    lines.push(format!("cmd=typed_soun {prefix}edid_present=true"));
    for (framing, bytes) in fields.raw_fields() {
        lines.push(format_raw_hex(prefix, framing.tag, framing, bytes));
    }
}
pub(crate) fn append_addn(
    lines: &mut Vec<String>,
    prefix: &str,
    fields: &ck_fields::AddnV131Fields,
    decoded: u64,
) {
    let total = fields.raw_fields().len();
    lines.push(format!("cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields=0 opaque_truncated=false"));
    lines.push(format!("cmd=typed_addn {prefix}edid_present=true"));
    for (framing, bytes) in fields.raw_fields() {
        lines.push(format_raw_hex(prefix, framing.tag, framing, bytes));
    }
}

pub(crate) fn lists_observed_versions(tag: &[u8; 4]) -> bool {
    matches!(
        tag,
        b"NPC_"
            | b"MISC"
            | b"STAT"
            | b"DOOR"
            | b"ACTI"
            | b"CONT"
            | b"FURN"
            | b"MSTT"
            | b"SCOL"
            | b"ADDN"
            | b"TXST"
            | b"SOUN"
            | b"SNDR"
    )
}
