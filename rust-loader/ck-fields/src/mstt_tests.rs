use ck_format::{parse_record_header, ByteSpan, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE};
use ck_io::{MemorySource, SourceGeneration};

use crate::*;

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        b"XXXX".as_slice(),
        &4u16.to_le_bytes(),
        &(data.len() as u32).to_le_bytes(),
        tag.as_slice(),
        &0u16.to_le_bytes(),
        data,
    ]
    .concat()
}

fn build_record(form_id: u32, flags: u32, internal_version: u16, payload: &[u8]) -> Vec<u8> {
    [
        b"MSTT".as_slice(),
        &(payload.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &form_id.to_le_bytes(),
        &[0u8; 4],
        &internal_version.to_le_bytes(),
        &[0u8; 2],
        payload,
    ]
    .concat()
}

fn inspect_mstt(
    raw_record: Vec<u8>,
    limits: TypedInspectLimits,
) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    let header = parse_record_header(&raw_record[..24], 0).unwrap();
    let payload_len = (raw_record.len() as u64) - RECORD_HEADER_SIZE;
    let source = MemorySource::from_vec(raw_record, SourceGeneration::new(1));
    inspect_typed_record_from_memory_source(
        &source,
        1,
        None,
        0,
        ByteSpan::new(0, RECORD_HEADER_SIZE),
        ByteSpan::new(RECORD_HEADER_SIZE, payload_len),
        header,
        limits,
    )
}

const TAGS: [&[u8; 4]; 4] = [b"EDID", b"OBND", b"MODL", b"DATA"];
const BYTES: [&[u8]; 4] = [b"F\0", &[7; 12], b"\xff\0", &[0xff]];

fn inspect(b: Vec<u8>) -> Result<TypedRecordInspectOutput, TypedInspectErrorKind> {
    inspect_mstt(build_record(1, 0, 131, &b), Default::default()).map_err(|e| e.kind)
}

