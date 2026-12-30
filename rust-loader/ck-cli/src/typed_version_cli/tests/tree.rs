use super::*;

fn plugin(patch: bool) -> (Vec<u8>, Vec<String>) {
    let tes = if patch {
        tes4(0, 1, &[b"Base.esm\0"])
    } else {
        tes4(1, 1, &[])
    };
    let sections: [(&[u8; 4], &[u8]); 6] = [
        (b"EDID", if patch { b"\xfe\0" } else { b"\xff\0" }),
        (b"OBND", &[1; 12]),
        (b"MODL", b"x\0"),
        (b"MODT", &[2; 16]),
        (b"PFPC", &[3; 4]),
        (b"CNAM", &[4; 48]),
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
            group(b"TREE", &[record(b"TREE", 0x810, 0, 126, &body)]),
        ]
        .concat(),
        expected,
    )
}
#[test]
fn tree_cli_exact_raw_winner_physical_and_both_sides() {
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
    assert!(cmp.iter().any(|s|s=="cmd=typed_version_diff kind=tree_v126 any_known_field_different=true edid=different_value obnd=same modl=same modt=same pfpc=same cnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    assert!(!doc.is_dirty());
}

#[test]
fn tree_cli_version_and_malformed_layout() {
    let mut doc = Document::new(DocumentConfig::default());
    let buf = [
        tes4(1, 2, &[]),
        group(
            b"TREE",
            &[
                record(b"TREE", 0x810, 0, 131, &[]),
                record(b"TREE", 0x811, 0, 126, &sub(b"EDID", b"x")),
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
        assert!(lines.unwrap().unwrap().iter().any(|s|s.ends_with("kind=unsupported_version type=TREE version=131 supported_version=126 reason=tree_internal_version_not_observed")));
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
            kind: ck_document::TypedRecordErrorKind::UnsupportedTreeLayout {
                reason: "invalid_edid_termination",
                subrecord_index: Some(0),
                ..
            },
            ..
        })
    ));
}
