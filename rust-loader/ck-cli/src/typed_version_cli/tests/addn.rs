use super::*;

fn plugin(patch: bool) -> (Vec<u8>, Vec<String>) {
    let tes = if patch {
        tes4(0, 1, &[b"Base.esm\0"])
    } else {
        tes4(1, 1, &[])
    };
    let sections: [(&[u8; 4], &[u8]); 8] = [
        (b"EDID", if patch { b"\xfe\0" } else { b"\xff\0" }),
        (b"OBND", &[1; 12]),
        (b"MODL", b"p\0"),
        (b"MODT", &[2; 20]),
        (b"DATA", &[3; 4]),
        (b"SNAM", &[4; 4]),
        (b"LNAM", &[5; 4]),
        (b"DNAM", &[6; 4]),
    ];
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
            group(b"ADDN", &[record(b"ADDN", 0x810, 0, 131, &body)]),
        ]
        .concat(),
        expected,
    )
}
#[test]
fn addn_cli_exact_raw_winner_physical_and_both_sides() {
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
    assert!(cmp.iter().any(|s|s=="cmd=typed_version_diff kind=addn_v131 any_known_field_different=true edid=different_value obnd=same modl=same modt=same data=same snam=same lnam=same dnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    assert!(!doc.is_dirty());
}

#[test]
fn addn_cli_version_and_malformed_layout() {
    let mut doc = Document::new(DocumentConfig::default());
    let buf = [
        tes4(1, 2, &[]),
        group(
            b"ADDN",
            &[
                record(b"ADDN", 0x810, 0, 125, &[]),
                record(b"ADDN", 0x811, 0, 131, &sub(b"EDID", b"x")),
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
        assert!(lines.unwrap().unwrap().iter().any(|s|s.ends_with("kind=unsupported_version type=ADDN version=125 supported_versions=72,96,99,109,111,112,116,118,119,120,122,124,126,127,128,129,130,131 reason=addn_internal_version_not_observed")));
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
            kind: ck_document::TypedRecordErrorKind::UnsupportedAddnLayout {
                reason: "invalid_edid_termination",
                subrecord_index: Some(0),
                ..
            },
            ..
        })
    ));
}

#[test]
fn addn_legacy_cli_exact_presence_in_both_directions() {
    let (base, _) = plugin(false);
    let order = [
        (b"EDID", b"Y\0".as_slice()),
        (b"OBND", &[1; 12]),
        (b"DATA", &[3; 4]),
        (b"DNAM", &[6; 4]),
    ];
    let body = order
        .iter()
        .flat_map(|(tag, raw)| sub(tag, raw))
        .collect::<Vec<_>>();
    let tes = tes4(0, 1, &[b"Base.esm\0"]);
    let mut offset = tes.len() + 54;
    let expected=order.iter().enumerate().map(|(i,(tag,raw))|{
        let hex=raw.iter().map(|b|format!("{b:02X}")).collect::<String>();
        let s=format!("cmd=typed_field tag={} index={i} space=file offset={offset} len={} extended=false raw_hex={hex}",std::str::from_utf8(*tag).unwrap(),raw.len());
        offset+=6+raw.len();s
    }).collect::<Vec<_>>();
    let patch = [
        tes,
        group(b"ADDN", &[record(b"ADDN", 0x810, 0, 128, &body)]),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", base, false),
            PluginInput::from_memory("Patch.esp", patch, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    for out in [
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"])),
        dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "Base.esm:810", "1"]),
        ),
    ] {
        let lines = out.unwrap().unwrap();
        assert!(lines.iter().any(|l| l.contains("internal_version=128 ")));
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("cmd=typed_field "))
                .collect::<Vec<_>>(),
            expected.iter().collect::<Vec<_>>()
        );
    }
    for (left, right, change) in [("0", "1", "removed_on_right"), ("1", "0", "added_on_right")] {
        let lines = dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "Base.esm:810", left, right]),
        )
        .unwrap()
        .unwrap();
        assert!(lines.contains(&format!("cmd=typed_version_diff kind=addn_legacy any_known_field_different=true edid=different_value obnd=same modl={change} modt={change} data=same snam={change} lnam={change} dnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false")));
    }
    assert!(!doc.is_dirty());
}
