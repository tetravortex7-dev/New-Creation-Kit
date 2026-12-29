use crate::typed_inspect::{TypedInspectError, TypedInspectErrorKind, FOURCC_FACT};
use crate::FALLOUT4_INTERNAL_VERSION;
use ck_format::FourCc;

pub fn unsupported_version_reason(record_type: FourCc, version: u16) -> Option<&'static str> {
    if version == FALLOUT4_INTERNAL_VERSION {
        return None;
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
