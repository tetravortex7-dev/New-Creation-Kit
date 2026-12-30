use crate::typed_inspect::{TypedInspectError, TypedInspectErrorKind, FOURCC_FACT};
use crate::{
    FALLOUT4_INTERNAL_VERSION, FOURCC_MISC, FOURCC_NPC, FOURCC_STAT,
    MISC_SUPPORTED_INTERNAL_VERSIONS, NPC_SUPPORTED_INTERNAL_VERSIONS,
    STAT_SUPPORTED_INTERNAL_VERSIONS,
};
use ck_format::FourCc;

const FACT_SUPPORTED_INTERNAL_VERSIONS: [u16; 56] = [
    40, 45, 47, 53, 54, 55, 56, 57, 58, 59, 60, 63, 67, 71, 73, 74, 75, 76, 77, 81, 83, 84, 87, 88,
    89, 90, 93, 94, 95, 97, 98, 99, 100, 101, 102, 103, 106, 109, 110, 111, 112, 116, 117, 118,
    119, 120, 121, 122, 123, 125, 126, 127, 128, 129, 130, 131,
];
const V131_ONLY_INTERNAL_VERSIONS: [u16; 1] = [FALLOUT4_INTERNAL_VERSION];

pub fn supported_internal_versions(record_type: FourCc) -> &'static [u16] {
    if record_type == crate::FOURCC_SNDR {
        &crate::sndr_legacy::VERSIONS
    } else if record_type == crate::FOURCC_SOUN {
        crate::soun::VERSIONS
    } else if record_type == crate::FOURCC_ADDN {
        crate::addn::VERSIONS
    } else if record_type == crate::FOURCC_TXST {
        crate::txst::VERSIONS
    } else if record_type == crate::FOURCC_TREE {
        &[126]
    } else if record_type == crate::FOURCC_SCOL {
        &crate::SCOL_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == crate::FOURCC_MSTT {
        &crate::MSTT_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == crate::FOURCC_FURN {
        &crate::FURN_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == crate::FOURCC_CONT {
        &crate::CONT_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == crate::FOURCC_ACTI {
        &crate::ACTI_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == crate::FOURCC_DOOR {
        &crate::DOOR_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == FOURCC_STAT {
        &STAT_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == FOURCC_MISC {
        &MISC_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == FOURCC_NPC {
        &NPC_SUPPORTED_INTERNAL_VERSIONS
    } else if record_type == FOURCC_FACT {
        &FACT_SUPPORTED_INTERNAL_VERSIONS
    } else if crate::is_supported_typed_record_type(record_type) {
        &V131_ONLY_INTERNAL_VERSIONS
    } else {
        &[]
    }
}

pub fn unsupported_version_reason(record_type: FourCc, version: u16) -> Option<&'static str> {
    if record_type == crate::FOURCC_SNDR {
        return (!crate::sndr_legacy::VERSIONS.contains(&version))
            .then_some("sndr_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_SOUN {
        return (!crate::soun::VERSIONS.contains(&version))
            .then_some("soun_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_ADDN {
        return (!crate::addn::VERSIONS.contains(&version))
            .then_some("addn_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_TXST {
        return (!crate::txst::VERSIONS.contains(&version))
            .then_some("txst_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_TREE {
        return (version != 126).then_some("tree_internal_version_not_observed");
    }
    if version == FALLOUT4_INTERNAL_VERSION {
        return None;
    }
    if record_type == crate::FOURCC_SCOL {
        return (!crate::SCOL_SUPPORTED_INTERNAL_VERSIONS.contains(&version))
            .then_some("scol_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_MSTT {
        return (!crate::MSTT_SUPPORTED_INTERNAL_VERSIONS.contains(&version))
            .then_some("mstt_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_FURN {
        return crate::furn_wbdt_width(version)
            .is_none()
            .then_some("furn_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_CONT {
        return (!crate::CONT_SUPPORTED_INTERNAL_VERSIONS.contains(&version))
            .then_some("cont_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_ACTI {
        return (!crate::ACTI_SUPPORTED_INTERNAL_VERSIONS.contains(&version))
            .then_some("acti_internal_version_not_observed");
    }
    if record_type == crate::FOURCC_DOOR {
        return (!crate::DOOR_SUPPORTED_INTERNAL_VERSIONS.contains(&version))
            .then_some("door_internal_version_not_observed");
    }
    if record_type == FOURCC_STAT {
        return crate::stat_dnam_width(version)
            .is_none()
            .then_some("stat_internal_version_not_observed");
    }
    if record_type == FOURCC_MISC {
        return (!MISC_SUPPORTED_INTERNAL_VERSIONS.contains(&version)).then_some(
                "typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131",
            );
    }
    if record_type == FOURCC_NPC {
        return match version {
            127 | 129 | 130 => None,
            _ => Some("typed_inspection_verified_only_for_npc_internal_versions_127_129_130_131"),
        };
    }
    if record_type != FOURCC_FACT {
        return Some("typed_inspection_verified_only_for_internal_version_131");
    }
    match version {
        40
        | 45
        | 47
        | 53..=60
        | 63
        | 67
        | 71
        | 73..=77
        | 81
        | 83
        | 84
        | 87..=90
        | 93..=95
        | 97..=103
        | 106
        | 109..=112
        | 116..=123
        | 125..=130 => None,
        _ => Some("fact_internal_version_not_observed"),
    }
}

pub fn same_fact_layout(left: u16, right: u16) -> bool {
    unsupported_version_reason(FOURCC_FACT, left).is_none()
        && unsupported_version_reason(FOURCC_FACT, right).is_none()
        && fact_optional_fields(left) == fact_optional_fields(right)
}

fn fact_optional_fields(version: u16) -> [bool; 3] {
    [
        matches!(version, 126 | 131),
        matches!(version, 111 | 112 | 129 | 131),
        matches!(version, 127 | 129 | 131),
    ]
}

pub(crate) fn check_layout(
    internal_version: u16,
    edid: bool,
    data: bool,
    crgr: bool,
    vend: bool,
    venc: bool,
) -> Result<(), TypedInspectError> {
    let [allow_crgr, allow_vend, allow_venc] = fact_optional_fields(internal_version);
    for (name, invalid, missing) in [
        (b"EDID", !edid, true),
        (b"DATA", !data, true),
        (b"CRGR", crgr && !allow_crgr, false),
        (b"VEND", vend && !allow_vend, false),
        (b"VENC", venc && !allow_venc, false),
    ] {
        if invalid {
            let tag = FourCc(*name);
            let reason = if missing { "missing" } else { "unverified" };
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                },
                format!("FACT v{internal_version}: {reason} {tag}"),
            ));
        }
    }
    Ok(())
}

#[test]
fn unsupported_versions_have_no_layout() {
    for gap in [0, 41, 124, 132, u16::MAX] {
        assert!(!same_fact_layout(gap, gap));
        assert!(!same_fact_layout(gap, 40));
        assert!(!same_fact_layout(40, gap));
    }
    assert!(same_fact_layout(111, 112));
}
