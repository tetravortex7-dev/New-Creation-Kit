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
                reason,
            } => {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=unsupported_version type={record_type} version={internal_version} supported_version={supported_version} reason={reason}"
                ));
            }
        },
    }
}

fn format_coverage(coverage: TypedInspectionCoverage) -> &'static str {
    match coverage {
        TypedInspectionCoverage::PartialObservedFraming => "partial_observed_framing",
        TypedInspectionCoverage::Unavailable => "unavailable",
    }
}

fn format_compare_coverage(coverage: TypedVersionCompareCoverage) -> &'static str {
    match coverage {
        TypedVersionCompareCoverage::KnownFieldsOnly => "known_fields_only",
        TypedVersionCompareCoverage::Unavailable => "unavailable",
    }
}

fn format_field_diff(diff: TypedFieldDifference) -> &'static str {
    match diff {
        TypedFieldDifference::BothAbsent => "both_absent",
        TypedFieldDifference::Same => "same",
        TypedFieldDifference::DifferentValue => "different_value",
        TypedFieldDifference::AddedOnRight => "added_on_right",
        TypedFieldDifference::RemovedOnRight => "removed_on_right",
    }
}

fn format_offset(offset: TypedFieldOffset) -> (&'static str, u64) {
    match offset {
        TypedFieldOffset::SourceFile(off) => ("file", off),
        TypedFieldOffset::DecodedBody(off) => ("decoded", off),
    }
}

