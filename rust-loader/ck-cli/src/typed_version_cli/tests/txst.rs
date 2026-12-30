use super::*;

fn plugin(patch: bool, version: u16) -> (Vec<u8>, Vec<String>) {
    let tes = if patch {
        tes4(0, 1, &[b"Base.esm\0"])
    } else {
        tes4(1, 1, &[])
    };
    let sections: [(&[u8; 4], &[u8]); 8] = [
        (b"EDID", if patch { b"\xfe\0" } else { b"\xff\0" }),
        (b"OBND", &[1; 12]),
        (b"TX00", b"x\0"),
        (b"TX01", b"y\0"),
        (b"TX04", b"z\0"),
        (b"TX02", b"w\0"),
        (b"TX07", b"v\0"),
        (b"DNAM", &[4; 2]),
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
            group(b"TXST", &[record(b"TXST", 0x810, 0, version, &body)]),
        ]
        .concat(),
        expected,
    )
}
#[test]
fn txst_cli_exact_raw_winner_physical_and_both_sides() {
    for (version, kind) in [(131, "txst_v131"), (126, "txst_legacy")] {
        let (base, left) = plugin(false, 131);
        let (patch, right) = plugin(true, version);
        let mut doc = Document::new(DocumentConfig::default());
        doc.open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base, false),
                PluginInput::from_memory("Patch.esp", patch, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
        let win =
            crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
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
        assert!(cmp.iter().any(|s|s==&format!("cmd=typed_version_diff kind={kind} any_known_field_different=true edid=different_value obnd=same tx00=same tx01=same tx02=same tx03=both_absent tx04=same tx05=both_absent tx07=same dodt=both_absent dnam=same mnam=both_absent left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false")));
        assert!(!doc.is_dirty());
    }
}

#[test]
fn txst_cli_version_and_malformed_layout() {
    let mut doc = Document::new(DocumentConfig::default());
    let buf = [
        tes4(1, 2, &[]),
        group(
            b"TXST",
            &[
                record(b"TXST", 0x810, 0, 125, &[]),
                record(b"TXST", 0x811, 0, 131, &sub(b"EDID", b"x")),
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
        assert!(lines.unwrap().unwrap().iter().any(|s|s.ends_with("kind=unsupported_version type=TXST version=125 supported_versions=60,64,98,105,109,111,112,117,118,119,122,124,126,127,128,129,130,131 reason=txst_internal_version_not_observed")));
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
            kind: ck_document::TypedRecordErrorKind::UnsupportedTxstLayout {
                reason: "invalid_edid_termination",
                subrecord_index: Some(0),
                ..
            },
            ..
        })
    ));
}
