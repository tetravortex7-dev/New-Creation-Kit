use super::*;

fn sndr_plugin(
    patch: bool,
    version: u16,
    sections: &[(&[u8; 4], &[u8], bool)],
) -> (Vec<u8>, Vec<String>, Vec<String>) {
    let tes = if patch {
        tes4(0, 1, &[b"Base.esm\0"])
    } else {
        tes4(1, 1, &[])
    };
    let mut body = Vec::new();
    let mut selected_lines = Vec::new();
    let mut opaque_lines = Vec::new();
    for (i, &(tag, bytes, selected)) in sections.iter().enumerate() {
        let offset = tes.len() + 48 + body.len() + 6;
        let tag_str = std::str::from_utf8(tag).unwrap();
        if selected {
            let raw = bytes.iter().map(|b| format!("{b:02X}")).collect::<String>();
            selected_lines.push(format!(
                "tag={tag_str} index={i} space=file offset={offset} len={} extended=false raw_hex={raw}",
                bytes.len()
            ));
        } else {
            opaque_lines.push(format!(
                "tag={tag_str} index={i} space=file offset={offset} len={} extended=false",
                bytes.len()
            ));
        }
        body.extend(sub(tag, bytes));
    }
    (
        [
            tes,
            group(b"SNDR", &[record(b"SNDR", 0x810, 0, version, &body)]),
        ]
        .concat(),
        selected_lines,
        opaque_lines,
    )
}

