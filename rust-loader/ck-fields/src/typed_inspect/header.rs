use super::*;
pub(super) fn check_supported_header(header: RecordHeader) -> Result<(), TypedInspectError> {
    if !is_supported_typed_record_type(header.record_type) {
        return Err(TypedInspectError::new(
            TypedInspectErrorKind::UnsupportedRecordType {
                record_type: header.record_type,
                internal_version: header.internal_version,
            },
            format!(
                "record type {} is not supported by typed GLOB/KYWD/GMST/DOBJ/AVIF/FACT/RACE/CLAS/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN/FLOR/GRAS/MSTT v{} inspector",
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
                supported_version: FALLOUT4_INTERNAL_VERSION,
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
        && !matches!(
            header.flags,
            0 | 0x100
                | 0x200
                | 0x300
                | 0x800
                | 0x10000
                | 0x10200
                | 0x90000
                | 0x2000000
                | 0x4000000
                | 0x4010000
                | 0x6000000
                | 0x6010000
                | 0x8000000
                | 0x8002100
                | 0xa000000
        )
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
            format!("MSTT v131 flags {:#010x}: {reason}", header.flags),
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
