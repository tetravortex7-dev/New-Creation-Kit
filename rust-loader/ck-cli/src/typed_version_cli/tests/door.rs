use super::*;

#[test]
fn door_cli_protocol_winner_version_diff_gaps_and_file_offsets() {
    let left = [
        sub(b"EDID", b"A\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"SNAM", &[1, 2, 3, 4]),
        sub(b"FNAM", &[0x80]),
    ]
    .concat();
    let right = [
        sub(b"EDID", b"A\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"ANAM", &[5, 6, 7, 8]),
        sub(b"FNAM", &[0x81]),
        sub(b"ZZZZ", b"opaque"),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 1, &[]),
                    group(b"DOOR", &[record(b"DOOR", 0x810, 0, 115, &left)]),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 2, &[b"Base.esm\0"]),
                    group(
                        b"DOOR",
                        &[
                            record(b"DOOR", 0x810, 0, 131, &right),
                            record(b"DOOR", 0x01000811, 0, 130, &[]),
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
    let winner =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
            .unwrap()
            .unwrap();
    let phys = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(winner[2],"cmd=typed_door edid_present=true obnd_present=true modl_present=false snam_present=false anam_present=true fnam_present=true");
    assert_eq!(phys[2],"cmd=typed_door edid_present=true obnd_present=true modl_present=true snam_present=true anam_present=false fnam_present=true");
    assert!(
        winner[5].starts_with("cmd=typed_field tag=ANAM index=2 space=file ")
            && winner[5].ends_with("len=4 extended=false raw_hex=05060708")
    );
    assert!(
        winner[6].starts_with("cmd=typed_field tag=FNAM index=3 space=file ")
            && winner[6].ends_with("len=1 extended=false raw_hex=81")
    );
    assert!(phys[5].ends_with(" len=2 extended=false raw_hex=FF00"));
    assert!(phys[6].ends_with(" len=4 extended=false raw_hex=01020304"));
    let cmp = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp[0]
        .ends_with("read_only=true full_record_equality_claimed=false coverage=known_fields_only"));
    assert_eq!(cmp[2],"cmd=typed_version_diff kind=door_legacy any_known_field_different=true edid=same obnd=same modl=removed_on_right snam=removed_on_right anam=added_on_right fnam=different_value left_opaque_fields=0 right_opaque_fields=1 opaque_fields_compared=false");
    for (side, lines) in [("left", &phys), ("right", &winner)] {
        let side_lines: Vec<_> = cmp
            .iter()
            .filter(|l| l.contains(&format!(" side={side} ")))
            .collect();
        assert_eq!(side_lines.len(), lines.len());
        for (a, b) in side_lines[1..].iter().zip(&lines[1..]) {
            assert_eq!(a.replace(&format!("side={side} "), ""), *b);
        }
    }
    let cmp = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "1", "1"]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(cmp[2],"cmd=typed_version_diff kind=door_v131 any_known_field_different=false edid=same obnd=same modl=both_absent snam=both_absent anam=same fnam=same left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false");
    for lines in [
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Patch.esp:811"]))
            .unwrap()
            .unwrap(),
        dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "Patch.esp:811", "0"]),
        )
        .unwrap()
        .unwrap(),
    ] {
        assert!(lines.last().unwrap().ends_with("kind=unsupported_version type=DOOR version=130 supported_versions=115,126,131 reason=door_internal_version_not_observed"));
    }
}