#[test]
fn sndr_cli_exact_raw_winner_physical_opaque_and_both_sides() {
    let left_sections: Vec<(&[u8; 4], &[u8], bool)> = vec![
        (b"EDID", b"SynthLeft\0", true),
        (b"CNAM", &[0x53, 0x54, 0x44, 0x53], true),
        (b"GNAM", &[0x11, 0x22, 0x33, 0x00], true),
        (b"ANAM", b"a.wav\0", false),
        (b"ONAM", &[0x44, 0x55, 0x66, 0x00], true),
        (b"BNAM", &[1, 2, 3, 4, 5, 6], false),
    ];
    let right_sections: Vec<(&[u8; 4], &[u8], bool)> = vec![
        (b"DNAM", &[9, 8, 7, 6], false),
        (b"LNAM", &[0x77, 0x88, 0x99, 0x00], true),
        (b"CNAM", &[0x53, 0x54, 0x44, 0x53], true),
        (b"EDID", b"SynthRight\0", true),
        (b"CTDA", &[0xaa; 32], false),
        (b"ONAM", &[0x44, 0x55, 0x66, 0x00], true),
        (b"BNAM", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], false),
    ];
    let (base, left_fields, left_opaques) = sndr_plugin(false, 131, &left_sections);
    let (patch, right_fields, right_opaques) = sndr_plugin(true, 131, &right_sections);
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", base, false),
            PluginInput::from_memory("Patch.esp", patch, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();

    let win = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
        .unwrap()
        .unwrap();
    let physical = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    let cmp_fwd = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    let cmp_rev = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "1", "0"]),
    )
    .unwrap()
    .unwrap();

    let fields = |lines: &[String]| {
        lines
            .iter()
            .filter_map(|s| s.strip_prefix("cmd=typed_field ").map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let opaques = |lines: &[String]| {
        lines
            .iter()
            .filter_map(|s| s.strip_prefix("cmd=typed_opaque ").map(str::to_owned))
            .collect::<Vec<_>>()
    };
    assert_eq!(fields(&win), right_fields);
    assert_eq!(opaques(&win), right_opaques);
    assert!(win.iter().any(|s| s == "cmd=typed_sndr edid_present=true cnam_present=true gnam_present=false onam_present=true lnam_present=true"));
    assert_eq!(fields(&physical), left_fields);
    assert_eq!(opaques(&physical), left_opaques);
    assert!(physical.iter().any(|s| s == "cmd=typed_sndr edid_present=true cnam_present=true gnam_present=true onam_present=true lnam_present=false"));

    let both_fields = left_fields
        .iter()
        .map(|s| format!("side=left {s}"))
        .chain(right_fields.iter().map(|s| format!("side=right {s}")))
        .collect::<Vec<_>>();
    let both_opaques = left_opaques
        .iter()
        .map(|s| format!("side=left {s}"))
        .chain(right_opaques.iter().map(|s| format!("side=right {s}")))
        .collect::<Vec<_>>();
    assert_eq!(fields(&cmp_fwd), both_fields);
    assert_eq!(opaques(&cmp_fwd), both_opaques);
    assert!(cmp_fwd.iter().any(|s| s == "cmd=typed_version_diff kind=sndr_v131 any_known_field_different=true edid=different_value cnam=same gnam=removed_on_right onam=same lnam=added_on_right left_opaque_fields=2 right_opaque_fields=3 opaque_fields_compared=false"));
    assert!(cmp_rev.iter().any(|s| s == "cmd=typed_version_diff kind=sndr_v131 any_known_field_different=true edid=different_value cnam=same gnam=added_on_right onam=same lnam=removed_on_right left_opaque_fields=3 right_opaque_fields=2 opaque_fields_compared=false"));
    assert!(!doc.is_dirty());
}

#[test]
fn sndr_cli_unsupported_version_and_malformed_layout() {
    let mut doc = Document::new(DocumentConfig::default());
    let buf = [
        tes4(1, 5, &[]),
        group(
            b"SNDR",
            &[
                record(b"SNDR", 0x810, 0, 117, &[]),
                record(b"SNDR", 0x811, 0, 131, &sub(b"EDID", b"x")),
                record(b"SNDR", 0x812, 0, 131, &sub(b"EDID", b"x\0")),
                record(
                    b"SNDR",
                    0x813,
                    0,
                    131,
                    &[sub(b"EDID", b"x\0"), sub(b"CNAM", &[1, 2, 3])].concat(),
                ),
                record(b"SNDR", 0x814, 0x400, 131, &[]),
            ],
        ),
    ]
    .concat();
    doc.open(
        OpenRequest::new(vec![PluginInput::from_memory("Base.esm", buf, false)]),
        CancelControl::none(),
    )
    .unwrap();

    for lines in [
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"])),
        dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
        ),
    ] {
        assert!(lines.unwrap().unwrap().iter().any(|s| s.ends_with("kind=unsupported_version type=SNDR version=117 supported_versions=35,37,39,40,44,45,53,54,55,56,57,58,59,60,62,63,64,66,67,70,71,72,74,75,76,77,78,80,82,83,84,86,89,90,92,93,94,95,96,97,98,99,100,101,102,103,105,106,107,108,109,110,111,112,113,115,116,118,119,120,121,122,123,124,125,126,127,128,129,130,131 reason=sndr_internal_version_not_observed")));
    }

    let err_term =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:811"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_term,
        Error::MalformedRecord(ck_document::TypedRecordError {
            kind: ck_document::TypedRecordErrorKind::UnsupportedSndrLayout {
                reason: "invalid_edid_termination",
                ..
            },
            ..
        })
    ));

    let err_missing =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:812"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_missing,
        Error::MalformedRecord(ck_document::TypedRecordError {
            kind: ck_document::TypedRecordErrorKind::UnsupportedSndrLayout {
                reason: "missing_required_field",
                ..
            },
            ..
        })
    ));

    let err_width =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:813"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_width,
        Error::MalformedRecord(ck_document::TypedRecordError {
            kind: ck_document::TypedRecordErrorKind::WrongFieldWidth {
                expected: 4,
                actual: 3,
                ..
            },
            ..
        })
    ));

    let err_flags =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:814"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_flags,
        Error::MalformedRecord(ck_document::TypedRecordError {
            kind: ck_document::TypedRecordErrorKind::UnsupportedSndrLayout {
                reason: "unobserved_sndr_flags",
                ..
            },
            ..
        })
    ));
}

#[test]
fn sndr_cli_legacy_missing_edid_compare_both_directions() {
    let left = sndr_plugin(
        false,
        131,
        &[(b"EDID", b"Raw\0", true), (b"CNAM", &[0, 2, 3, 4], true)],
    )
    .0;
    let right = sndr_plugin(
        true,
        130,
        &[(b"CNAM", &[0, 2, 3, 4], true), (b"ANAM", &[0xff], false)],
    )
    .0;
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", left, false),
            PluginInput::from_memory("Patch.esp", right, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let win = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
        .unwrap()
        .unwrap();
    assert!(win.iter().any(|s|s=="cmd=typed_sndr edid_present=false cnam_present=true gnam_present=false onam_present=false lnam_present=false"));
    for (l, r, edid, lo, ro) in [
        ("0", "1", "removed_on_right", 0, 1),
        ("1", "0", "added_on_right", 1, 0),
    ] {
        let lines = dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "Base.esm:810", l, r]),
        )
        .unwrap()
        .unwrap();
        assert!(lines.contains(&format!("cmd=typed_version_diff kind=sndr_legacy any_known_field_different=true edid={edid} cnam=same gnam=both_absent onam=both_absent lnam=both_absent left_opaque_fields={lo} right_opaque_fields={ro} opaque_fields_compared=false")));
    }
}
