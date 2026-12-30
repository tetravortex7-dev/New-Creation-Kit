use super::*;

pub(super) fn format_typed_version_comparison(cmp: &TypedVersionComparison) -> Vec<String> {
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
        TypedVersionCompareOutcome::SndrV131(diff) | TypedVersionCompareOutcome::SndrLegacy(diff) => {
            let kind=if matches!(&cmp.outcome,TypedVersionCompareOutcome::SndrV131(_)) {"sndr_v131"} else {"sndr_legacy"};
            let ck_document::SndrVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} cnam={} gnam={} onam={} lnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.cnam),
                format_field_diff(fields.gnam),
                format_field_diff(fields.onam),
                format_field_diff(fields.lnam),
            ));
        }
        TypedVersionCompareOutcome::SounV131(diff) | TypedVersionCompareOutcome::SounLegacy(diff) => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::SounV131(_)) {
                "soun_v131"
            } else {
                "soun_legacy"
            };
            let ck_document::SounVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} sdsc={} rept={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.sdsc),
                format_field_diff(fields.rept),
            ));
        }
        TypedVersionCompareOutcome::AddnV131(diff) | TypedVersionCompareOutcome::AddnLegacy(diff) => {
            let kind=if matches!(cmp.outcome, TypedVersionCompareOutcome::AddnV131(_)) {"addn_v131"} else {"addn_legacy"};
            let ck_document::AddnVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} modt={} data={} snam={} lnam={} dnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.modt),
                format_field_diff(fields.data),
                format_field_diff(fields.snam),
                format_field_diff(fields.lnam),
                format_field_diff(fields.dnam),
            ));
        }
        TypedVersionCompareOutcome::TxstV131(diff) | TypedVersionCompareOutcome::TxstLegacy(diff) => {
            let kind=if matches!(cmp.outcome, TypedVersionCompareOutcome::TxstV131(_)) {"txst_v131"} else {"txst_legacy"};
            let ck_document::TxstVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} tx00={} tx01={} tx02={} tx03={} tx04={} tx05={} tx07={} dodt={} dnam={} mnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.tx00),
                format_field_diff(fields.tx01),
                format_field_diff(fields.tx02),
                format_field_diff(fields.tx03),
                format_field_diff(fields.tx04),
                format_field_diff(fields.tx05),
                format_field_diff(fields.tx07),
                format_field_diff(fields.dodt),
                format_field_diff(fields.dnam),
                format_field_diff(fields.mnam),
            ));
        }
        TypedVersionCompareOutcome::TreeV126(diff) => {
            let ck_document::TreeVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind=tree_v126 any_known_field_different={any_known_field_different} edid={} obnd={} modl={} modt={} pfpc={} cnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),format_field_diff(fields.modl),format_field_diff(fields.modt),format_field_diff(fields.pfpc),format_field_diff(fields.cnam),
            ));
        }
        TypedVersionCompareOutcome::DebrV131(diff) => {
            let ck_document::DebrVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind=debr_v131 any_known_field_different={any_known_field_different} edid={} pairs={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.pairs),
            ));
        }
        TypedVersionCompareOutcome::FlorV131(diff) => {
            let kind = "flor_v131";
            let ck_document::FlorVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} pnam={} fnam={} pfig={} snam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.pnam),
                format_field_diff(fields.fnam),
                format_field_diff(fields.pfig),
                format_field_diff(fields.snam)
            ));
        }
        TypedVersionCompareOutcome::ScolV131(diff)|TypedVersionCompareOutcome::ScolLegacy(diff)=>{
 let kind=if matches!(cmp.outcome,TypedVersionCompareOutcome::ScolV131(_)) {"scol_v131"} else {"scol_legacy"};
            let ck_document::ScolVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} pairs={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.pairs),
            ));
        }
        TypedVersionCompareOutcome::GrasV131(diff)
        | TypedVersionCompareOutcome::MsttV131(diff)
        | TypedVersionCompareOutcome::MsttLegacy(diff) => {
            let kind = match cmp.outcome {
                TypedVersionCompareOutcome::MsttV131(_) => "mstt_v131",
                TypedVersionCompareOutcome::MsttLegacy(_) => "mstt_legacy",
                _ => "gras_v131",
            };
            let ck_document::GrasVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} data={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.data),
            ));
        }
        TypedVersionCompareOutcome::FurnV131(diff)
        | TypedVersionCompareOutcome::FurnLegacy(diff) => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::FurnV131(_)) {
                "furn_v131"
            } else {
                "furn_legacy"
            };
            let ck_document::FurnVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} pnam={} fnam={} mnam={} wbdt={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.pnam),
                format_field_diff(fields.fnam),
                format_field_diff(fields.mnam),
                format_field_diff(fields.wbdt)
            ));
        }
        TypedVersionCompareOutcome::ContV131(diff)
        | TypedVersionCompareOutcome::ContLegacy(diff) => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::ContV131(_)) {
                "cont_v131"
            } else {
                "cont_legacy"
            };
            let ck_document::ContVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} data={} snam={} qnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.data),
                format_field_diff(fields.snam),
                format_field_diff(fields.qnam)
            ));
        }
        TypedVersionCompareOutcome::ActiV131(diff) | TypedVersionCompareOutcome::ActiLegacy(diff) => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::ActiV131(_)) { "acti_v131" } else { "acti_legacy" };
            let ck_document::ActiVersionDiff {
                fields,
                any_known_field_different,
                left_opaque_fields,
                right_opaque_fields,
                opaque_fields_compared,
            } = diff.as_ref();
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} pnam={} snam={} vnam={} fnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.pnam), format_field_diff(fields.snam),format_field_diff(fields.vnam),format_field_diff(fields.fnam)
            ));
        }
        TypedVersionCompareOutcome::DoorV131 {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        }
        | TypedVersionCompareOutcome::DoorLegacy {
            fields,
            any_known_field_different,
            left_opaque_fields,
            right_opaque_fields,
            opaque_fields_compared,
        } => {
            let kind = if matches!(cmp.outcome, TypedVersionCompareOutcome::DoorV131 { .. }) {
                "door_v131"
            } else {
                "door_legacy"
            };
            lines.push(format!(
                "cmd=typed_version_diff kind={kind} any_known_field_different={any_known_field_different} edid={} obnd={} modl={} snam={} anam={} fnam={} left_opaque_fields={left_opaque_fields} right_opaque_fields={right_opaque_fields} opaque_fields_compared={opaque_fields_compared}",
                format_field_diff(fields.edid),
                format_field_diff(fields.obnd),
                format_field_diff(fields.modl),
                format_field_diff(fields.snam),format_field_diff(fields.anam),format_field_diff(fields.fnam)
            ));
        }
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
