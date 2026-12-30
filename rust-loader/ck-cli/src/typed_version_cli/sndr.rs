use super::fields::format_raw_hex;

pub(crate) fn append_sndr(
    lines: &mut Vec<String>,
    prefix: &str,
    decoded: u64,
    total: usize,
    fields: &ck_fields::SndrV131Fields,
    opaque: usize,
    truncated: bool,
) {
    lines.push(format!(
        "cmd=typed_meta {prefix}decoded_bytes={decoded} total_subrecords={total} opaque_fields={opaque} opaque_truncated={truncated}"
    ));
    lines.push(format!(
        "cmd=typed_sndr {prefix}edid_present={} cnam_present={} gnam_present={} onam_present={} lnam_present={}",
        fields.raw(b"EDID").is_some(),
        fields.raw(b"CNAM").is_some(),
        fields.raw(b"GNAM").is_some(),
        fields.raw(b"ONAM").is_some(),
        fields.raw(b"LNAM").is_some(),
    ));
    for (framing, bytes) in fields.raw_fields() {
        lines.push(format_raw_hex(prefix, framing.tag, framing, bytes));
    }
}
