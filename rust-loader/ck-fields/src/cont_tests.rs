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
        b"CONT".as_slice(),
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

fn inspect_cont(
    raw_record: Vec<u8>,
    limits: TypedInspectLimits,
) -> Result<crate::TypedRecordInspectOutput, crate::TypedInspectError> {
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

const TAGS: [&[u8; 4]; 6] = [b"EDID", b"OBND", b"MODL", b"DATA", b"SNAM", b"QNAM"];
const BYTES: [&[u8]; 6] = [b"X\0", &[7; 12], b"\xff\0", &[4; 5], &[5; 4], &[6; 4]];
fn inspect(b: Vec<u8>) -> Result<TypedRecordInspectOutput, TypedInspectErrorKind> {
    inspect_cont(build_record(1, 0, 131, &b), Default::default()).map_err(|e| e.kind)
}
#[test]
fn cont_version_and_compression_gate_before_payload() {
    let expected = [121, 127, 128, 129, 130, 131];
    assert_eq!(supported_internal_versions(FOURCC_CONT), &expected);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_CONT, v).is_none(),
            expected.contains(&v)
        );
    }
    for v in [0, 120, 122, 125, 126, 132, 65535] {
        assert!(
            matches!(inspect_cont(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedInternalVersion{record_type:FOURCC_CONT,internal_version,supported_versions,..} if internal_version==v && supported_versions==expected)
        );
    }
    for v in expected {
        let err = inspect_cont(
            build_record(1, RECORD_FLAG_COMPRESSED, v, &[]),
            Default::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: FOURCC_CONT,
                subrecord_index: None,
                offset: None,
                reason: "compressed_cont_not_supported",
            }
        );
        assert_eq!(
            err.detail,
            format!("CONT v{v} compressed record not supported")
        );
    }
}
#[test]
fn cont_selected_fields_validate_duplicates_width_order_pair_and_xxxx() {
    let parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    assert!(inspect(parts[..4].concat()).is_ok());
    for i in 0..6 {
        let mut v = parts.clone();
        v.remove(i);
        let expected = if i < 4 {
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: ck_format::FourCc(*TAGS[i]),
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            }
        } else {
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: if i == 4 { FOURCC_QNAM } else { FOURCC_SNAM },
                subrecord_index: Some(4),
                offset: None,
                reason: "unpaired_snam_qnam",
            }
        };
        assert_eq!(inspect(v.concat()).unwrap_err(), expected);
        let mut v = parts.clone();
        v.insert(i, parts[i].clone());
        assert!(
            matches!(inspect(v.concat()),Err(TypedInspectErrorKind::DuplicateField{tag,..}) if tag.0==*TAGS[i])
        );
        let mut v = parts.clone();
        v[i] = xxxx_sub(TAGS[i], BYTES[i]);
        assert!(
            matches!(inspect(v.concat()),Err(TypedInspectErrorKind::UnsupportedContLayout{tag,reason:"extended_size_not_supported",..}) if tag.0==*TAGS[i])
        );
        if i < 5 {
            let mut v = parts.clone();
            v.swap(i, i + 1);
            assert!(matches!(
                inspect(v.concat()),
                Err(TypedInspectErrorKind::UnsupportedContLayout {
                    reason: "unexpected_subrecord_order",
                    ..
                })
            ));
        }
        if i == 0 || i == 2 {
            for b in [b"".as_slice(), b"missing", b"A\0B\0", b"A\0\0"] {
                let mut v = parts.clone();
                v[i] = sub(TAGS[i], b);
                assert_eq!(
                    inspect(v.concat()).unwrap_err(),
                    TypedInspectErrorKind::UnsupportedContLayout {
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
                assert!(
                    matches!(inspect(v.concat()),Err(TypedInspectErrorKind::WrongFieldWidth{tag,expected,actual,..}) if tag.0==*TAGS[i] && actual==width as u64 && expected==BYTES[i].len() as u64)
                );
            }
        }
    }
    let mut v = parts.clone();
    v.insert(0, sub(b"FULL", b"unknown"));
    assert!(matches!(
        inspect(v.concat()),
        Err(TypedInspectErrorKind::UnsupportedContLayout {
            tag: FOURCC_EDID,
            reason: "unexpected_subrecord_order",
            ..
        })
    ));
    let mut body = parts.concat();
    body.pop();
    assert!(inspect(body).is_err());
}
#[test]
fn cont_opaque_fields_and_result_allocation_are_bounded() {
    let mut parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    for _ in 0..3 {
        parts.insert(1, xxxx_sub(b"CNTO", &[7; 13]));
    }
    let rec = build_record(1, 0, 131, &parts.concat());
    let mut limits = TypedInspectLimits::default();
    limits.max_opaque_fields = 1;
    let out = inspect_cont(rec.clone(), limits).unwrap();
    let TypedRecordKind::ContV131(f) = out.fields else {
        panic!()
    };
    assert_eq!(
        (
            out.total_subrecords,
            out.total_opaque_fields,
            out.opaque_fields.len(),
            out.opaque_fields_truncated
        ),
        (9, 3, 1, true)
    );
    assert!(out.opaque_fields[0].framing.extended_size);
    assert_eq!(f.modl().raw_bytes(), b"\xff\0");
    assert_eq!(f.qnam().unwrap().framing.subrecord_index, 8);
    let cap = f.allocated_bytes()
        + out.opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>();
    limits.max_result_bytes = cap;
    assert!(inspect_cont(rec.clone(), limits).is_ok());
    limits.max_result_bytes = cap - 1;
    assert!(matches!(
        inspect_cont(rec.clone(), limits).unwrap_err().kind,
        TypedInspectErrorKind::ResultBudgetExceeded { .. }
    ));
    limits.max_result_bytes = cap;
    limits.max_edid_bytes = 1;
    assert!(matches!(
        inspect_cont(rec, limits).unwrap_err().kind,
        TypedInspectErrorKind::EdidBudgetExceeded { .. }
    ));
}

