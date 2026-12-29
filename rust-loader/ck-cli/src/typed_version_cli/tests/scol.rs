use super::*;

#[test]
fn scol_cli_checks_both_sides_flags_diff() {
    let base_body = [
        sub(b"EDID", b"Crate\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"FULL", b"opaque"),
        sub(b"MODL", b"\xff\0"),
        sub(b"ONAM", &[1; 4]),
        sub(b"DATA", &[1; 28]),
        sub(b"MODT", &[0xAA; 16]),
    ]
    .concat();
    let patch_body = [
        sub(b"EDID", b"Crate\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"ONAM", &[1; 4]),
        sub(b"DATA", &[2; 28]),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 1, &[]),
                    group(b"SCOL", &[record(b"SCOL", 0x810, 0, 131, &base_body)]),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 1, &[b"Base.esm\0"]),
                    group(b"SCOL", &[record(b"SCOL", 0x810, 0x400, 131, &patch_body)]),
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
    assert!(w[0].contains("flags=00000400 compressed=false "));
    assert!(w.iter().any(|s| {
        s == "cmd=typed_scol edid_present=true obnd_present=true modl_present=true pair_count=1"
    }));
    let c = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(c[1].contains("flags_changed=true "));
    assert!(c.iter().any(|s| {
        s == "cmd=typed_version_diff kind=scol_v131 any_known_field_different=true edid=same obnd=same modl=same pairs=different_value left_opaque_fields=2 right_opaque_fields=0 opaque_fields_compared=false"
    }));

    assert!(w
        .iter()
        .any(|s| s.contains("tag=ONAM index=3 ") && s.ends_with("raw_hex=01010101")));
    assert!(w
        .iter()
        .any(|s| s.contains("tag=DATA index=4 ") && s.ends_with(&"02".repeat(28))));
    let v = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(v.iter().any(|s| s.contains("tag=DATA index=5 ")));
}
