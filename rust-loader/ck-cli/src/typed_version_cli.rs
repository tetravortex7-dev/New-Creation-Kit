use crate::catalog_cli::{
    format_form_type, format_namespace_class, format_winner_outcome, parse_form_spec, parse_usize,
    take_optional_revision,
};
use crate::document_cli::format_scope;
use ck_document::{
    Document, Error, TypedEditorId, TypedFieldDifference, TypedFieldOffset, TypedFloatBits,
    TypedInspectionCoverage, TypedOpaqueField, TypedRawU32, TypedVersionCompareCoverage,
    TypedVersionCompareOutcome, TypedVersionCompareUnavailable, TypedVersionComparison,
    TypedVersionInspector, TypedVersionPayload, TypedVersionSide, TypedVersionUnavailable,
    VersionSelector,
};

pub fn dispatch(doc: &Document, tokens: &[String]) -> Option<Result<Vec<String>, Error>> {
    match tokens[0].as_str() {
        "inspect-typed-version" => Some(run_inspect_typed_version(doc, &tokens[1..])),
        "compare-typed-versions" => Some(run_compare_typed_versions(doc, &tokens[1..])),
        _ => None,
    }
}

fn run_inspect_typed_version(doc: &Document, args: &[String]) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let [key, index_arg] = rest else {
        return Err(Error::InvalidSelection(
            "usage: inspect-typed-version [<gen>:<seq>] <namespace>:<local_hex> <version_index>"
                .into(),
        ));
    };
    let (ns, local_id) = parse_form_spec(key)?;
    let version_index = parse_usize(index_arg, "version index")?;
    let source = doc.resolve_selection_by_key(&rev, ns, local_id)?;
    let info = doc.inspect_typed_version(&rev, &source, VersionSelector::Index(version_index))?;
    Ok(format_typed_version_inspector(&info))
}

fn run_compare_typed_versions(doc: &Document, args: &[String]) -> Result<Vec<String>, Error> {
    let (rev, rest) = take_optional_revision(doc, args)?;
    if !doc.is_open() {
        return Err(Error::NoDocument);
    }
    let [key, left_arg, right_arg] = rest else {
        return Err(Error::InvalidSelection(
            "usage: compare-typed-versions [<gen>:<seq>] <namespace>:<local_hex> <left_index> <right_index>"
                .into(),
        ));
    };
    let (ns, local_id) = parse_form_spec(key)?;
    let left_index = parse_usize(left_arg, "left version index")?;
    let right_index = parse_usize(right_arg, "right version index")?;
    let source = doc.resolve_selection_by_key(&rev, ns, local_id)?;
    let cmp = doc.compare_typed_versions(
        &rev,
        &source,
        [
            VersionSelector::Index(left_index),
            VersionSelector::Index(right_index),
        ],
    )?;
    Ok(format_typed_version_comparison(&cmp))
}

fn format_typed_version_inspector(info: &TypedVersionInspector) -> Vec<String> {
    let p = &info.version.provenance;
    let mut lines = vec![format!(
        "cmd=inspect-typed-version status=ok generation={} edit_sequence={} row={} form={}:{:06X} class={} type={} scope={} winner={} versions={} version_index={} plugin={} load_order={} active_plugin={} localized={} winner_version={} tombstone={} kind={:?} raw_id={:08X} record_type={} internal_version={} flags={:08X} compressed={} record_seq={} header_offset={} payload_len={} read_only={} coverage={}",
        info.revision.generation(),
        info.revision.edit_sequence(),
        info.canonical_row,
        info.namespace,
        info.local_id,
        format_namespace_class(info.namespace_class),
        format_form_type(&info.form_type),
        format_scope(info.scope),
        format_winner_outcome(info.winner),
        info.total_versions,
        p.version_index,
        p.plugin_name,
        p.load_order_index,
        p.is_active_plugin,
        p.plugin_localized,
        p.is_winner,
        p.is_tombstone,
        p.contribution_kind,
        p.raw_form_id,
        p.record_type,
        p.internal_version,
        p.flags.raw,
        p.is_compressed,
        p.record_seq,
        p.header_offset,
        p.payload_len,
        info.read_only,
        format_coverage(info.version.coverage)
    )];
    append_version_payload(&mut lines, None, &info.version.payload);
    lines
}

