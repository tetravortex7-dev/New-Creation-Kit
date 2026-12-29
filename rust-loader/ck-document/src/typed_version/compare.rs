use super::*;

pub(super) fn compare_with_budget(
    scope: Scope,
    left: &TypedVersionSide,
    right: &TypedVersionSide,
    budget: &mut ResultBudget,
) -> Result<(TypedVersionCompareCoverage, TypedVersionCompareOutcome), Error> {
    if scope != Scope::Blocked {
        if let Some(diff) = super::gras::compare(&left.payload, &right.payload, budget)? {
            return Ok((
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::GrasV131(diff),
            ));
        }
        if let (
            TypedVersionPayload::FlorV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::FlorV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) = (&left.payload, &right.payload)
        {
            budget.charge(size_of::<FlorVersionDiff>())?;
            let fields = FlorFieldDiffs {
                edid: diff_edid(Some(lf.edid()), Some(rf.edid())),
                obnd: diff_value(Some(lf.obnd().raw_bytes()), Some(rf.obnd().raw_bytes())),
                modl: diff_value(Some(lf.modl().raw_bytes()), Some(rf.modl().raw_bytes())),
                pnam: diff_value(Some(lf.pnam().raw_bytes()), Some(rf.pnam().raw_bytes())),
                fnam: diff_value(Some(lf.fnam().raw_bytes()), Some(rf.fnam().raw_bytes())),
                pfig: diff_value(Some(lf.pfig().raw_bytes()), Some(rf.pfig().raw_bytes())),
                snam: diff_value(Some(lf.snam().raw_bytes()), Some(rf.snam().raw_bytes())),
            };
            let diff = Box::new(FlorVersionDiff {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: *lo,
                right_opaque_fields: *ro,
                opaque_fields_compared: false,
            });
            return Ok((
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::FlorV131(diff),
            ));
        }

        if let (Some((le, lf, lo)), Some((re, rf, ro))) =
            (furn_parts(&left.payload), furn_parts(&right.payload))
        {
            budget.charge(size_of::<FurnVersionDiff>())?;
            let fields = FurnFieldDiffs {
                edid: diff_edid(Some(le), Some(re)),
                obnd: diff_value(Some(lf[0]), Some(rf[0])),
                modl: diff_value(Some(lf[1]), Some(rf[1])),
                pnam: diff_value(Some(lf[2]), Some(rf[2])),
                fnam: diff_value(Some(lf[3]), Some(rf[3])),
                mnam: diff_value(Some(lf[4]), Some(rf[4])),
                wbdt: diff_value(Some(lf[5]), Some(rf[5])),
            };
            let diff = Box::new(FurnVersionDiff {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: lo,
                right_opaque_fields: ro,
                opaque_fields_compared: false,
            });
            let outcome = if matches!(left.payload, TypedVersionPayload::FurnV131 { .. })
                && matches!(right.payload, TypedVersionPayload::FurnV131 { .. })
            {
                TypedVersionCompareOutcome::FurnV131(diff)
            } else {
                TypedVersionCompareOutcome::FurnLegacy(diff)
            };
            return Ok((TypedVersionCompareCoverage::KnownFieldsOnly, outcome));
        }
        if let (Some((lf, lo)), Some((rf, ro))) =
            (cont_parts(&left.payload), cont_parts(&right.payload))
        {
            budget.charge(size_of::<ContVersionDiff>())?;
            let fields = ContFieldDiffs {
                edid: diff_edid(Some(lf.edid()), Some(rf.edid())),
                obnd: diff_value(Some(lf.obnd().raw_bytes()), Some(rf.obnd().raw_bytes())),
                modl: diff_value(Some(lf.modl().raw_bytes()), Some(rf.modl().raw_bytes())),
                data: diff_value(Some(lf.data().raw_bytes()), Some(rf.data().raw_bytes())),
                snam: diff_value(
                    lf.snam().map(|v| v.raw_bytes()),
                    rf.snam().map(|v| v.raw_bytes()),
                ),
                qnam: diff_value(
                    lf.qnam().map(|v| v.raw_bytes()),
                    rf.qnam().map(|v| v.raw_bytes()),
                ),
            };
            let diff = Box::new(ContVersionDiff {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: lo,
                right_opaque_fields: ro,
                opaque_fields_compared: false,
            });
            let outcome = if matches!(left.payload, TypedVersionPayload::ContV131 { .. })
                && matches!(right.payload, TypedVersionPayload::ContV131 { .. })
            {
                TypedVersionCompareOutcome::ContV131(diff)
            } else {
                TypedVersionCompareOutcome::ContLegacy(diff)
            };
            return Ok((TypedVersionCompareCoverage::KnownFieldsOnly, outcome));
        }
        if let (Some((lf, lo)), Some((rf, ro))) =
            (acti_parts(&left.payload), acti_parts(&right.payload))
        {
            budget.charge(size_of::<ActiVersionDiff>())?;
            let fields = ActiFieldDiffs {
                edid: diff_edid(lf.edid(), rf.edid()),
                obnd: diff_value(Some(lf.obnd().raw_bytes()), Some(rf.obnd().raw_bytes())),
                modl: diff_value(
                    lf.modl().map(|v| v.raw_bytes()),
                    rf.modl().map(|v| v.raw_bytes()),
                ),
                pnam: diff_value(Some(lf.pnam().raw_bytes()), Some(rf.pnam().raw_bytes())),
                snam: diff_value(
                    lf.snam().map(|v| v.raw_bytes()),
                    rf.snam().map(|v| v.raw_bytes()),
                ),
                vnam: diff_value(
                    lf.vnam().map(|v| v.raw_bytes()),
                    rf.vnam().map(|v| v.raw_bytes()),
                ),
                fnam: diff_value(Some(lf.fnam().raw_bytes()), Some(rf.fnam().raw_bytes())),
            };
            let diff = Box::new(ActiVersionDiff {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: lo,
                right_opaque_fields: ro,
                opaque_fields_compared: false,
            });
            let outcome = if matches!(left.payload, TypedVersionPayload::ActiV131 { .. })
                && matches!(right.payload, TypedVersionPayload::ActiV131 { .. })
            {
                TypedVersionCompareOutcome::ActiV131(diff)
            } else {
                TypedVersionCompareOutcome::ActiLegacy(diff)
            };
            return Ok((TypedVersionCompareCoverage::KnownFieldsOnly, outcome));
        }
    }
    Ok(compare_sides(scope, left, right))
}

