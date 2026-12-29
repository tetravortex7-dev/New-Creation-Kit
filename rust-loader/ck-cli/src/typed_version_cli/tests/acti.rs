use super::*;
#[test]
fn acti_cli_winner_physical_compare_absent_edid_and_legacy() {
    let left = [
        sub(b"EDID", b"A\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"PNAM", &[1, 2, 3, 4]),
        sub(b"SNAM", &[5; 4]),
        sub(b"FNAM", &[0, 1]),
    ]
    .concat();
    let right = [
        sub(b"OBND", &[1; 12]),
        sub(b"PNAM", &[1, 2, 3, 4]),
        sub(b"VNAM", &[6; 4]),
        sub(b"FNAM", &[0, 2]),
        sub(b"VMAD", b"x"),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 1, &[]),
                    group(b"ACTI", &[record(b"ACTI", 0x810, 0, 131, &left)]),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 2, &[b"Base.esm\0"]),
                    group(
                        b"ACTI",
                        &[
                            record(b"ACTI", 0x810, 0, 131, &right),
                            record(b"ACTI", 0x01000811, 0, 130, &[]),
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
    let p = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(w[2],"cmd=typed_acti edid_present=false obnd_present=true modl_present=false pnam_present=true snam_present=false vnam_present=true fnam_present=true");
    assert_eq!(p[2],"cmd=typed_acti edid_present=true obnd_present=true modl_present=true pnam_present=true snam_present=true vnam_present=false fnam_present=true");
    for (line, prefix, tail) in [
        (
            &w[3],
            "OBND index=0",
            "len=12 extended=false raw_hex=010101010101010101010101",
        ),
        (
            &w[4],
            "PNAM index=1",
            "len=4 extended=false raw_hex=01020304",
        ),
        (
            &w[5],
            "VNAM index=2",
            "len=4 extended=false raw_hex=06060606",
        ),
        (&w[6], "FNAM index=3", "len=2 extended=false raw_hex=0002"),
        (&p[5], "MODL index=2", "len=2 extended=false raw_hex=FF00"),
        (
            &p[7],
            "SNAM index=4",
            "len=4 extended=false raw_hex=05050505",
        ),
    ] {
        assert!(
            line.starts_with(&format!("cmd=typed_field tag={prefix} space=file "))
                && line.ends_with(tail)
        );
    }
    let c = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(c[0]
        .ends_with("read_only=true full_record_equality_claimed=false coverage=known_fields_only"));
    assert_eq!(c[2],"cmd=typed_version_diff kind=acti_v131 any_known_field_different=true edid=removed_on_right obnd=same modl=removed_on_right pnam=same snam=removed_on_right vnam=added_on_right fnam=different_value left_opaque_fields=0 right_opaque_fields=1 opaque_fields_compared=false");
    for (side, expect) in [("left", p), ("right", w)] {
        let prefix = format!("side={side} ");
        let lines: Vec<_> = c.iter().filter(|l| l.contains(&prefix)).collect();
        assert_eq!(lines.len(), expect.len());
        for (a, b) in lines[1..].iter().zip(&expect[1..]) {
            assert_eq!(a.replace(&prefix, ""), *b);
        }
    }
    for (name, lines) in [
        (
            "typed_unavailable",
            crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Patch.esp:811"]))
                .unwrap()
                .unwrap(),
        ),
        (
            "typed_version_unavailable",
            dispatch(
                &doc,
                &tokens(&["inspect-typed-version", "Patch.esp:811", "0"]),
            )
            .unwrap()
            .unwrap(),
        ),
    ] {
        assert_eq!(lines.last().unwrap(),&format!("cmd={name} kind=unsupported_version type=ACTI version=130 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131"));
    }
}