fn format_typed_version_comparison(cmp: &TypedVersionComparison) -> Vec<String> {
    let s = &cmp.source;
    let m = cmp.metadata_differences;
    let mut lines = vec![
        format!(
            "cmd=compare-typed-versions status=ok generation={} edit_sequence={} row={} form={}:{:06X} class={} type={} scope={} winner={} versions={} read_only={} full_record_equality_claimed={} coverage={}",
            cmp.revision.generation(),
            cmp.revision.edit_sequence(),
            s.canonical_row(),
            s.namespace(),
            s.local_id(),
            format_namespace_class(s.namespace_class()),
            format_form_type(&cmp.form_type),
            format_scope(cmp.scope),
            format_winner_outcome(cmp.winner),
            cmp.total_versions,
            cmp.read_only,
            cmp.full_record_equality_claimed,
            format_compare_coverage(cmp.coverage)
        ),
        format!(
            "cmd=typed_version_meta_diff same_version={} plugin_changed={} type_changed={} internal_version_changed={} flags_changed={} compression_changed={} parse_changed={}",
            m.same_version_handle,
            m.contributing_plugin,
            m.record_type,
            m.internal_version,
            m.flags,
            m.compression,
            m.parse_state
        ),
    ];

    match &cmp.outcome {
        TypedVersionCompareOutcome::StatV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        }
        | TypedVersionCompareOutcome::StatLegacy {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::StatV131 { .. }) {
                "stat_v131"
            } else {
                "stat_legacy"
            };
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} dnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.dnam)
            ));
        }
        TypedVersionCompareOutcome::MiscV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        }
        | TypedVersionCompareOutcome::MiscLegacy {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::MiscV131 { .. }) {
                "misc_v131"
            } else {
                "misc_legacy"
            };
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} data={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.data)
            ));
        }
        TypedVersionCompareOutcome::NpcV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        }
        | TypedVersionCompareOutcome::NpcLegacy {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::NpcV131 { .. }) {
                "npc_v131"
            } else {
                "npc_legacy"
            };
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} acbs={} aidt={} data={} dnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.acbs),
                format_field_diff(fields.aidt),
                format_field_diff(fields.data),
                format_field_diff(fields.dnam)
            ));
        }
        TypedVersionCompareOutcome::ClasV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!(
                "cmd=typed_version_diff kind=clas_v131 any_known_field_different={any_known_field_different} edid={} full={} desc={} prps={} data={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.full),
                format_field_diff(fields.desc),
                format_field_diff(fields.prps),
                format_field_diff(fields.data)
            ));
        }
        TypedVersionCompareOutcome::RaceV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!(
                "cmd=typed_version_diff kind=race_v131 any_known_field_different={any_known_field_different} edid={} data={} bod2={} pnam={} unam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.data),
                format_field_diff(fields.bod2),
                format_field_diff(fields.pnam),
                format_field_diff(fields.unam)
            ));
        }
        TypedVersionCompareOutcome::DobjV131 {
            dnam,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!("cmd=typed_version_diff kind=dobj_v131 any_known_field_different={any_known_field_different} dnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",format_field_diff(*dnam)));
        }
        TypedVersionCompareOutcome::GmstV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!(
                "cmd=typed_version_diff kind=gmst_v131 any_known_field_different={any_known_field_different} edid={} data={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.data)
            ));
        }
        TypedVersionCompareOutcome::GlobV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!(
                "cmd=typed_version_diff kind=glob_v131 any_known_field_different={any_known_field_different} edid={} fltv={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.fltv)
            ));
        }
        TypedVersionCompareOutcome::FactV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } | TypedVersionCompareOutcome::FactLegacy {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            let kind=if matches!(cmp.outcome,TypedVersionCompareOutcome::FactV131{..}){"fact_v131"}else{"fact_legacy"};
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} data={} crgr={} vend={} venc={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.data),
                format_field_diff(fields.crgr),
                format_field_diff(fields.vend),
                format_field_diff(fields.venc)
            ));
        }
        TypedVersionCompareOutcome::AvifV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!(
                "cmd=typed_version_diff kind=avif_v131 any_known_field_different={any_known_field_different} edid={} nam0={} avfl={} nam1={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.nam0),
                format_field_diff(fields.avfl),
                format_field_diff(fields.nam1)
            ));
        }
        TypedVersionCompareOutcome::KywdV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            lines.push(format!(
                "cmd=typed_version_diff kind=kywd_v131 any_known_field_different={any_known_field_different} edid={} cnam={} tnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.cnam),
                format_field_diff(fields.tnam)
            ));
        }
        TypedVersionCompareOutcome::Unavailable(reason) => match reason {
            TypedVersionCompareUnavailable::Blocked { reason } => {
                lines.push(format!(
                    "cmd=typed_version_compare_unavailable kind=blocked reason={reason}"
                ));
            }
            TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                left_type,
                right_type,
                reason,
            } => {
                lines.push(format!(
                    "cmd=typed_version_compare_unavailable kind=incompatible_record_types left_type={left_type} right_type={right_type} reason={reason}"
                ));
            }
            TypedVersionCompareUnavailable::IncompatibleFactLayouts{left_version,right_version,reason}=>lines.push(format!("cmd=typed_version_compare_unavailable kind=incompatible_fact_layouts left_version={left_version} right_version={right_version} reason={reason}")),
 TypedVersionCompareUnavailable::SideUnavailable {
                left_available,
                right_available,
                reason,
            } => {
                lines.push(format!(
                    "cmd=typed_version_compare_unavailable kind=side_unavailable left_available={left_available} right_available={right_available} reason={reason}"
                ));
            }
        },
    }

    if cmp
        .sides
        .iter()
        .any(|s| s.provenance.record_type.0 == *b"FACT")
    {
        for line in &mut lines {
            line.push_str(" side=both");
        }
    }
    for (label, side) in [("left", &cmp.sides[0]), ("right", &cmp.sides[1])] {
        append_side(&mut lines, label, side);
    }
    lines
}