fn furn_parts(p: &TypedVersionPayload) -> Option<(&TypedEditorId, [&[u8]; 6], usize)> {
    match p {
        TypedVersionPayload::FurnV131 {
            fields,
            total_opaque_fields,
            ..
        } => Some((
            fields.edid(),
            [
                fields.obnd().raw_bytes(),
                fields.modl().raw_bytes(),
                fields.pnam().raw_bytes(),
                fields.fnam().raw_bytes(),
                fields.mnam().raw_bytes(),
                fields.wbdt().raw_bytes(),
            ],
            *total_opaque_fields,
        )),
        TypedVersionPayload::FurnLegacy {
            fields,
            total_opaque_fields,
            ..
        } => Some((
            fields.edid(),
            [
                fields.obnd().raw_bytes(),
                fields.modl().raw_bytes(),
                fields.pnam().raw_bytes(),
                fields.fnam().raw_bytes(),
                fields.mnam().raw_bytes(),
                fields.wbdt().raw_bytes(),
            ],
            *total_opaque_fields,
        )),
        _ => None,
    }
}

fn cont_parts(p: &TypedVersionPayload) -> Option<(&ck_fields::ContFields, usize)> {
    match p {
        TypedVersionPayload::ContV131 {
            fields,
            total_opaque_fields,
            ..
        }
        | TypedVersionPayload::ContLegacy {
            fields,
            total_opaque_fields,
            ..
        } => Some((fields, *total_opaque_fields)),
        _ => None,
    }
}

fn acti_parts(p: &TypedVersionPayload) -> Option<(&ck_fields::ActiFields, usize)> {
    match p {
        TypedVersionPayload::ActiV131 {
            fields,
            total_opaque_fields,
            ..
        }
        | TypedVersionPayload::ActiLegacy {
            fields,
            total_opaque_fields,
            ..
        } => Some((fields, *total_opaque_fields)),
        _ => None,
    }
}