#[test]
fn cont_body_limit_includes_opaque_framing() {
    let mut body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    let padding = 1_048_576 - body.len() - 16;
    body.extend(xxxx_sub(b"FULL", &vec![0; padding]));
    assert_eq!(inspect(body.clone()).unwrap().decoded_body_bytes, 1_048_576);
    body.truncate(body.len() - padding - 16);
    body.extend(xxxx_sub(b"FULL", &vec![0; padding + 1]));
    assert_eq!(
        inspect(body).unwrap_err(),
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: 1_048_577,
            budget_bytes: 1_048_576,
        }
    );
}

#[test]
fn cont_scan_limit_counts_opaque_records_after_summary_truncation() {
    let mut body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    let opaque = sub(b"FULL", &[]);
    body.extend(opaque.repeat(8192 - TAGS.len()));
    let out = inspect(body.clone()).unwrap();
    assert_eq!(out.total_subrecords, 8192);
    assert_eq!(out.total_opaque_fields, 8186);
    assert_eq!(out.opaque_fields.len(), 256);
    assert!(out.opaque_fields_truncated);
    body.extend(opaque);
    assert_eq!(
        inspect(body).unwrap_err(),
        TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 8192 }
    );
}

#[test]
fn cont_legacy_versions_decode_and_reject_snam_qnam_and_malformed_layouts() {
    let base_parts: Vec<_> = TAGS[..4]
        .iter()
        .zip(&BYTES[..4])
        .map(|(t, b)| sub(t, b))
        .collect();
    for &ver in &CONT_SUPPORTED_INTERNAL_VERSIONS[..5] {
        let inspect_v = |b: Vec<u8>, limits: TypedInspectLimits| {
            inspect_cont(build_record(0x810, 0, ver, &b), limits)
        };
        let mut with_opaque = base_parts.clone();
        with_opaque.insert(1, xxxx_sub(b"CNTO", &[9; 13]));
        with_opaque.push(sub(b"FULL", b"opaque"));
        let body = with_opaque.concat();
        let mut limits = TypedInspectLimits::default();
        limits.max_opaque_fields = 1;
        let out = inspect_v(body.clone(), limits).unwrap();
        assert_eq!(out.internal_version, ver);
        assert!(!out.is_compressed);
        assert_eq!(
            (
                out.total_subrecords,
                out.total_opaque_fields,
                out.opaque_fields.len(),
                out.opaque_fields_truncated
            ),
            (6, 2, 1, true)
        );
        let TypedRecordKind::ContLegacy(f) = out.fields else {
            panic!()
        };
        assert_eq!(f.edid().raw_bytes(), BYTES[0]);
        assert_eq!(f.obnd().raw_bytes(), BYTES[1]);
        assert_eq!(f.modl().raw_bytes(), BYTES[2]);
        assert_eq!(f.data().raw_bytes(), BYTES[3]);
        assert!(f.snam().is_none() && f.qnam().is_none());
        assert_eq!(f.edid().framing.offset, TypedFieldOffset::SourceFile(30));
        let exact = f.allocated_bytes()
            + out.opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>();
        limits.max_result_bytes = exact;
        assert!(inspect_v(body.clone(), limits).is_ok());
        limits.max_result_bytes = exact - 1;
        assert!(matches!(
            inspect_v(body.clone(), limits).unwrap_err().kind,
            TypedInspectErrorKind::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes
            } if requested_bytes == exact && budget_bytes == exact - 1
        ));
        limits.max_result_bytes = exact;
        limits.max_edid_bytes = 1;
        assert!(matches!(
            inspect_v(body.clone(), limits).unwrap_err().kind,
            TypedInspectErrorKind::EdidBudgetExceeded {
                requested_bytes: 2,
                budget_bytes: 1
            }
        ));
        assert_eq!(
            inspect_v(
                body.clone(),
                TypedInspectLimits {
                    max_subrecords: 5,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 5 }
        );
        assert_eq!(
            inspect_v(
                body,
                TypedInspectLimits {
                    max_body_bytes: 20,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::BodyBudgetExceeded {
                requested_bytes: with_opaque.concat().len() as u64,
                budget_bytes: 20
            }
        );

        for (extra, expect_tag, expect_idx, prefix_len) in [
            (vec![sub(b"SNAM", BYTES[4])], FOURCC_SNAM, 4usize, 0u64),
            (vec![sub(b"QNAM", BYTES[5])], FOURCC_QNAM, 4usize, 0u64),
            (
                vec![sub(b"SNAM", BYTES[4]), sub(b"QNAM", BYTES[5])],
                FOURCC_SNAM,
                4usize,
                0u64,
            ),
            (
                vec![xxxx_sub(b"SNAM", BYTES[4])],
                FOURCC_SNAM,
                4usize,
                10u64,
            ),
            (vec![sub(b"QNAM", &[1, 2])], FOURCC_QNAM, 4usize, 0u64),
        ] {
            let mut v = base_parts.clone();
            let offset = 24 + v.concat().len() as u64 + prefix_len;
            v.extend(extra);
            assert_eq!(
                inspect_v(v.concat(), Default::default()).unwrap_err().kind,
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag: expect_tag,
                    subrecord_index: Some(expect_idx),
                    offset: Some(offset),
                    reason: "legacy_snam_qnam_not_supported",
                }
            );
        }
        let mut early_snam = base_parts.clone();
        early_snam.insert(1, sub(b"SNAM", BYTES[4]));
        assert_eq!(
            inspect_v(early_snam.concat(), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: FOURCC_SNAM,
                subrecord_index: Some(1),
                offset: Some(24 + base_parts[0].len() as u64),
                reason: "legacy_snam_qnam_not_supported",
            }
        );

        for i in 0..4 {
            let mut v = base_parts.clone();
            v.remove(i);
            assert_eq!(
                inspect_v(v.concat(), Default::default()).unwrap_err().kind,
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag: ck_format::FourCc(*TAGS[i]),
                    subrecord_index: None,
                    offset: None,
                    reason: "missing_required_field",
                }
            );
            let mut v = base_parts.clone();
            v.insert(i, base_parts[i].clone());
            assert!(
                matches!(inspect_v(v.concat(), Default::default()).unwrap_err().kind, TypedInspectErrorKind::DuplicateField { tag, .. } if tag.0 == *TAGS[i])
            );
            let mut v = base_parts.clone();
            v[i] = xxxx_sub(TAGS[i], BYTES[i]);
            assert!(
                matches!(inspect_v(v.concat(), Default::default()).unwrap_err().kind, TypedInspectErrorKind::UnsupportedContLayout { tag, reason: "extended_size_not_supported", .. } if tag.0 == *TAGS[i])
            );
            if i < 3 {
                let mut v = base_parts.clone();
                v.swap(i, i + 1);
                assert!(matches!(
                    inspect_v(v.concat(), Default::default()).unwrap_err().kind,
                    TypedInspectErrorKind::UnsupportedContLayout {
                        reason: "unexpected_subrecord_order",
                        ..
                    }
                ));
            }
            if i == 0 || i == 2 {
                for bad in [b"".as_slice(), b"missing", b"A\0B\0", b"A\0\0"] {
                    let mut v = base_parts.clone();
                    v[i] = sub(TAGS[i], bad);
                    assert_eq!(
                        inspect_v(v.concat(), Default::default()).unwrap_err().kind,
                        TypedInspectErrorKind::UnsupportedContLayout {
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
                    let mut v = base_parts.clone();
                    v[i] = sub(TAGS[i], &vec![0; width]);
                    assert!(
                        matches!(inspect_v(v.concat(), Default::default()).unwrap_err().kind, TypedInspectErrorKind::WrongFieldWidth { tag, expected, actual, .. } if tag.0 == *TAGS[i] && actual == width as u64 && expected == BYTES[i].len() as u64)
                    );
                }
            }
        }
        let mut v = base_parts.clone();
        v.insert(0, sub(b"FULL", b"before"));
        assert!(matches!(
            inspect_v(v.concat(), Default::default()).unwrap_err().kind,
            TypedInspectErrorKind::UnsupportedContLayout {
                tag: FOURCC_EDID,
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
        let mut trunc = base_parts.concat();
        trunc.pop();
        assert!(inspect_v(trunc, Default::default()).is_err());
    }
}
