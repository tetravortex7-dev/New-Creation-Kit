use crate::catalog_cli::{
    format_form_type, format_namespace_class, format_winner_outcome, parse_form_spec,
    take_optional_revision,
};
use crate::document_cli::format_scope;
use ck_document::{
    Document, Error, TypedEditorId, TypedFieldOffset, TypedFloatBits, TypedFormInspector,
    TypedInspectionCoverage, TypedInspectionPayload, TypedInspectionUnavailable, TypedOpaqueField,
    TypedRawU32,
};

pub fn dispatch(doc: &Document, tokens: &[String]) -> Option<Result<Vec<String>, Error>> {
    if tokens[0] == "inspect-typed" {
        Some(run_inspect_typed(doc, &tokens[1..]))
    } else {
        None
    }
}

fn run_inspect_typed(doc: &Document, args: &[String]) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    let info = match rest.len() {
        0 => doc.inspect_typed_selected(&rev)?,
        1 => {
            let (ns, local_id) = parse_form_spec(&rest[0])?;
            doc.inspect_typed_by_key(&rev, ns, local_id)?
        }
        _ => {
            return Err(Error::InvalidSelection(
                "usage: inspect-typed [<gen>:<seq>] [<namespace>:<local_hex>]".into(),
            ))
        }
    };
    Ok(format_typed_inspector(&info))
}

