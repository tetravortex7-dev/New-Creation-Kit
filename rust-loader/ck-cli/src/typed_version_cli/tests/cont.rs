use super::*;
#[test]
fn cont_cli_checks_both_sides_and_unavailable_legacy() {
    let b = [
        sub(b"EDID", b"Box\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"FULL", b"opaque"),
        sub(b"MODL", b"\xff\0"),
        sub(b"DATA", &[1, 2, 3, 4, 5]),
    ]
    .concat();
    let rhs = [b.clone(), sub(b"SNAM", &[1; 4]), sub(b"QNAM", &[2; 4])].concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 1, &[]),
                    group(b"CONT", &[record(b"CONT", 0x810, 0, 131, &b)]),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 2, &[b"Base.esm\0"]),
                    group(
                        b"CONT",
                        &[
                            record(b"CONT", 0x810, 0, 131, &rhs),
                            record(b"CONT", 0x01000811, 0, 127, &[]),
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
    let w = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
        .unwrap()
        .unwrap();
    assert!(w.iter().any(|s|s=="cmd=typed_cont edid_present=true obnd_present=true modl_present=true data_present=true snam_present=true qnam_present=true"));
    let c = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(c.iter().any(|s|s=="cmd=typed_version_diff kind=cont_v131 any_known_field_different=true edid=same obnd=same modl=same data=same snam=added_on_right qnam=added_on_right left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false"));
    for (side, index) in [("left", "0"), ("right", "1")] {
        let v = dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "Base.esm:810", index]),
        )
        .unwrap()
        .unwrap();
        let pref = format!("side={side} ");
        let lines: Vec<_> = c.iter().filter(|l| l.contains(&pref)).collect();
        assert_eq!(lines.len(), v.len());
        for (a, b) in lines[1..].iter().zip(&v[1..]) {
            assert_eq!(a.replace(&pref, ""), *b);
        }
        for (tag, hex) in [("MODL", "FF00"), ("DATA", "0102030405")] {
            assert!(v
                .iter()
                .any(|l| l.contains(&format!("tag={tag} "))
                    && l.ends_with(&format!("raw_hex={hex}"))));
        }
    }
    let l = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Patch.esp:811", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(l
        .last()
        .unwrap()
        .contains("kind=unsupported_version type=CONT version=127 supported_version=131 "));
}
