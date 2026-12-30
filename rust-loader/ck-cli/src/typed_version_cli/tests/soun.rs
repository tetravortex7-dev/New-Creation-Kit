use super::*;

fn plugin_ver(patch: bool, version: u16, rept: Option<&[u8]>) -> (Vec<u8>, Vec<String>) {
    let tes = if patch {
        tes4(0, 1, &[b"Base.esm\0"])
    } else {
        tes4(1, 1, &[])
    };
    let mut sections: Vec<(&[u8; 4], &[u8])> = vec![
        (b"EDID", if patch { b"\xfe\0" } else { b"\xff\0" }),
        (b"OBND", &[1; 12]),
        (b"SDSC", &[2; 4]),
    ];
    if let Some(r) = rept {
        sections.push((b"REPT", r));
    }
    let mut body = vec![];
    let mut expected = vec![];
    for (i, (tag, bytes)) in sections.into_iter().enumerate() {
        let offset = tes.len() + 48 + body.len() + 6;
        let raw = bytes.iter().map(|b| format!("{b:02X}")).collect::<String>();
        expected.push(format!(
            "tag={} index={i} space=file offset={offset} len={} extended=false raw_hex={raw}",
            std::str::from_utf8(tag).unwrap(),
            bytes.len()
        ));
        body.extend(sub(tag, bytes));
    }
    (
        [
            tes,
            group(b"SOUN", &[record(b"SOUN", 0x810, 0, version, &body)]),
        ]
        .concat(),
        expected,
    )
}
fn plugin(patch: bool) -> (Vec<u8>, Vec<String>) {
    plugin_ver(patch, 131, Some(&[3; 9]))
}
#[test]
fn soun_cli_exact_raw_winner_physical_and_both_sides() {
    let (base, left) = plugin(false);
    let (patch, right) = plugin(true);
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
    let cmp = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    let fields = |lines: &[String]| {
        lines
            .iter()
            .filter_map(|s| s.strip_prefix("cmd=typed_field ").map(str::to_owned))
            .collect::<Vec<_>>()
    };
    assert_eq!(fields(&win), right);
    assert_eq!(fields(&physical), left);
    let both = left
        .iter()
        .map(|s| format!("side=left {s}"))
        .chain(right.iter().map(|s| format!("side=right {s}")))
        .collect::<Vec<_>>();
    assert_eq!(fields(&cmp), both);
    assert!(cmp.iter().any(|s|s=="cmd=typed_version_diff kind=soun_v131 any_known_field_different=true edid=different_value obnd=same sdsc=same rept=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    assert!(!doc.is_dirty());
}

#[test]
fn soun_cli_legacy_and_cross_version_comparisons() {
    let (base, left) = plugin_ver(false, 112, Some(&[3; 8]));
    let (patch, right) = plugin_ver(true, 131, Some(&[3; 9]));
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", base, false),
            PluginInput::from_memory("Patch.esp", patch, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let fields = |lines: &[String]| {
        lines
            .iter()
            .filter_map(|s| s.strip_prefix("cmd=typed_field ").map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let physical = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(fields(&physical), left);
    for (pair, l, r) in [(["0", "1"], &left, &right), (["1", "0"], &right, &left)] {
        let cmp = dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "Base.esm:810", pair[0], pair[1]]),
        )
        .unwrap()
        .unwrap();
        let both = l
            .iter()
            .map(|s| format!("side=left {s}"))
            .chain(r.iter().map(|s| format!("side=right {s}")))
            .collect::<Vec<_>>();
        assert_eq!(fields(&cmp), both);
        assert!(cmp
            .iter()
            .any(|s| s.contains("internal_version_changed=true")));
        assert!(cmp.iter().any(|s| s == "cmd=typed_version_diff kind=soun_legacy any_known_field_different=true edid=different_value obnd=same sdsc=same rept=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    }
    let (base57, left57) = plugin_ver(false, 57, None);
    let (patch112, right112) = plugin_ver(true, 112, Some(&[3; 8]));
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", base57, false),
            PluginInput::from_memory("Patch.esp", patch112, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let win = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
        .unwrap()
        .unwrap();
    assert_eq!(fields(&win), right112);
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
    assert_eq!(
        fields(&cmp_fwd),
        left57
            .iter()
            .map(|s| format!("side=left {s}"))
            .chain(right112.iter().map(|s| format!("side=right {s}")))
            .collect::<Vec<_>>()
    );
    assert!(cmp_fwd.iter().any(|s| s == "cmd=typed_version_diff kind=soun_legacy any_known_field_different=true edid=different_value obnd=same sdsc=same rept=added_on_right left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    assert!(cmp_rev.iter().any(|s| s == "cmd=typed_version_diff kind=soun_legacy any_known_field_different=true edid=different_value obnd=same sdsc=same rept=removed_on_right left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    assert!(!doc.is_dirty());
}

#[test]
fn soun_cli_version_and_malformed_layout() {
    let mut doc = Document::new(DocumentConfig::default());
    let bare = [
        sub(b"EDID", b"x\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"SDSC", &[2; 4]),
    ]
    .concat();
    let rept9 = [bare.clone(), sub(b"REPT", &[3; 9])].concat();
    let buf = [
        tes4(1, 5, &[]),
        group(
            b"SOUN",
            &[
                record(b"SOUN", 0x810, 0, 125, &[]),
                record(b"SOUN", 0x811, 0, 131, &sub(b"EDID", b"x")),
                record(b"SOUN", 0x812, 0, 113, &bare),
                record(b"SOUN", 0x813, 0, 112, &rept9),
                record(b"SOUN", 0x814, 0, 57, &rept9),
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
        assert!(lines.unwrap().unwrap().iter().any(|s|s.ends_with("kind=unsupported_version type=SOUN version=125 supported_versions=57,59,63,64,76,83,84,90,95,97,98,105,106,109,111,112,113,116,118,119,120,126,127,128,129,130,131 reason=soun_internal_version_not_observed")));
    }
    let err = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:811", "0", "0"]),
    )
    .unwrap()
    .unwrap_err();
    assert!(matches!(
        err,
        Error::MalformedRecord(ck_document::TypedRecordError {
            kind: ck_document::TypedRecordErrorKind::UnsupportedSounLayout {
                reason: "invalid_edid_termination",
                subrecord_index: Some(0),
                ..
            },
            ..
        })
    ));
    let err_113 =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:812"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_113,
        Error::MalformedRecord(ck_document::TypedRecordError {
            internal_version: 113,
            kind: ck_document::TypedRecordErrorKind::UnsupportedSounLayout {
                reason: "missing_required_field",
                subrecord_index: None,
                ..
            },
            ..
        })
    ));
    let err_112 =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:813"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_112,
        Error::MalformedRecord(ck_document::TypedRecordError {
            internal_version: 112,
            kind: ck_document::TypedRecordErrorKind::WrongFieldWidth {
                expected: 8,
                actual: 9,
                subrecord_index: 3,
                ..
            },
            ..
        })
    ));
    let err_57 =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:814"]))
            .unwrap()
            .unwrap_err();
    assert!(matches!(
        err_57,
        Error::MalformedRecord(ck_document::TypedRecordError {
            internal_version: 57,
            kind: ck_document::TypedRecordErrorKind::UnsupportedSounLayout {
                reason: "unexpected_subrecord_order",
                subrecord_index: Some(3),
                ..
            },
            ..
        })
    ));
}