pub(crate) fn compare_sides(
    scope: Scope,
    left: &TypedVersionSide,
    right: &TypedVersionSide,
) -> (TypedVersionCompareCoverage, TypedVersionCompareOutcome) {
    if scope == Scope::Blocked {
        return (
            TypedVersionCompareCoverage::Unavailable,
            TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::Blocked {
                reason: "validation_blocked_typed_version_comparison",
            }),
        );
    }
    if let (Some((lf, lo)), Some((rf, ro))) = (
        door_compare_parts(&left.payload),
        door_compare_parts(&right.payload),
    ) {
        let fields = DoorFieldDiffs {
            edid: diff_edid(Some(lf.edid()), Some(rf.edid())),
            obnd: diff_value(Some(lf.obnd().raw_bytes()), Some(rf.obnd().raw_bytes())),
            modl: diff_value(
                lf.modl().map(|v| v.raw_bytes()),
                rf.modl().map(|v| v.raw_bytes()),
            ),
            snam: diff_value(
                lf.snam().map(|v| v.raw_bytes()),
                rf.snam().map(|v| v.raw_bytes()),
            ),
            anam: diff_value(
                lf.anam().map(|v| v.raw_bytes()),
                rf.anam().map(|v| v.raw_bytes()),
            ),
            fnam: diff_value(Some(lf.fnam().raw_bytes()), Some(rf.fnam().raw_bytes())),
        };
        let outcome = if left.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
            && right.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
        {
            TypedVersionCompareOutcome::DoorV131 {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: lo,
                right_opaque_fields: ro,
                opaque_fields_compared: false,
            }
        } else {
            TypedVersionCompareOutcome::DoorLegacy {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: lo,
                right_opaque_fields: ro,
                opaque_fields_compared: false,
            }
        };
        return (TypedVersionCompareCoverage::KnownFieldsOnly, outcome);
    }
    if let (Some(l), Some(r)) = (
        stat_compare_parts(&left.payload),
        stat_compare_parts(&right.payload),
    ) {
        let fields = StatFieldDiffs {
            edid: diff_edid(l.0, r.0),
            obnd: diff_value(Some(l.1), Some(r.1)),
            modl: diff_value(l.2, r.2),
            dnam: diff_value(Some(l.3), Some(r.3)),
        };
        let outcome = if left.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
            && right.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
        {
            TypedVersionCompareOutcome::StatV131 {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: l.4,
                right_opaque_fields: r.4,
                opaque_fields_compared: false,
            }
        } else {
            TypedVersionCompareOutcome::StatLegacy {
                any_known_field_different: fields.any_known_field_different(),
                fields,
                left_opaque_fields: l.4,
                right_opaque_fields: r.4,
                opaque_fields_compared: false,
            }
        };
        return (TypedVersionCompareCoverage::KnownFieldsOnly, outcome);
    }
    match (&left.payload, &right.payload) {
        (
            TypedVersionPayload::MiscV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            }
            | TypedVersionPayload::MiscLegacy {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::MiscV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            }
            | TypedVersionPayload::MiscLegacy {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = MiscFieldDiffs {
                edid: diff_edid(Some(lf.edid()), Some(rf.edid())),
                obnd: diff_value(Some(lf.obnd().raw_bytes()), Some(rf.obnd().raw_bytes())),
                data: diff_value(Some(lf.data().raw_bytes()), Some(rf.data().raw_bytes())),
            };
            let outcome = if left.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
                && right.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
            {
                TypedVersionCompareOutcome::MiscV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                }
            } else {
                TypedVersionCompareOutcome::MiscLegacy {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                }
            };
            (TypedVersionCompareCoverage::KnownFieldsOnly, outcome)
        }
        (
            TypedVersionPayload::NpcV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            }
            | TypedVersionPayload::NpcLegacy {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::NpcV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            }
            | TypedVersionPayload::NpcLegacy {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = NpcFieldDiffs {
                edid: diff_edid(Some(lf.edid()), Some(rf.edid())),
                obnd: diff_value(Some(lf.obnd().raw_bytes()), Some(rf.obnd().raw_bytes())),
                acbs: diff_value(Some(lf.acbs().raw_bytes()), Some(rf.acbs().raw_bytes())),
                aidt: diff_value(Some(lf.aidt().raw_bytes()), Some(rf.aidt().raw_bytes())),
                data: diff_value(Some(lf.data().raw_bytes()), Some(rf.data().raw_bytes())),
                dnam: diff_value(Some(lf.dnam().raw_bytes()), Some(rf.dnam().raw_bytes())),
            };
            let outcome = if left.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
                && right.provenance.internal_version == FALLOUT4_INTERNAL_VERSION
            {
                TypedVersionCompareOutcome::NpcV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                }
            } else {
                TypedVersionCompareOutcome::NpcLegacy {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                }
            };
            (TypedVersionCompareCoverage::KnownFieldsOnly, outcome)
        }
        (
            TypedVersionPayload::ClasV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::ClasV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = ClasV131FieldDiffs {
                edid: diff_edid(Some(&lf.edid), Some(&rf.edid)),
                full: diff_value(lf.full.map(|v| v.raw_u32()), rf.full.map(|v| v.raw_u32())),
                desc: diff_value(Some(lf.desc.raw_u32()), Some(rf.desc.raw_u32())),
                prps: diff_by(
                    Some(lf.prps.raw_bytes()),
                    Some(rf.prps.raw_bytes()),
                    |a, b| a == b,
                ),
                data: diff_value(Some(lf.data.raw_bytes()), Some(rf.data.raw_bytes())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::ClasV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::RaceV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::RaceV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = RaceV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                data: diff_value(
                    lf.data.as_ref().map(|v| v.raw_bytes()),
                    rf.data.as_ref().map(|v| v.raw_bytes()),
                ),
                bod2: diff_value(lf.bod2.map(|v| v.raw_u32()), rf.bod2.map(|v| v.raw_u32())),
                pnam: diff_value(lf.pnam.map(|v| v.raw_u32()), rf.pnam.map(|v| v.raw_u32())),
                unam: diff_value(lf.unam.map(|v| v.raw_u32()), rf.unam.map(|v| v.raw_u32())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::RaceV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::DobjV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::DobjV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let dnam = diff_value(
                lf.dnam.as_ref().map(|v| &v.entries),
                rf.dnam.as_ref().map(|v| &v.entries),
            );
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::DobjV131 {
                    dnam,
                    any_known_field_different: dnam.is_different(),
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::GmstV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::GmstV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = GmstV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                data: diff_by(
                    lf.data.as_ref(),
                    rf.data.as_ref(),
                    crate::GmstData::same_value,
                ),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::GmstV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::GlobV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::GlobV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = GlobV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                fltv: diff_value(lf.fltv.map(|v| v.raw_bits()), rf.fltv.map(|v| v.raw_bits())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::GlobV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::FactV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            }
            | TypedVersionPayload::FactLegacy {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::FactV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            }
            | TypedVersionPayload::FactLegacy {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let left_version = left.provenance.internal_version;
            let right_version = right.provenance.internal_version;
            if !ck_fields::same_fact_layout(left_version, right_version) {
                return (
                    TypedVersionCompareCoverage::Unavailable,
                    TypedVersionCompareOutcome::Unavailable(
                        TypedVersionCompareUnavailable::IncompatibleFactLayouts {
                            left_version,
                            right_version,
                            reason: "fact_verified_field_sets_differ",
                        },
                    ),
                );
            }
            let fields = FactFieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                data: diff_value(lf.data.map(|v| v.raw_u32()), rf.data.map(|v| v.raw_u32())),
                crgr: diff_value(lf.crgr.map(|v| v.raw_u32()), rf.crgr.map(|v| v.raw_u32())),
                vend: diff_value(lf.vend.map(|v| v.raw_u32()), rf.vend.map(|v| v.raw_u32())),
                venc: diff_value(lf.venc.map(|v| v.raw_u32()), rf.venc.map(|v| v.raw_u32())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                if left_version == 131 && right_version == 131 {
                    TypedVersionCompareOutcome::FactV131 {
                        any_known_field_different: fields.any_known_field_different(),
                        fields,
                        left_opaque_fields: *lo,
                        right_opaque_fields: *ro,
                        opaque_fields_compared: false,
                    }
                } else {
                    TypedVersionCompareOutcome::FactLegacy {
                        any_known_field_different: fields.any_known_field_different(),
                        fields,
                        left_opaque_fields: *lo,
                        right_opaque_fields: *ro,
                        opaque_fields_compared: false,
                    }
                },
            )
        }
        (
            TypedVersionPayload::AvifV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::AvifV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = AvifV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                nam0: diff_value(lf.nam0.map(|v| v.raw_u32()), rf.nam0.map(|v| v.raw_u32())),
                avfl: diff_value(lf.avfl.map(|v| v.raw_u32()), rf.avfl.map(|v| v.raw_u32())),
                nam1: diff_value(lf.nam1.map(|v| v.raw_u32()), rf.nam1.map(|v| v.raw_u32())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::AvifV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::KywdV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::KywdV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = KywdV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                cnam: diff_value(lf.cnam.map(|v| v.raw_u32()), rf.cnam.map(|v| v.raw_u32())),
                tnam: diff_value(lf.tnam.map(|v| v.raw_u32()), rf.tnam.map(|v| v.raw_u32())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::KywdV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (lp, rp)
            if !matches!(lp, TypedVersionPayload::Unavailable(_))
                && !matches!(rp, TypedVersionPayload::Unavailable(_)) =>
        {
            (
                TypedVersionCompareCoverage::Unavailable,
                TypedVersionCompareOutcome::Unavailable(
                    TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                        left_type: left.provenance.record_type,
                        right_type: right.provenance.record_type,
                        reason: "cannot_compare_typed_fields_across_different_record_types",
                    },
                ),
            )
        }
        (lp, rp) => (
            TypedVersionCompareCoverage::Unavailable,
            TypedVersionCompareOutcome::Unavailable(
                TypedVersionCompareUnavailable::SideUnavailable {
                    left_available: !matches!(lp, TypedVersionPayload::Unavailable(_)),
                    right_available: !matches!(rp, TypedVersionPayload::Unavailable(_)),
                    reason: "one_or_both_versions_unavailable_for_typed_comparison",
                },
            ),
        ),
    }
}

fn diff_by<T: Copy>(
    left: Option<T>,
    right: Option<T>,
    equal: impl FnOnce(T, T) -> bool,
) -> TypedFieldDifference {
    match (left, right) {
        (None, None) => TypedFieldDifference::BothAbsent,
        (None, Some(_)) => TypedFieldDifference::AddedOnRight,
        (Some(_), None) => TypedFieldDifference::RemovedOnRight,
        (Some(l), Some(r)) if equal(l, r) => TypedFieldDifference::Same,
        _ => TypedFieldDifference::DifferentValue,
    }
}

fn diff_value<T: Eq + Copy>(left: Option<T>, right: Option<T>) -> TypedFieldDifference {
    diff_by(left, right, |a, b| a == b)
}

fn door_compare_parts(payload: &TypedVersionPayload) -> Option<(&ck_fields::DoorFields, usize)> {
    match payload {
        TypedVersionPayload::DoorLegacy {
            fields,
            total_opaque_fields,
            ..
        }
        | TypedVersionPayload::DoorV131 {
            fields,
            total_opaque_fields,
            ..
        } => Some((fields, *total_opaque_fields)),
        _ => None,
    }
}

fn stat_compare_parts(
    payload: &TypedVersionPayload,
) -> Option<(
    Option<&TypedEditorId>,
    &[u8; 12],
    Option<&[u8]>,
    &[u8],
    usize,
)> {
    match payload {
        TypedVersionPayload::StatV131 {
            fields,
            total_opaque_fields,
            ..
        } => Some((
            fields.edid(),
            fields.obnd().raw_bytes(),
            fields.modl().map(|m| m.raw_bytes()),
            fields.dnam().raw_bytes().as_slice(),
            *total_opaque_fields,
        )),
        TypedVersionPayload::StatLegacy {
            fields,
            total_opaque_fields,
            ..
        } => Some((
            Some(fields.edid()),
            fields.obnd().raw_bytes(),
            fields.modl().map(|m| m.raw_bytes()),
            fields.dnam().raw_bytes(),
            *total_opaque_fields,
        )),
        _ => None,
    }
}

fn diff_edid(left: Option<&TypedEditorId>, right: Option<&TypedEditorId>) -> TypedFieldDifference {
    diff_by(left, right, |a, b| a.raw_bytes() == b.raw_bytes())
}
