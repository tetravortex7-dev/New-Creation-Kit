use super::*;

#[test]
fn mstt_cli_checks_both_sides_flags_diff_and_unavailable() {
    let base_body = [
        sub(b"EDID", b"Crate\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"FULL", b"opaque"),
        sub(b"MODL", b"\xff\0"),
        sub(b"DATA", &[1]),
        sub(b"MODT", &[0xAA; 16]),
    ]
    .concat();
    let patch_body = [
        sub(b"EDID", b"Crate\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DATA", &[2]),
    ]
    .concat();
    let same_body = [
        sub(b"EDID", b"Crate\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DATA", &[1]),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 9, &[]),
                    group(
                        b"MSTT",
                        &[
                            record(b"MSTT", 0x810, 0, 131, &base_body),
                            record(b"MSTT", 0x811, 0, 121, &[]),
                            record(b"MSTT", 0x813, 0x10300, 131, &base_body),
                            record(b"MSTT", 0x814, 0x20, 131, &base_body),
                            record(b"MSTT", 0x815, 0x2000000, 109, &base_body),
                            record(b"MSTT", 0x816, 0, 130, &base_body),
                            record(b"MSTT", 0x817, 0, 109, &base_body),
                            record(b"MSTT", 0x818, 0x20, 126, &base_body),
                            record(b"MSTT", 0x819, 0x10000, 129, &base_body),
                        ],
                    ),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 3, &[b"Base.esm\0"]),
                    group(
                        b"MSTT",
                        &[
                            record(b"MSTT", 0x810, 0x10000, 131, &patch_body),
                            record(b"MSTT", 0x815, 0x300, 131, &patch_body),
                            record(b"MSTT", 0x816, 0x10000, 131, &same_body),
                        ],
                    ),
                ]
                .concat(),
                true,
            ),
        ]),
        CancelControl::none(),
    )
    .unwrap();

    for key in ["Base.esm:813", "Base.esm:817"] {
        for err in [
            crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", key])),
            dispatch(&doc, &tokens(&["inspect-typed-version", key, "0"])),
            dispatch(&doc, &tokens(&["compare-typed-versions", key, "0", "0"])),
        ] {
            assert!(matches!(
                err.unwrap().unwrap_err(),
                ck_document::Error::MalformedRecord(ck_document::TypedRecordError {
                    kind: ck_document::TypedRecordErrorKind::UnsupportedMsttLayout {
                        reason: "unobserved_mstt_flags",
                        ..
                    },
                    ..
                })
            ));
        }
    }
    let w = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
        .unwrap()
        .unwrap();
    assert!(w[0].contains("flags=00010000 compressed=false "));
    assert!(w.iter().any(|s| {
        s == "cmd=typed_mstt edid_present=true obnd_present=true modl_present=true data_present=true"
    }));
    let c = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(c[1].contains("flags_changed=true "));
    assert!(c.iter().any(|s| {
        s == "cmd=typed_version_diff kind=mstt_v131 any_known_field_different=true edid=same obnd=same modl=same data=different_value left_opaque_fields=2 right_opaque_fields=0 opaque_fields_compared=false"
    }));

    for (side, index, expected_flags) in [("left", "0", "00000000"), ("right", "1", "00010000")] {
        let v = dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "Base.esm:810", index]),
        )
        .unwrap()
        .unwrap();
        assert!(v[0].contains(&format!("flags={expected_flags} compressed=false ")));
        let pref = format!("side={side} ");
        let lines: Vec<_> = c.iter().filter(|l| l.contains(&pref)).collect();
        assert_eq!(lines.len(), v.len());
        for (a, b) in lines[1..].iter().zip(&v[1..]) {
            assert_eq!(a.replace(&pref, ""), *b);
        }
        let data = if index == "0" { "01" } else { "02" };
        for (tag, hex) in [("MODL", "FF00"), ("DATA", data)] {
            assert!(v.iter().any(|l| {
                l.contains(&format!("tag={tag} ")) && l.ends_with(&format!("raw_hex={hex}"))
            }));
        }
    }

    let leg_win =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:819"]))
            .unwrap()
            .unwrap();
    assert!(leg_win[0].contains("internal_version=129 flags=00010000 compressed=false "));
    assert!(leg_win.iter().any(|s| {
        s == "cmd=typed_mstt edid_present=true obnd_present=true modl_present=true data_present=true"
    }));
    let leg_self = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:819", "0", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(leg_self.iter().any(|s| {
        s == "cmd=typed_version_diff kind=mstt_legacy any_known_field_different=false edid=same obnd=same modl=same data=same left_opaque_fields=2 right_opaque_fields=2 opaque_fields_compared=false"
    }));

    let cross_diff = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:815", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cross_diff[1].contains("internal_version_changed=true flags_changed=true "));
    assert!(cross_diff.iter().any(|s| {
        s == "cmd=typed_version_diff kind=mstt_legacy any_known_field_different=true edid=same obnd=same modl=same data=different_value left_opaque_fields=2 right_opaque_fields=0 opaque_fields_compared=false"
    }));

    let cross_same = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:816", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cross_same[1].contains("internal_version_changed=true flags_changed=true "));
    assert!(cross_same.iter().any(|s| {
        s == "cmd=typed_version_diff kind=mstt_legacy any_known_field_different=false edid=same obnd=same modl=same data=same left_opaque_fields=2 right_opaque_fields=0 opaque_fields_compared=false"
    }));

    for key in ["Base.esm:814", "Base.esm:818"] {
        let tomb_win = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", key]))
            .unwrap()
            .unwrap();
        assert!(tomb_win
            .last()
            .unwrap()
            .starts_with("cmd=typed_unavailable kind=inactive "));
        let tomb_ver = dispatch(&doc, &tokens(&["inspect-typed-version", key, "0"]))
            .unwrap()
            .unwrap();
        assert!(tomb_ver
            .last()
            .unwrap()
            .starts_with("cmd=typed_version_unavailable kind=deleted_version tombstone=true "));
    }

    for (cmd_name, lines) in [
        (
            "typed_unavailable",
            crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:811"]))
                .unwrap()
                .unwrap(),
        ),
        (
            "typed_version_unavailable",
            dispatch(
                &doc,
                &tokens(&["inspect-typed-version", "Base.esm:811", "0"]),
            )
            .unwrap()
            .unwrap(),
        ),
    ] {
        assert_eq!(
            lines.last().unwrap(),
            &format!("cmd={cmd_name} kind=unsupported_version type=MSTT version=121 supported_versions=99,109,119,120,122,126,127,128,129,130,131 reason=mstt_internal_version_not_observed")
        );
    }
}
