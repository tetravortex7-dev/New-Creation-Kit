use super::*;

#[test]
fn furn_cli_checks_both_sides_flags_diff_and_unavailable() {
    let base_body = [
        sub(b"EDID", b"Chair\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"FULL", b"opaque"),
        sub(b"MODL", b"\xff\0"),
        sub(b"PNAM", &[1, 2, 3, 4]),
        sub(b"FNAM", &[0x02, 0x00]),
        sub(b"MNAM", &[0x01, 0x00, 0x00, 0x40]),
        sub(b"WBDT", &[0x08]),
        sub(b"SNAM", &[0xAA; 16]),
    ]
    .concat();
    let patch_body = [
        sub(b"EDID", b"Chair\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"PNAM", &[1, 2, 3, 4]),
        sub(b"FNAM", &[0x00, 0x00]),
        sub(b"MNAM", &[0x01, 0x00, 0x00, 0x80]),
        sub(b"WBDT", &[0x00]),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 2, &[]),
                    group(
                        b"FURN",
                        &[
                            record(b"FURN", 0x810, 0x2010, 131, &base_body),
                            record(b"FURN", 0x811, 0, 129, &[]),
                        ],
                    ),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 1, &[b"Base.esm\0"]),
                    group(
                        b"FURN",
                        &[record(b"FURN", 0x810, 0x0200_2000, 131, &patch_body)],
                    ),
                ]
                .concat(),
                true,
            ),
        ]),
        CancelControl::none(),
    )
    .unwrap();

    let w = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
        .unwrap()
        .unwrap();
    assert!(w[0].contains("flags=02002000 compressed=false "));
    assert!(w.iter().any(|s| {
        s == "cmd=typed_furn edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true mnam_present=true wbdt_present=true"
    }));
    let c = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(c[1].contains("flags_changed=true "));
    assert!(c.iter().any(|s| {
        s == "cmd=typed_version_diff kind=furn_v131 any_known_field_different=true edid=same obnd=same modl=same pnam=same fnam=different_value mnam=different_value wbdt=different_value left_opaque_fields=2 right_opaque_fields=0 opaque_fields_compared=false"
    }));

    for (side, index, expected_flags) in [("left", "0", "00002010"), ("right", "1", "02002000")] {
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
        for (tag, hex) in [("MODL", "FF00"), ("PNAM", "01020304")] {
            assert!(v.iter().any(|l| {
                l.contains(&format!("tag={tag} ")) && l.ends_with(&format!("raw_hex={hex}"))
            }));
        }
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
            &format!("cmd={cmd_name} kind=unsupported_version type=FURN version=129 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131")
        );
    }
}