fn format_edid(prefix: &str, edid: &TypedEditorId) -> String {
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

fn format_fltv(prefix: &str, fltv: &TypedFloatBits) -> String {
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

fn format_raw_u32(prefix: &str, tag: &str, field: &TypedRawU32) -> String {
    let (space, offset) = format_offset(field.framing.offset);
    format!(
        "cmd=typed_field {prefix}tag={tag} index={} space={space} offset={offset} len={} extended={} raw_u32={:08X}",
        field.framing.subrecord_index,
        field.framing.data_len,
        field.framing.extended_size,
        field.raw_u32()
    )
}

fn format_opaque(prefix: &str, opaque: &TypedOpaqueField) -> String {
    let (space, offset) = format_offset(opaque.framing.offset);
    format!(
        "cmd=typed_opaque {prefix}tag={} index={} space={space} offset={offset} len={} extended={}",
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
    const RECORD_FLAG_DELETED: u32 = 0x0000_0020;
    const RECORD_FLAG_IGNORED: u32 = 0x0000_1000;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static CLI_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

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

    fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
        let hedr = [
            0.95f32.to_le_bytes(),
            count.to_le_bytes(),
            0x800u32.to_le_bytes(),
        ]
        .concat();
        let mut body = sub(b"HEDR", &hedr);
        for m in masters {
            body.extend(sub(b"MAST", m));
            body.extend(sub(b"DATA", &[0; 8]));
        }
        record(b"TES4", 0, flags, 131, &body)
    }

    fn tokens(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn fixture_plugins() -> (Vec<u8>, Vec<u8>) {
        let base = [
            tes4(1, 6, &[]),
            group(
                b"GLOB",
                &[
                    record(
                        b"GLOB",
                        0x0024A3C7,
                        0,
                        131,
                        &[
                            sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
                            sub(b"FLTV", &0x0000_0000u32.to_le_bytes()),
                        ]
                        .concat(),
                    ),
                    record(b"GLOB", 0x00000806, 0, 130, &sub(b"EDID", b"Old\0")),
                ],
            ),
            group(
                b"KYWD",
                &[
                    record(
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
                    ),
                    record(b"KYWD", 0x00000803, 0, 131, &sub(b"EDID", b"DelBase\0")),
                    record(
                        b"KYWD",
                        0x00000804,
                        RECORD_FLAG_IGNORED,
                        131,
                        &sub(b"EDID", b"Ign\0"),
                    ),
                    record(b"KYWD", 0x00000805, 0, 131, &sub(b"EDID", b"ConfK\0")),
                ],
            ),
        ]
        .concat();

        let patch = [
            tes4(0, 5, &[b"Base.esm\0"]),
            group(
                b"GLOB",
                &[
                    record(
                        b"GLOB",
                        0x0024A3C7,
                        0,
                        131,
                        &[
                            sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
                            sub(b"FLTV", &0x8000_0000u32.to_le_bytes()),
                        ]
                        .concat(),
                    ),
                    record(b"GLOB", 0x00000804, 0, 131, &sub(b"EDID", b"AfterIgn\0")),
                    record(b"GLOB", 0x00000805, 0, 131, &sub(b"EDID", b"ConfG\0")),
                ],
            ),
            group(
                b"KYWD",
                &[
                    record(
                        b"KYWD",
                        0x0024A4C2,
                        0,
                        131,
                        &[
                            sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
                            sub(b"CNAM", &[0x01, 0x02, 0x03, 0x00]),
                            sub(b"TNAM", &[0, 0, 0, 0]),
                        ]
                        .concat(),
                    ),
                    record(b"KYWD", 0x00000803, RECORD_FLAG_DELETED, 131, &[]),
                ],
            ),
        ]
        .concat();
        (base, patch)
    }

    #[test]
    fn cli_typed_version_inspect_compare_unavailable_and_errors() {
        let (base, patch) = fixture_plugins();
        let mut doc = Document::new(DocumentConfig::default());
        assert!(matches!(
            dispatch(
                &doc,
                &tokens(&["inspect-typed-version", "base.esm:0024A3C7", "0"])
            )
            .unwrap(),
            Err(Error::NoDocument)
        ));
        assert!(matches!(
            dispatch(
                &doc,
                &tokens(&["compare-typed-versions", "base.esm:0024A3C7", "0", "1"])
            )
            .unwrap(),
            Err(Error::NoDocument)
        ));

        doc.open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base, false),
                PluginInput::from_memory("Patch.esp", patch, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();

        let v0 = dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "1:0", "base.esm:0024A3C7", "0"]),
        )
        .unwrap()
        .unwrap();
        assert!(v0[0].contains("plugin=base.esm") && v0[0].contains("winner_version=false"));
        assert!(v0
            .iter()
            .any(|l| l.contains("tag=FLTV") && l.contains("raw_bits=00000000")));

        let cmp_g = dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "base.esm:0024A3C7", "0", "1"]),
        )
        .unwrap()
        .unwrap();
        assert!(cmp_g[0].contains("full_record_equality_claimed=false coverage=known_fields_only"));
        assert!(cmp_g
            .iter()
            .any(|l| l.contains("cmd=typed_version_diff kind=glob_v131 any_known_field_different=true edid=same fltv=different_value")));

        let cmp_k = dispatch(
            &doc,
            &tokens(&[
                "compare-typed-versions",
                "1:0",
                "base.esm:0024A4C2",
                "0",
                "1",
            ]),
        )
        .unwrap()
        .unwrap();
        assert!(cmp_k.iter().any(|l| {
            l.contains("kind=kywd_v131 any_known_field_different=true edid=same cnam=different_value tnam=same left_opaque_fields=1 right_opaque_fields=0 opaque_fields_compared=false")
        }));

        let cmp_del = dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "base.esm:00000803", "0", "1"]),
        )
        .unwrap()
        .unwrap();
        assert!(cmp_del
            .iter()
            .any(|l| l.contains("cmd=typed_version_compare_unavailable kind=side_unavailable")));
        assert!(cmp_del
            .iter()
            .any(|l| l.contains("side=right kind=deleted_version tombstone=true")));

        let cmp_conf = dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "base.esm:00000805", "0", "1"]),
        )
        .unwrap()
        .unwrap();
        assert!(cmp_conf.iter().any(|l| {
            l.contains("cmd=typed_version_compare_unavailable kind=incompatible_record_types left_type=KYWD right_type=GLOB")
        }));

        let v_old = dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "base.esm:00000806", "0"]),
        )
        .unwrap()
        .unwrap();
        assert!(v_old
            .iter()
            .any(|l| l.contains("cmd=typed_version_unavailable kind=unsupported_version")));

        assert!(matches!(
            dispatch(
                &doc,
                &tokens(&["inspect-typed-version", "base.esm:0024A3C7", "5"])
            )
            .unwrap(),
            Err(Error::InvalidSelection(_))
        ));
        assert!(matches!(
            dispatch(
                &doc,
                &tokens(&["compare-typed-versions", "base.esm:0024A3C7", "0", "bad"])
            )
            .unwrap(),
            Err(Error::InvalidQuery(_))
        ));
        assert!(matches!(
            dispatch(
                &doc,
                &tokens(&[
                    "compare-typed-versions",
                    "9:9",
                    "base.esm:0024A3C7",
                    "0",
                    "1"
                ])
            )
            .unwrap(),
            Err(Error::StaleRevision)
        ));
    }

    #[test]
    fn cli_document_script_scenario_runs_typed_version_commands() {
        let (base, patch) = fixture_plugins();
        let seq = CLI_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "nck-typed-version-cli-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base_path = dir.join("Base.esm");
        let patch_path = dir.join("Patch.esp");
        let script_path = dir.join("scenario.txt");
        fs::write(&base_path, base).unwrap();
        fs::write(&patch_path, patch).unwrap();
        let script = format!(
            "open active=Patch.esp \"{}\" \"{}\"\n\
             select 1:0 base.esm:0024A3C7\n\
             inspect-typed 1:0 base.esm:0024A3C7\n\
             inspect-typed-version 1:0 base.esm:0024A3C7 0\n\
             inspect-typed-version 1:0 base.esm:0024A3C7 1\n\
             compare-typed-versions 1:0 base.esm:0024A3C7 0 1\n\
             compare-typed-versions 1:0 base.esm:0024A4C2 0 1\n\
             compare-typed-versions 1:0 base.esm:00000803 0 1\n\
             compare-typed-versions 1:0 base.esm:00000804 0 1\n\
             compare-typed-versions 1:0 base.esm:00000805 0 1\n\
             expect_err inspect-typed-version 1:0 base.esm:0024A3C7 9\n\
             expect_err compare-typed-versions 9:9 base.esm:0024A3C7 0 1\n\
             expect_err compare-typed-versions 1:0 base.esm:0024A3C7 0 nope\n\
             status\n",
            base_path.display(),
            patch_path.display()
        );
        fs::write(&script_path, script).unwrap();
        let result = crate::document_cli::run_script(&script_path, DocumentConfig::default());
        let _ = fs::remove_dir_all(&dir);
        result.unwrap();
    }
}
