use super::*;
pub(super) fn check_supported_header(header: RecordHeader) -> Result<(), TypedInspectError> {
    if !is_supported_typed_record_type(header.record_type) {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedRecordType {
                record_type: header.record_type,
                internal_version: header.internal_version,
            },
            format!(
                "record type {} is not supported by typed GLOB/KYWD/GMST/DOBJ/AVIF/FACT/RACE/CLAS/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN/FLOR/GRAS/MSTT/SCOL/DEBR v{} inspector",
                header.record_type, FALLOUT4_INTERNAL_VERSION
            ),
        ));
    }
    if let Some(reason) =
        crate::unsupported_version_reason(header.record_type, header.internal_version)
    {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: header.record_type,
                internal_version: header.internal_version,
                supported_version: if header.record_type == crate::FOURCC_TREE {
                    126
                } else {
                    FALLOUT4_INTERNAL_VERSION
                },
                supported_versions: crate::supported_internal_versions(header.record_type),
            },
            format!(
                "record type {} internal version {} is not supported ({})",
                header.record_type, header.internal_version, reason
            ),
        ));
    }
    if header.record_type == FOURCC_CONT && header.is_compressed() {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: FOURCC_CONT,
                subrecord_index: None,
                offset: None,
                reason: "compressed_cont_not_supported",
            },
            format!(
                "CONT v{} compressed record not supported",
                header.internal_version
            ),
        ));
    }
    if header.record_type == FOURCC_FURN && header.is_compressed() {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedFurnLayout {
                tag: FOURCC_FURN,
                subrecord_index: None,
                offset: None,
                reason: "compressed_furn_not_supported",
            },
            format!(
                "FURN v{} compressed record not supported",
                header.internal_version
            ),
        ));
    }
    if header.record_type == FOURCC_FLOR && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_flor_not_supported"
        } else {
            "unobserved_flor_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedFlorLayout {
                tag: FOURCC_FLOR,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!("FLOR v131 flags {:#010x}: {reason}", header.flags),
        ));
    }
    if header.record_type == FOURCC_MSTT
        && !crate::model_data::is_observed_mstt_flags(header.internal_version, header.flags)
    {
        let reason = if header.is_compressed() {
            "compressed_mstt_not_supported"
        } else {
            "unobserved_mstt_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedMsttLayout {
                tag: FOURCC_MSTT,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!(
                "MSTT v{} flags {:#010x}: {reason}",
                header.internal_version, header.flags
            ),
        ));
    }
    if header.record_type == crate::FOURCC_SCOL
        && !matches!(
            (header.internal_version, header.flags),
            (71 | 126, 0)
                | (
                    131,
                    0 | 0x400 | 0x10 | 0x4000000 | 0x8000000 | 0x8000010 | 0x2000000
                )
        )
    {
        let reason = if header.is_compressed() {
            "compressed_scol_not_supported"
        } else {
            "unobserved_scol_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedScolLayout {
                tag: crate::FOURCC_SCOL,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!(
                "SCOL v{} flags {:#010x}: {reason}",
                header.internal_version, header.flags
            ),
        ));
    }
    if header.record_type == crate::FOURCC_SNDR && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_sndr_not_supported"
        } else {
            "unobserved_sndr_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedSndrLayout {
                tag: crate::FOURCC_SNDR,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!(
                "SNDR v{} flags {:#010x}: {reason}",
                header.internal_version, header.flags
            ),
        ));
    }
    if header.record_type == crate::FOURCC_SOUN && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_soun_not_supported"
        } else {
            "unobserved_soun_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedSounLayout {
                tag: crate::FOURCC_SOUN,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!(
                "SOUN v{} flags {:#010x}: {reason}",
                header.internal_version, header.flags
            ),
        ));
    }
    if header.record_type == crate::FOURCC_ADDN && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_addn_not_supported"
        } else {
            "unobserved_addn_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedAddnLayout {
                tag: crate::FOURCC_ADDN,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!(
                "ADDN v{} flags {:#010x}: {reason}",
                header.internal_version, header.flags
            ),
        ));
    }
    if header.record_type == crate::FOURCC_TXST && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_txst_not_supported"
        } else {
            "unobserved_txst_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedTxstLayout {
                tag: crate::FOURCC_TXST,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!(
                "TXST v{} flags {:#010x}: {reason}",
                header.internal_version, header.flags
            ),
        ));
    }
    if header.record_type == crate::FOURCC_TREE && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_tree_not_supported"
        } else {
            "unobserved_tree_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedTreeLayout {
                tag: crate::FOURCC_TREE,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!("TREE v126 flags {:#010x}: {reason}", header.flags),
        ));
    }
    if header.record_type == crate::FOURCC_DEBR && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_debr_not_supported"
        } else {
            "unobserved_debr_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedDebrLayout {
                tag: crate::FOURCC_DEBR,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!("DEBR v131 flags {:#010x}: {reason}", header.flags),
        ));
    }
    if header.record_type == FOURCC_GRAS && header.flags != 0 {
        let reason = if header.is_compressed() {
            "compressed_gras_not_supported"
        } else {
            "unobserved_gras_flags"
        };
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedGrasLayout {
                tag: FOURCC_GRAS,
                subrecord_index: None,
                offset: None,
                reason,
            },
            format!("GRAS v131 flags {:#010x}: {reason}", header.flags),
        ));
    }
    Ok(())
}