#[test]
fn mstt_version_compression_and_flags_gate_before_payload() {
    let expected = [99u16, 109, 119, 120, 122, 126, 127, 128, 129, 130, 131];
    assert_eq!(MSTT_SUPPORTED_INTERNAL_VERSIONS, expected);
    assert_eq!(supported_internal_versions(FOURCC_MSTT), &expected);
    for v in 0..=135u16 {
        let ok = expected.contains(&v);
        assert_eq!(unsupported_version_reason(FOURCC_MSTT, v).is_none(), ok);
        if !ok {
            assert_eq!(
                unsupported_version_reason(FOURCC_MSTT, v),
                Some("mstt_internal_version_not_observed")
            );
        }
    }
    for version in [
        0,
        74,
        98,
        100,
        108,
        110,
        118,
        121,
        123,
        124,
        125,
        132,
        u16::MAX,
    ] {
        assert!(matches!(
            inspect_mstt(
                build_record(1, RECORD_FLAG_COMPRESSED, version, &[]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_MSTT,
                internal_version,
                supported_version: 131,
                supported_versions,
            } if internal_version == version && supported_versions == expected
        ));
    }
    for version in expected {
        assert!(matches!(
            inspect_mstt(
                build_record(1, RECORD_FLAG_COMPRESSED, version, &[]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedMsttLayout {
                tag: FOURCC_MSTT,
                subrecord_index: None,
                offset: None,
                reason: "compressed_mstt_not_supported",
            }
        ));
    }
    for (flags, want) in [
        (RECORD_FLAG_COMPRESSED, "compressed_mstt_not_supported"),
        (0x10300, "unobserved_mstt_flags"),
        (0x8002000, "unobserved_mstt_flags"),
        (0x2000, "unobserved_mstt_flags"),
    ] {
        assert!(matches!(
            inspect_mstt(build_record(1, flags, 131, &[]), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::UnsupportedMsttLayout {
                tag: FOURCC_MSTT,
                reason,
                ..
            } if reason == want
        ));
    }
}
#[test]
fn mstt_selected_fields_validate_missing_duplicates_width_order_nul_and_xxxx() {
    let parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    assert!(inspect(parts.concat()).is_ok());
    for i in 0..4 {
        let mut v = parts.clone();
        v.remove(i);
        assert_eq!(
            inspect(v.concat()).unwrap_err(),
            TypedInspectErrorKind::UnsupportedMsttLayout {
                tag: ck_format::FourCc(*TAGS[i]),
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            }
        );
        let mut v = parts.clone();
        v.insert(i, parts[i].clone());
        assert!(matches!(
            inspect(v.concat()),
            Err(TypedInspectErrorKind::DuplicateField { tag, .. }) if tag.0 == *TAGS[i]
        ));
        let mut v = parts.clone();
        v[i] = xxxx_sub(TAGS[i], BYTES[i]);
        assert!(matches!(
            inspect(v.concat()),
            Err(TypedInspectErrorKind::UnsupportedMsttLayout {
                tag,
                reason: "extended_size_not_supported",
                ..
            }) if tag.0 == *TAGS[i]
        ));
        if i < 3 {
            let mut v = parts.clone();
            v.swap(i, i + 1);
            assert!(matches!(
                inspect(v.concat()),
                Err(TypedInspectErrorKind::UnsupportedMsttLayout {
                    reason: "unexpected_subrecord_order",
                    ..
                })
            ));
        }
        if i == 0 || i == 2 {
            for bad in [b"".as_slice(), b"missing", b"A\0B\0", b"A\0\0"] {
                let mut v = parts.clone();
                v[i] = sub(TAGS[i], bad);
                assert_eq!(
                    inspect(v.concat()).unwrap_err(),
                    TypedInspectErrorKind::UnsupportedMsttLayout {
                        tag: ck_format::FourCc(*TAGS[i]),
                        subrecord_index: Some(i),
                        offset: Some(if i == 0 { 24 } else { 50 }),
                        reason: if i == 0 {
                            "invalid_edid_termination"
                        } else {
                            "invalid_modl_termination"
                        },
                    }
                );
            }
        } else {
            for width in [BYTES[i].len() - 1, BYTES[i].len() + 1] {
                let mut v = parts.clone();
                v[i] = sub(TAGS[i], &vec![0; width]);
                assert!(matches!(
                    inspect(v.concat()),
                    Err(TypedInspectErrorKind::WrongFieldWidth {
                        tag,
                        expected,
                        actual,
                        ..
                    }) if tag.0 == *TAGS[i]
                        && actual == width as u64
                        && expected == BYTES[i].len() as u64
                ));
            }
        }
    }
    let mut v = parts.clone();
    v.insert(0, sub(b"VMAD", &[1, 2, 3, 4]));
    assert!(matches!(
        inspect(v.concat()),
        Err(TypedInspectErrorKind::UnsupportedMsttLayout {
            tag: FOURCC_EDID,
            subrecord_index: Some(1),
            reason: "unexpected_subrecord_order",
            ..
        })
    ));
    let mut body = parts.concat();
    body.pop();
    assert!(matches!(
        inspect(body),
        Err(TypedInspectErrorKind::MalformedSubrecordFraming { .. })
    ));
}

#[test]
fn mstt_string_lengths_are_not_capped_to_observed_ranges() {
    let mut long_edid = vec![b'E'; 65534];
    long_edid.push(0);
    let mut long_modl = vec![0xFE; 65534];
    long_modl.push(0);
    for (edid, modl) in [
        (b"\0".as_slice(), b"\0".as_slice()),
        (long_edid.as_slice(), long_modl.as_slice()),
    ] {
        let body = [
            sub(b"EDID", edid),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", modl),
            sub(b"DATA", &[0]),
        ]
        .concat();
        let out = inspect(body).unwrap();
        let TypedRecordKind::MsttV131(f) = out.fields else {
            panic!()
        };
        assert_eq!(f.edid().raw_bytes(), edid);
        assert_eq!(f.modl().raw_bytes(), modl);
    }
}

#[test]
fn mstt_opaque_fields_and_result_allocation_are_bounded() {
    let mut parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    parts.insert(1, sub(b"VMAD", &[1, 2, 3, 4]));
    parts.insert(3, sub(b"FULL", &[5, 6, 7, 8]));
    parts.insert(5, xxxx_sub(b"CNTO", &[9; 13]));
    parts.push(sub(b"MODT", &[0xAA; 16]));
    parts.push(sub(b"MODT", &[0xBB; 32]));
    parts.push(sub(b"FNPR", &[0xCC; 4]));
    parts.push(sub(b"FNPR", &[0xDD; 4]));
    parts.push(sub(b"KWDA", &[0xEE; 8]));
    parts.push(sub(b"DEST", &[0xFF; 8]));
    let rec = build_record(1, 0, 131, &parts.concat());
    let mut limits = TypedInspectLimits::default();
    limits.max_opaque_fields = 2;
    let out = inspect_mstt(rec.clone(), limits).unwrap();
    let TypedRecordKind::MsttV131(f) = out.fields else {
        panic!()
    };
    assert_eq!(
        (
            out.total_subrecords,
            out.total_opaque_fields,
            out.opaque_fields.len(),
            out.opaque_fields_truncated
        ),
        (13, 9, 2, true)
    );
    assert_eq!(out.opaque_fields[0].framing.tag.0, *b"VMAD");
    assert_eq!(out.opaque_fields[1].framing.tag.0, *b"FULL");
    assert_eq!(f.edid().framing.subrecord_index, 0);
    assert_eq!(f.data().framing.subrecord_index, 6);
    assert_eq!(f.data().raw_bytes(), &[0xff]);
    let cap = f.allocated_bytes()
        + out.opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>();
    limits.max_result_bytes = cap;
    assert!(inspect_mstt(rec.clone(), limits).is_ok());
    limits.max_result_bytes = cap - 1;
    assert!(matches!(
        inspect_mstt(rec.clone(), limits).unwrap_err().kind,
        TypedInspectErrorKind::ResultBudgetExceeded { .. }
    ));
    limits.max_result_bytes = cap;
    limits.max_edid_bytes = 1;
    assert!(matches!(
        inspect_mstt(rec, limits).unwrap_err().kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 2,
            budget_bytes: 1,
        }
    ));
}

#[test]
fn mstt_body_limit_includes_opaque_framing() {
    let mut body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    let padding = 1_048_576 - body.len() - 16;
    body.extend(xxxx_sub(b"MODT", &vec![0; padding]));
    assert_eq!(inspect(body.clone()).unwrap().decoded_body_bytes, 1_048_576);
    body.truncate(body.len() - padding - 16);
    body.extend(xxxx_sub(b"MODT", &vec![0; padding + 1]));
    assert_eq!(
        inspect(body).unwrap_err(),
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: 1_048_577,
            budget_bytes: 1_048_576,
        }
    );
}

#[test]
fn mstt_accepts_exact_observed_masks() {
    let body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    for flags in [
        0, 0x300, 0x10000, 0x200, 0x6000000, 0xa000000, 0x8000000, 0x2000000, 0x90000, 0x800,
        0x4000000, 0x100, 0x4010000, 0x8002100, 0x10200, 0x6010000,
    ] {
        let out = inspect_mstt(build_record(1, flags, 131, &body), Default::default()).unwrap();
        assert!(
            matches!(out.fields, TypedRecordKind::MsttV131(_)),
            "{flags:x}"
        );
    }
}

#[test]
fn mstt_legacy_exact_per_version_flag_allowlist_and_rejections() {
    let body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    let all_flags = [
        0u32, 0x1, 0x100, 0x200, 0x300, 0x800, 0x2000, 0x10000, 0x10200, 0x10300, 0x90000,
        0x2000000, 0x4000000, 0x4010000, 0x6000000, 0x6010000, 0x8000000, 0x8002000, 0x8002100,
        0xa000000,
    ];
    let allowed: [(u16, &[u32]); 10] = [
        (99, &[0, 0x10000, 0x6000000]),
        (109, &[0x2000000]),
        (119, &[0]),
        (120, &[0]),
        (122, &[0, 0x10000]),
        (126, &[0, 0x200, 0x10000, 0x10200, 0x4000000, 0x4010000]),
        (127, &[0, 0x10000, 0x10200, 0x90000]),
        (128, &[0, 0x10000, 0x10200]),
        (129, &[0x10000]),
        (130, &[0, 0x10000, 0x4010000]),
    ];
    for (version, valid) in allowed {
        for &flags in &all_flags {
            let res = inspect_mstt(build_record(1, flags, version, &body), Default::default());
            if valid.contains(&flags) {
                let out = res.unwrap_or_else(|e| panic!("v{version} flags={flags:#x}: {e}"));
                assert_eq!(out.internal_version, version);
                let TypedRecordKind::MsttLegacy(f) = out.fields else {
                    panic!()
                };
                assert_eq!(f.edid().raw_bytes(), BYTES[0]);
                assert_eq!(f.obnd().raw_bytes(), BYTES[1]);
                assert_eq!(f.modl().raw_bytes(), BYTES[2]);
                assert_eq!(f.data().raw_bytes(), BYTES[3]);
                let comp = inspect_mstt(
                    build_record(1, flags | RECORD_FLAG_COMPRESSED, version, &body),
                    Default::default(),
                )
                .unwrap_err();
                assert_eq!(
                    comp.kind,
                    TypedInspectErrorKind::UnsupportedMsttLayout {
                        tag: FOURCC_MSTT,
                        subrecord_index: None,
                        offset: None,
                        reason: "compressed_mstt_not_supported",
                    }
                );
            } else {
                let err = res.unwrap_err();
                assert_eq!(
                    err.kind,
                    TypedInspectErrorKind::UnsupportedMsttLayout {
                        tag: FOURCC_MSTT,
                        subrecord_index: None,
                        offset: None,
                        reason: "unobserved_mstt_flags",
                    },
                    "v{version} flags={flags:#x}"
                );
                assert!(err.detail.contains(&format!("MSTT v{version} flags ")));
            }
        }
    }
}

#[test]
fn mstt_legacy_selected_fields_malformed_and_budgets() {
    let parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    let check_legacy = |version: u16, flags: u32, payload: Vec<u8>| {
        inspect_mstt(
            build_record(1, flags, version, &payload),
            Default::default(),
        )
        .map_err(|e| e.kind)
    };
    for (version, flags) in [(99u16, 0x10000u32), (109, 0x2000000), (130, 0)] {
        assert!(matches!(
            check_legacy(version, flags, parts.concat()).unwrap().fields,
            TypedRecordKind::MsttLegacy(_)
        ));
        for i in 0..4 {
            let mut v = parts.clone();
            v.remove(i);
            assert_eq!(
                check_legacy(version, flags, v.concat()).unwrap_err(),
                TypedInspectErrorKind::UnsupportedMsttLayout {
                    tag: ck_format::FourCc(*TAGS[i]),
                    subrecord_index: None,
                    offset: None,
                    reason: "missing_required_field",
                }
            );
            let mut v = parts.clone();
            v.insert(i, parts[i].clone());
            assert!(matches!(
                check_legacy(version, flags, v.concat()),
                Err(TypedInspectErrorKind::DuplicateField { tag, .. }) if tag.0 == *TAGS[i]
            ));
            let mut v = parts.clone();
            v[i] = xxxx_sub(TAGS[i], BYTES[i]);
            assert!(matches!(
                check_legacy(version, flags, v.concat()),
                Err(TypedInspectErrorKind::UnsupportedMsttLayout {
                    tag,
                    reason: "extended_size_not_supported",
                    ..
                }) if tag.0 == *TAGS[i]
            ));
            if i < 3 {
                let mut v = parts.clone();
                v.swap(i, i + 1);
                assert!(matches!(
                    check_legacy(version, flags, v.concat()),
                    Err(TypedInspectErrorKind::UnsupportedMsttLayout {
                        reason: "unexpected_subrecord_order",
                        ..
                    })
                ));
            }
            if i == 0 || i == 2 {
                for bad in [b"".as_slice(), b"missing", b"A\0B\0", b"A\0\0"] {
                    let mut v = parts.clone();
                    v[i] = sub(TAGS[i], bad);
                    assert_eq!(
                        check_legacy(version, flags, v.concat()).unwrap_err(),
                        TypedInspectErrorKind::UnsupportedMsttLayout {
                            tag: ck_format::FourCc(*TAGS[i]),
                            subrecord_index: Some(i),
                            offset: Some(if i == 0 { 24 } else { 50 }),
                            reason: if i == 0 {
                                "invalid_edid_termination"
                            } else {
                                "invalid_modl_termination"
                            },
                        }
                    );
                }
            } else {
                for width in [BYTES[i].len() - 1, BYTES[i].len() + 1] {
                    let mut v = parts.clone();
                    v[i] = sub(TAGS[i], &vec![0; width]);
                    assert!(matches!(
                        check_legacy(version, flags, v.concat()),
                        Err(TypedInspectErrorKind::WrongFieldWidth {
                            tag,
                            expected,
                            actual,
                            ..
                        }) if tag.0 == *TAGS[i]
                            && actual == width as u64
                            && expected == BYTES[i].len() as u64
                    ));
                }
            }
        }
        let mut v = parts.clone();
        v.insert(0, sub(b"VMAD", &[1, 2, 3, 4]));
        let err = inspect_mstt(
            build_record(1, flags, version, &v.concat()),
            Default::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err.kind,
            TypedInspectErrorKind::UnsupportedMsttLayout {
                tag: FOURCC_EDID,
                subrecord_index: Some(1),
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
        assert!(err.detail.contains(&format!("MSTT v{version} EDID")));
    }

    let mut op = parts.clone();
    op.insert(1, sub(b"FULL", &[1, 2, 3, 4]));
    op.push(xxxx_sub(b"MODT", &[0x55; 16]));
    op.push(sub(b"KWDA", &[0x66; 8]));
    let rec = build_record(1, 0x10000, 126, &op.concat());
    let mut limits = TypedInspectLimits::default();
    limits.max_opaque_fields = 2;
    let out = inspect_mstt(rec.clone(), limits).unwrap();
    let TypedRecordKind::MsttLegacy(f) = out.fields else {
        panic!()
    };
    assert_eq!(
        (
            out.total_subrecords,
            out.total_opaque_fields,
            out.opaque_fields.len(),
            out.opaque_fields_truncated
        ),
        (7, 3, 2, true)
    );
    let cap = f.allocated_bytes()
        + out.opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>();
    limits.max_result_bytes = cap;
    assert!(inspect_mstt(rec.clone(), limits).is_ok());
    limits.max_result_bytes = cap - 1;
    assert!(matches!(
        inspect_mstt(rec.clone(), limits).unwrap_err().kind,
        TypedInspectErrorKind::ResultBudgetExceeded { .. }
    ));
    limits.max_result_bytes = cap;
    limits.max_edid_bytes = 1;
    assert!(matches!(
        inspect_mstt(rec, limits).unwrap_err().kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 2,
            budget_bytes: 1,
        }
    ));

    let mut body = parts.concat();
    let padding = 1_048_576 - body.len() - 16;
    body.extend(xxxx_sub(b"MODT", &vec![0; padding]));
    assert_eq!(
        check_legacy(122, 0, body.clone())
            .unwrap()
            .decoded_body_bytes,
        1_048_576
    );
    body.truncate(body.len() - padding - 16);
    body.extend(xxxx_sub(b"MODT", &vec![0; padding + 1]));
    assert_eq!(
        check_legacy(122, 0, body).unwrap_err(),
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: 1_048_577,
            budget_bytes: 1_048_576,
        }
    );
}