fn append_side(lines: &mut Vec<String>, label: &str, side: &TypedVersionSide) {
    let p = &side.provenance;
    lines.push(format!(
        "cmd=typed_version_side side={label} version_index={} plugin={} load_order={} active_plugin={} localized={} winner_version={} tombstone={} kind={:?} raw_id={:08X} record_type={} internal_version={} flags={:08X} compressed={} record_seq={} header_offset={} payload_len={} coverage={}",
        p.version_index,
        p.plugin_name,
        p.load_order_index,
        p.is_active_plugin,
        p.plugin_localized,
        p.is_winner,
        p.is_tombstone,
        p.contribution_kind,
        p.raw_form_id,
        p.record_type,
        p.internal_version,
        p.flags.raw,
        p.is_compressed,
        p.record_seq,
        p.header_offset,
        p.payload_len,
        format_coverage(side.coverage)
    ));
    append_version_payload(lines, Some(label), &side.payload);
}

fn append_version_payload(
    lines: &mut Vec<String>,
    side: Option<&str>,
    payload: &TypedVersionPayload,
) {
    let prefix = side.map_or_else(String::new, |s| format!("side={s} "));
    match payload {
        TypedVersionPayload::StatV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_stat(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::StatLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_stat_legacy(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::MiscV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedVersionPayload::MiscLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_misc(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::NpcV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedVersionPayload::NpcLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_npc(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::ClasV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_clas(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::RaceV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_race(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::FactV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        }
        | TypedVersionPayload::FactLegacy {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_fact(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::AvifV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_version_cli::append_avif(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::DobjV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            crate::typed_inspect_cli::append_dobj(
                lines,
                &prefix,
                *decoded_body_bytes,
                *total_subrecords,
                fields,
                *total_opaque_fields,
                *opaque_fields_truncated,
            );
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::GmstV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            lines.push(format!(
                "cmd=typed_meta {prefix}decoded_bytes={decoded_body_bytes} total_subrecords={total_subrecords} opaque_fields={total_opaque_fields} opaque_truncated={opaque_fields_truncated}"
            ));
            lines.push(format!(
                "cmd=typed_gmst {prefix}edid_present={} data_present={}",
                fields.edid.is_some(),
                fields.data.is_some()
            ));
            if let Some(edid) = &fields.edid {
                lines.push(format_edid(&prefix, edid));
            }
            if let Some(data) = &fields.data {
                lines.push(crate::typed_inspect_cli::format_gmst_data(&prefix, data));
            }
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::GlobV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            lines.push(format!(
                "cmd=typed_meta {prefix}decoded_bytes={decoded_body_bytes} total_subrecords={total_subrecords} opaque_fields={total_opaque_fields} opaque_truncated={opaque_fields_truncated}"
            ));
            lines.push(format!(
                "cmd=typed_glob {prefix}edid_present={} fltv_present={}",
                fields.edid.is_some(),
                fields.fltv.is_some()
            ));
            if let Some(edid) = &fields.edid {
                lines.push(format_edid(&prefix, edid));
            }
            if let Some(fltv) = &fields.fltv {
                lines.push(format_fltv(&prefix, fltv));
            }
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::KywdV131 {
            decoded_body_bytes,
            total_subrecords,
            fields,
            opaque_fields,
            total_opaque_fields,
            opaque_fields_truncated,
        } => {
            lines.push(format!(
                "cmd=typed_meta {prefix}decoded_bytes={decoded_body_bytes} total_subrecords={total_subrecords} opaque_fields={total_opaque_fields} opaque_truncated={opaque_fields_truncated}"
            ));
            lines.push(format!(
                "cmd=typed_kywd {prefix}edid_present={} cnam_present={} tnam_present={}",
                fields.edid.is_some(),
                fields.cnam.is_some(),
                fields.tnam.is_some()
            ));
            if let Some(edid) = &fields.edid {
                lines.push(format_edid(&prefix, edid));
            }
            if let Some(cnam) = &fields.cnam {
                lines.push(format_raw_u32(&prefix, "CNAM", cnam));
            }
            if let Some(tnam) = &fields.tnam {
                lines.push(format_raw_u32(&prefix, "TNAM", tnam));
            }
            for opaque in opaque_fields {
                lines.push(format_opaque(&prefix, opaque));
            }
        }
        TypedVersionPayload::Unavailable(reason) => match reason {
            TypedVersionUnavailable::Blocked { reason } => {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=blocked reason={reason}"
                ));
            }
            TypedVersionUnavailable::IgnoredVersion { reason } => {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=ignored_version reason={reason}"
                ));
            }
            TypedVersionUnavailable::DeletedVersion {
                is_tombstone,
                reason,
            } => {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=deleted_version tombstone={is_tombstone} reason={reason}"
                ));
            }
            TypedVersionUnavailable::UnsupportedRecordType {
                record_type,
                internal_version,
                reason,
            } => {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=unsupported_record_type type={record_type} version={internal_version} reason={reason}"
                ));
            }
            TypedVersionUnavailable::UnsupportedInternalVersion {
                record_type,
                internal_version,
                supported_version,
                supported_versions,
                reason,
            } => {
                if record_type.0 == *b"NPC_"
                    || record_type.0 == *b"MISC"
                    || record_type.0 == *b"STAT"
                {
                    lines.push(format!(
                        "cmd=typed_version_unavailable {prefix}kind=unsupported_version type={record_type} version={internal_version} supported_versions={} reason={reason}",
                        format_supported_versions(supported_versions)
                    ));
                } else {
                    lines.push(format!(
                        "cmd=typed_version_unavailable {prefix}kind=unsupported_version type={record_type} version={internal_version} supported_version={supported_version} reason={reason}"
                    ));
                }
            }
        },
    }
}

mod fields;
pub(crate) use fields::{
    append_avif, append_clas, append_fact, append_misc, append_npc, append_race, append_stat,
    append_stat_legacy, format_supported_versions,
};
use fields::{
    format_compare_coverage, format_coverage, format_edid, format_field_diff, format_fltv,
    format_opaque, format_raw_u32,
};

#[cfg(test)]
mod tests;