fn format_typed_inspector(info: &TypedFormInspector) -> Vec<String> {
    let mut lines = Vec::new();
    let winner_plugin = info.winner_source_plugin.as_deref().unwrap_or("-");
    let winner_localized = info
        .winner_plugin_localized
        .map_or_else(|| "-".into(), |v| v.to_string());
    let raw_id = info
        .winner_raw_form_id
        .map_or_else(|| "-".into(), |id| format!("{id:08X}"));
    let version = info
        .winner_internal_version
        .map_or_else(|| "-".into(), |v| v.to_string());
    let flags = info
        .winner_flags
        .map_or_else(|| "-".into(), |f| format!("{:08X}", f.raw));
    let compressed = info
        .winner_is_compressed
        .map_or_else(|| "-".into(), |v| v.to_string());
    let record_seq = info
        .winner_record_seq
        .map_or_else(|| "-".into(), |v| v.to_string());
    let header_offset = info
        .winner_header_offset
        .map_or_else(|| "-".into(), |v| v.to_string());
    let payload_len = info
        .winner_payload_len
        .map_or_else(|| "-".into(), |v| v.to_string());
    let coverage = match info.coverage {
        TypedInspectionCoverage::PartialObservedFraming => "partial_observed_framing",
        TypedInspectionCoverage::Unavailable => "unavailable",
    };

    lines.push(format!(
        "cmd=inspect-typed status=ok generation={} edit_sequence={} row={} form={}:{:06X} class={} type={} scope={} winner={} winner_plugin={} winner_localized={} raw_id={} internal_version={} flags={} compressed={} record_seq={} header_offset={} payload_len={} versions={} read_only={} coverage={}",
        info.revision.generation(),
        info.revision.edit_sequence(),
        info.canonical_row,
        info.namespace,
        info.local_id,
        format_namespace_class(info.namespace_class),
        format_form_type(&info.form_type),
        format_scope(info.scope),
        format_winner_outcome(info.winner),
        winner_plugin,
        winner_localized,
        raw_id,
        version,
        flags,
        compressed,
        record_seq,
        header_offset,
        payload_len,
        info.total_versions,
        info.read_only,
        coverage
    ));

    match &info.payload {
        TypedInspectionPayload::StatV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_stat(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::StatLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_stat_legacy(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::ContV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_cont(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::ActiV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::ActiLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_acti(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::DoorV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::DoorLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_door(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::MiscV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::MiscLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_misc(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::NpcV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::NpcLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_npc(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::ClasV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_clas(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::RaceV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_race(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::FactV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::FactLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_fact(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::AvifV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_avif(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::DobjV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_inspect_cli::append_dobj(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::GmstV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            lines.push(format!(
                "cmd=typed_meta decoded_bytes={decoded_body_bytes} total_subrecords={total_subrecords} opaque_fields={total_opaque_fields} opaque_truncated={opaque_fields_truncated}"
            ));
            lines.push(format!(
                "cmd=typed_gmst edid_present={} data_present={}",
                fields.edid.is_some(),
                fields.data.is_some()
            ));
            if let Some(edid) = &fields.edid {
                lines.push(format_edid(edid));
            }
            if let Some(data) = &fields.data {
                lines.push(format_gmst_data("", data));
            }
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::GlobV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            lines.push(format!(
                "cmd=typed_meta decoded_bytes={decoded_body_bytes} total_subrecords={total_subrecords} opaque_fields={total_opaque_fields} opaque_truncated={opaque_fields_truncated}"
            ));
            lines.push(format!(
                "cmd=typed_glob edid_present={} fltv_present={}",
                fields.edid.is_some(),
                fields.fltv.is_some()
            ));
            if let Some(edid) = &fields.edid {
                lines.push(format_edid(edid));
            }
            if let Some(fltv) = &fields.fltv {
                lines.push(format_fltv(fltv));
            }
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::KywdV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            lines.push(format!(
                "cmd=typed_meta decoded_bytes={decoded_body_bytes} total_subrecords={total_subrecords} opaque_fields={total_opaque_fields} opaque_truncated={opaque_fields_truncated}"
            ));
            lines.push(format!(
                "cmd=typed_kywd edid_present={} cnam_present={} tnam_present={}",
                fields.edid.is_some(),
                fields.cnam.is_some(),
                fields.tnam.is_some()
            ));
            if let Some(edid) = &fields.edid {
                lines.push(format_edid(edid));
            }
            if let Some(cnam) = &fields.cnam {
                lines.push(format_raw_u32("CNAM", cnam));
            }
            if let Some(tnam) = &fields.tnam {
                lines.push(format_raw_u32("TNAM", tnam));
            }
            for opaque in opaque_fields {
                lines.push(format_opaque(opaque));
            }
        }
        TypedInspectionPayload::Unavailable(reason) => match reason {
            TypedInspectionUnavailable::Inactive { winner, reason } => {
                lines.push(format!(
                    "cmd=typed_unavailable kind=inactive winner={} reason={reason}",
                    format_winner_outcome(*winner)
                ));
            }
            TypedInspectionUnavailable::Blocked { reason } => {
                lines.push(format!(
                    "cmd=typed_unavailable kind=blocked reason={reason}"
                ));
            }
            TypedInspectionUnavailable::UnsupportedRecordType {
                record_type,
                internal_version,
                reason,
            } => {
                lines.push(format!(
                    "cmd=typed_unavailable kind=unsupported_record_type type={record_type} version={internal_version} reason={reason}"
                ));
            }
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                record_type,
                internal_version,
                supported_version,
                supported_versions,
                reason,
            } => {
                if record_type.0 == *b"NPC_"
                    || record_type.0 == *b"MISC"
                    || record_type.0 == *b"STAT"
                    || record_type.0 == *b"DOOR"
                    || record_type.0 == *b"ACTI"
                {
                    lines.push(format!(
                        "cmd=typed_unavailable kind=unsupported_version type={record_type} version={internal_version} supported_versions={} reason={reason}",
                        crate::typed_version_cli::format_supported_versions(supported_versions)
                    ));
                } else {
                    lines.push(format!(
                        "cmd=typed_unavailable kind=unsupported_version type={record_type} version={internal_version} supported_version={supported_version} reason={reason}"
                    ));
                }
            }
        },
    }

    lines
}

fn format_offset(offset: TypedFieldOffset) -> (&'static str, u64) {
    match offset {
        TypedFieldOffset::SourceFile(off) => ("file", off),
        TypedFieldOffset::DecodedBody(off) => ("decoded", off),
    }
}

fn format_edid(edid: &TypedEditorId) -> String {
    let (space, offset) = format_offset(edid.framing.offset);
    format!(
        "cmd=typed_field tag=EDID index={} space={space} offset={offset} len={} extended={} nul_terminated={} interior_nul={} utf8_valid={} text={:?}",
        edid.framing.subrecord_index,
        edid.framing.data_len,
        edid.framing.extended_size,
        edid.nul_terminated(),
        edid.has_interior_nul(),
        edid.is_utf8_valid(),
        edid.text_lossy()
    )
}

pub(crate) fn format_gmst_data(prefix: &str, data: &ck_document::GmstData) -> String {
    use ck_document::GmstData::*;
    let (frame, value) = match data {
        Float(v) => (
            v.framing,
            format!(
                "kind=float raw_bits={:08X} f32_view={}",
                v.raw_bits(),
                v.as_f32()
            ),
        ),
        IntegerI(v) => (
            v.framing,
            format!("kind=integer_i raw_u32={:08X}", v.raw_u32()),
        ),
        IntegerU(v) => (
            v.framing,
            format!("kind=integer_u raw_u32={:08X}", v.raw_u32()),
        ),
        LocalizedStringId(v) => (
            v.framing,
            format!(
                "kind=unsupported raw_hex={:08X} representation=localized_string_id raw_u32={:08X}",
                u32::from_be_bytes(v.raw_bytes()),
                v.raw_u32()
            ),
        ),
        Unsupported { framing, raw } => {
            use std::fmt::Write;
            let mut value = String::from("kind=unsupported raw_hex=");
            for byte in raw {
                write!(value, "{byte:02X}").unwrap();
            }
            (*framing, value)
        }
    };
    let (space, offset) = format_offset(frame.offset);
    format!("cmd=typed_field {prefix}tag=DATA index={} space={space} offset={offset} len={} extended={} {value}",frame.subrecord_index,frame.data_len,frame.extended_size)
}

fn format_fltv(fltv: &TypedFloatBits) -> String {
    let (space, offset) = format_offset(fltv.framing.offset);
    format!(
        "cmd=typed_field tag=FLTV index={} space={space} offset={offset} len={} extended={} raw_bits={:08X} f32_view={}",
        fltv.framing.subrecord_index,
        fltv.framing.data_len,
        fltv.framing.extended_size,
        fltv.raw_bits(),
        fltv.as_f32()
    )
}

fn format_raw_u32(tag: &str, field: &TypedRawU32) -> String {
    let (space, offset) = format_offset(field.framing.offset);
    format!(
        "cmd=typed_field tag={tag} index={} space={space} offset={offset} len={} extended={} raw_u32={:08X}",
        field.framing.subrecord_index,
        field.framing.data_len,
        field.framing.extended_size,
        field.raw_u32()
    )
}

fn format_opaque(opaque: &TypedOpaqueField) -> String {
    let (space, offset) = format_offset(opaque.framing.offset);
    format!(
        "cmd=typed_opaque tag={} index={} space={space} offset={offset} len={} extended={}",
        opaque.framing.tag,
        opaque.framing.subrecord_index,
        opaque.framing.data_len,
        opaque.framing.extended_size
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_document::{CancelControl, DocumentConfig, OpenRequest, PluginInput};

    fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
    }

    fn record(tag: &[u8; 4], id: u32, flags: u32, version: u16, body: &[u8]) -> Vec<u8> {
        [
            tag.as_slice(),
            &(body.len() as u32).to_le_bytes(),
            &flags.to_le_bytes(),
            &id.to_le_bytes(),
            &[0; 4],
            &version.to_le_bytes(),
            &[0; 2],
            body,
        ]
        .concat()
    }

    fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
        [
            b"GRUP".as_slice(),
            &((24 + body.len()) as u32).to_le_bytes(),
            tag.as_slice(),
            &[0; 12],
            body.as_slice(),
        ]
        .concat()
    }

    fn tes4(count: u32) -> Vec<u8> {
        let hedr = [
            0.95f32.to_le_bytes(),
            count.to_le_bytes(),
            0x800u32.to_le_bytes(),
        ]
        .concat();
        record(b"TES4", 0, 1, 131, &sub(b"HEDR", &hedr))
    }

    fn tokens(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn cli_inspect_typed_formats_glob_kywd_unavailable_and_errors() {
        let g = record(
            b"GLOB",
            0x0024A3C7,
            0,
            131,
            &[
                sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
                sub(b"FLTV", &[0, 0, 0, 0]),
            ]
            .concat(),
        );
        let k = record(
            b"KYWD",
            0x0024A4C2,
            0,
            131,
            &[
                sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
                sub(b"CNAM", &[0xFF, 0xFF, 0xFF, 0x00]),
                sub(b"TNAM", &[0, 0, 0, 0]),
                sub(b"FULL", &[1, 2, 3, 4]),
            ]
            .concat(),
        );
        let old = record(b"GLOB", 0x801, 0, 130, &sub(b"EDID", b"Old\0"));
        let bad = record(b"GLOB", 0x802, 0, 131, &sub(b"FLTV", &[0, 0]));
        let bytes = [
            tes4(4),
            group(b"GLOB", &[g, old, bad]),
            group(b"KYWD", &[k]),
        ]
        .concat();

        let mut doc = Document::new(DocumentConfig::default());
        assert!(matches!(
            dispatch(&doc, &tokens(&["inspect-typed"])).unwrap(),
            Err(Error::NoDocument)
        ));

        doc.open(
            OpenRequest::new(vec![PluginInput::from_memory("Base.esm", bytes, false)]),
            CancelControl::none(),
        )
        .unwrap();

        let g_lines = dispatch(&doc, &tokens(&["inspect-typed", "base.esm:0024A3C7"]))
            .unwrap()
            .unwrap();
        assert!(g_lines[0].contains("read_only=true coverage=partial_observed_framing"));
        assert!(g_lines
            .iter()
            .any(|l| l.contains("tag=EDID") && l.contains("VRWorkshopShared_IsInstalled")));
        assert!(g_lines
            .iter()
            .any(|l| l.contains("tag=FLTV") && l.contains("raw_bits=00000000")));

        let k_lines = dispatch(
            &doc,
            &tokens(&["inspect-typed", "1:0", "base.esm:0024A4C2"]),
        )
        .unwrap()
        .unwrap();
        assert!(k_lines
            .iter()
            .any(|l| l.contains("tag=CNAM") && l.contains("raw_u32=00FFFFFF")));
        assert!(k_lines
            .iter()
            .any(|l| l.contains("tag=TNAM") && l.contains("raw_u32=00000000")));
        assert!(k_lines
            .iter()
            .any(|l| l.starts_with("cmd=typed_opaque tag=FULL")));

        let u_lines = dispatch(&doc, &tokens(&["inspect-typed", "base.esm:801"]))
            .unwrap()
            .unwrap();
        assert!(u_lines
            .iter()
            .any(|l| l.contains("cmd=typed_unavailable kind=unsupported_version")));

        assert!(matches!(
            dispatch(&doc, &tokens(&["inspect-typed", "base.esm:802"])).unwrap(),
            Err(Error::MalformedRecord(_))
        ));
        assert!(matches!(
            dispatch(
                &doc,
                &tokens(&["inspect-typed", "9:9", "base.esm:0024A3C7"])
            )
            .unwrap(),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            dispatch(&doc, &tokens(&["inspect-typed"])).unwrap(),
            Err(Error::NoSelection)
        ));
        assert!(matches!(
            dispatch(&doc, &tokens(&["inspect-typed", "base.esm:801", "extra"])).unwrap(),
            Err(Error::InvalidSelection(_))
        ));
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
        let mut line=format!("cmd=typed_field {prefix}tag=DNAM index={} space={space} offset={offset} len={} extended={} count={} entries=", f.subrecord_index,f.data_len,f.extended_size,dnam.entries.len());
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
