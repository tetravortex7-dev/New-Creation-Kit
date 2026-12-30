use crate::catalog_cli::{
    format_form_type, format_namespace_class, format_winner_outcome, parse_form_spec,
    take_optional_revision,
};
use crate::document_cli::format_scope;
use ck_document::{
    Document, Error, TypedFormInspector, TypedInspectionCoverage, TypedInspectionPayload,
    TypedInspectionUnavailable,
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
        TypedInspectionPayload::SounV131 {
            fields,
            decoded_body_bytes,
            ..
        }
        | TypedInspectionPayload::SounLegacy {
            fields,
            decoded_body_bytes,
            ..
        } => crate::typed_version_cli::append_soun(&mut lines, "", fields, *decoded_body_bytes),
        TypedInspectionPayload::AddnV131 {
            fields,
            decoded_body_bytes,
            ..
        }
        | TypedInspectionPayload::AddnLegacy {
            fields,
            decoded_body_bytes,
            ..
        } => crate::typed_version_cli::append_addn(&mut lines, "", fields, *decoded_body_bytes),
        TypedInspectionPayload::TxstV131 {
            fields,
            decoded_body_bytes,
            ..
        }
        | TypedInspectionPayload::TxstLegacy {
            fields,
            decoded_body_bytes,
            ..
        } => crate::typed_version_cli::append_txst(&mut lines, "", fields, *decoded_body_bytes),
        TypedInspectionPayload::TreeV126 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_tree(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            push_opaque(&mut lines, opaque_fields);
        }
        TypedInspectionPayload::DebrV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_debr(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            push_opaque(&mut lines, opaque_fields);
        }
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
            push_opaque(&mut lines, opaque_fields);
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
            push_opaque(&mut lines, opaque_fields);
        }
        TypedInspectionPayload::FlorV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_flor(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::MsttV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::MsttLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_model_data(
                "typed_mstt",
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::ScolV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_scol(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields.as_fields(),
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::ScolLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_scol(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::GrasV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_model_data(
                "typed_gras",
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::FurnV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_furn(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::FurnLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_furn_legacy(
                &mut lines,
                "",
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            opaque_fields
                .iter()
                .for_each(|o| lines.push(format_opaque(o)));
        }
        TypedInspectionPayload::ContV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedInspectionPayload::ContLegacy {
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
            crate::typed_version_cli::append_dobj(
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
                lines.push(crate::typed_version_cli::format_edid("", edid));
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
                lines.push(crate::typed_version_cli::format_edid("", edid));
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
                lines.push(crate::typed_version_cli::format_edid("", edid));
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
                if crate::typed_version_cli::lists_observed_versions(&record_type.0) {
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
    let (space, offset) = crate::typed_version_cli::format_offset(frame.offset);
    format!("cmd=typed_field {prefix}tag=DATA index={} space={space} offset={offset} len={} extended={} {value}",frame.subrecord_index,frame.data_len,frame.extended_size)
}

fn format_fltv(fltv: &ck_document::TypedFloatBits) -> String {
    crate::typed_version_cli::format_fltv("", fltv)
}

fn format_raw_u32(tag: &str, field: &ck_document::TypedRawU32) -> String {
    crate::typed_version_cli::format_raw_u32("", tag, field)
}

fn format_opaque(opaque: &ck_document::TypedOpaqueField) -> String {
    crate::typed_version_cli::format_opaque("", opaque)
}

fn push_opaque(lines: &mut Vec<String>, opaque: &[ck_document::TypedOpaqueField]) {
    lines.extend(opaque.iter().map(format_opaque));
}

#[cfg(test)]
mod tests;
