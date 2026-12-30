use super::*;

#[test]
fn debr_cli_checks_both_sides_pairs_order_and_diff() {
    let pair_a = [sub(b"DATA", &[1; 40]), sub(b"MODT", &[2; 68])].concat();
    let pair_b = [sub(b"DATA", &[3; 33]), sub(b"MODT", &[4; 80])].concat();
    let base_body = [
        sub(b"EDID", b"DebrisCli01\0"),
        sub(b"FULL", b"opaque"),
        pair_a.clone(),
        pair_b.clone(),
    ]
    .concat();
    let patch_body = [
        sub(b"EDID", b"DebrisCli01\0"),
        pair_b.clone(),
        pair_a.clone(),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 1, &[]),
                    group(b"DEBR", &[record(b"DEBR", 0x810, 0, 131, &base_body)]),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 1, &[b"Base.esm\0"]),
                    group(b"DEBR", &[record(b"DEBR", 0x810, 0, 131, &patch_body)]),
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
    assert!(w[0].contains("flags=00000000 compressed=false "));
    assert!(w
        .iter()
        .any(|s| s == "cmd=typed_debr edid_present=true pair_count=2"));
    assert!(w
        .iter()
        .any(|s| s.contains("tag=DATA index=1 ") && s.ends_with(&"03".repeat(33))));
    assert!(w
        .iter()
        .any(|s| s.contains("tag=MODT index=2 ") && s.ends_with(&"04".repeat(80))));
    assert!(w
        .iter()
        .any(|s| s.contains("tag=DATA index=3 ") && s.ends_with(&"01".repeat(40))));
    assert!(w
        .iter()
        .any(|s| s.contains("tag=MODT index=4 ") && s.ends_with(&"02".repeat(68))));

    let ordered_raw = |lines: &[String]| {
        lines
            .iter()
            .filter(|s| {
                s.starts_with("cmd=typed_field ")
                    && (s.contains("tag=DATA ") || s.contains("tag=MODT "))
            })
            .map(|s| {
                let tag = s
                    .split_once("tag=")
                    .unwrap()
                    .1
                    .split_once(" space=")
                    .unwrap()
                    .0;
                let raw = s.split_once("raw_hex=").unwrap().1;
                (tag.to_owned(), raw.to_owned())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ordered_raw(&w),
        [
            ("DATA index=1".to_owned(), "03".repeat(33)),
            ("MODT index=2".to_owned(), "04".repeat(80)),
            ("DATA index=3".to_owned(), "01".repeat(40)),
            ("MODT index=4".to_owned(), "02".repeat(68)),
        ]
    );

    let v = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(v.iter().any(|s| s.contains("tag=DATA index=2 ")));
    assert!(v.iter().any(|s| s.contains("cmd=typed_opaque tag=FULL ")));
    assert_eq!(
        ordered_raw(&v),
        [
            ("DATA index=2".to_owned(), "01".repeat(40)),
            ("MODT index=3".to_owned(), "02".repeat(68)),
            ("DATA index=4".to_owned(), "03".repeat(33)),
            ("MODT index=5".to_owned(), "04".repeat(80)),
        ]
    );

    let c = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(c.iter().any(|s| {
        s == "cmd=typed_version_diff kind=debr_v131 any_known_field_different=true edid=same pairs=different_value left_opaque_fields=1 right_opaque_fields=0 opaque_fields_compared=false"
    }));
    let same = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "1", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(same.iter().any(|s| {
        s == "cmd=typed_version_diff kind=debr_v131 any_known_field_different=false edid=same pairs=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    }));
    assert!(!doc.is_dirty());
}

#[test]
fn debr_cli_unlisted_version_and_malformed_pair() {
    let bad = [
        sub(b"EDID", b"DebrisBad01\0"),
        sub(b"DATA", &[1; 40]),
        sub(b"MODT", &[2; 80]),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![PluginInput::from_memory(
            "Base.esm",
            [
                tes4(1, 2, &[]),
                group(
                    b"DEBR",
                    &[
                        record(b"DEBR", 0x810, 0, 130, &[]),
                        record(b"DEBR", 0x811, 0, 131, &bad),
                    ],
                ),
            ]
            .concat(),
            false,
        )]),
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
        assert!(lines.unwrap().unwrap().iter().any(|s| {
            s.ends_with("kind=unsupported_version type=DEBR version=130 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131")
        }));
    }
    let err = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:811"]))
        .unwrap()
        .unwrap_err();
    assert!(matches!(
        err,
        Error::MalformedRecord(ck_document::TypedRecordError {
            kind: ck_document::TypedRecordErrorKind::WrongFieldWidth {
                tag: ck_document::FOURCC_MODT,
                subrecord_index: 2,
                expected: 68,
                actual: 80,
                ..
            },
            ..
        })
    ));
    assert!(!doc.is_dirty());
}
