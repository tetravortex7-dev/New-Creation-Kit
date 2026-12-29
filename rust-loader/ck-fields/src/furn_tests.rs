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
        b"FURN".as_slice(),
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

fn inspect_furn(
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

const TAGS: [&[u8; 4]; 7] = [
    b"EDID", b"OBND", b"MODL", b"PNAM", b"FNAM", b"MNAM", b"WBDT",
];
const BYTES: [&[u8]; 7] = [b"F\0", &[7; 12], b"\xff\0", &[1; 4], &[2; 2], &[3; 4], &[8]];

fn inspect(b: Vec<u8>) -> Result<TypedRecordInspectOutput, TypedInspectErrorKind> {
    inspect_furn(build_record(1, 0, 131, &b), Default::default()).map_err(|e| e.kind)
}

#[test]
fn furn_version_compression_and_flags_gate_before_payload() {
    assert_eq!(supported_internal_versions(FOURCC_FURN), &[131]);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_FURN, v).is_none(),
            v == 131
        );
    }
    for v in [
        0, 74, 99, 101, 103, 105, 106, 109, 111, 112, 116, 118, 119, 120, 122, 123, 124, 125, 126,
        127, 128, 129, 130, 132, 65535,
    ] {
        assert!(matches!(
            inspect_furn(build_record(1, RECORD_FLAG_COMPRESSED, v, &[]), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_FURN,
                internal_version,
                supported_version: 131,
                supported_versions,
            } if internal_version == v && supported_versions == [131]
        ));
    }
    let err = inspect_furn(
        build_record(1, RECORD_FLAG_COMPRESSED | 0x2010, 131, &[]),
        Default::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::UnsupportedFurnLayout {
            tag: FOURCC_FURN,
            subrecord_index: None,
            offset: None,
            reason: "compressed_furn_not_supported",
        }
    );
    assert_eq!(err.detail, "FURN v131 compressed record not supported");

    let valid: Vec<u8> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    for flags in [0u32, 0x2000, 0x2010, 0x12010, 0x0200_2000, 0x8000_0000] {
        let out = inspect_furn(build_record(1, flags, 131, &valid), Default::default()).unwrap();
        assert_eq!(out.record_type, FOURCC_FURN);
        assert_eq!(out.internal_version, 131);
        assert!(!out.is_compressed);
        let TypedRecordKind::FurnV131(f) = out.fields else {
            panic!()
        };
        assert_eq!(f.edid().raw_bytes(), BYTES[0]);
        assert_eq!(f.obnd().raw_bytes(), BYTES[1]);
        assert_eq!(f.modl().raw_bytes(), BYTES[2]);
        assert_eq!(f.pnam().raw_bytes(), BYTES[3]);
        assert_eq!(f.fnam().raw_bytes(), BYTES[4]);
        assert_eq!(f.mnam().raw_bytes(), BYTES[5]);
        assert_eq!(f.wbdt().raw_bytes(), BYTES[6]);
    }
}

#[test]
fn furn_selected_fields_validate_missing_duplicates_width_order_nul_and_xxxx() {
    let parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    assert!(inspect(parts.concat()).is_ok());
    for i in 0..7 {
        let mut v = parts.clone();
        v.remove(i);
        assert_eq!(
            inspect(v.concat()).unwrap_err(),
            TypedInspectErrorKind::UnsupportedFurnLayout {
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
            Err(TypedInspectErrorKind::UnsupportedFurnLayout {
                tag,
                reason: "extended_size_not_supported",
                ..
            }) if tag.0 == *TAGS[i]
        ));
        if i < 6 {
            let mut v = parts.clone();
            v.swap(i, i + 1);
            assert!(matches!(
                inspect(v.concat()),
                Err(TypedInspectErrorKind::UnsupportedFurnLayout {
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
                    TypedInspectErrorKind::UnsupportedFurnLayout {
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
        Err(TypedInspectErrorKind::UnsupportedFurnLayout {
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
fn furn_string_lengths_are_not_capped_to_observed_ranges() {
    let mut long_edid = vec![b'E'; 200];
    long_edid.push(0);
    let mut long_modl = vec![0xFE; 500];
    long_modl.push(0);
    for (edid, modl) in [
        (b"\0".as_slice(), b"\0".as_slice()),
        (long_edid.as_slice(), long_modl.as_slice()),
    ] {
        let body = [
            sub(b"EDID", edid),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", modl),
            sub(b"PNAM", &[0; 4]),
            sub(b"FNAM", &[0; 2]),
            sub(b"MNAM", &[0; 4]),
            sub(b"WBDT", &[0]),
        ]
        .concat();
        let out = inspect(body).unwrap();
        let TypedRecordKind::FurnV131(f) = out.fields else {
            panic!()
        };
        assert_eq!(f.edid().raw_bytes(), edid);
        assert_eq!(f.modl().raw_bytes(), modl);
    }
}

#[test]
fn furn_opaque_fields_and_result_allocation_are_bounded() {
    let mut parts: Vec<_> = TAGS.iter().zip(BYTES).map(|(t, b)| sub(t, b)).collect();
    parts.insert(1, sub(b"VMAD", &[1, 2, 3, 4]));
    parts.insert(3, sub(b"FULL", &[5, 6, 7, 8]));
    parts.insert(5, xxxx_sub(b"CNTO", &[9; 13]));
    parts.push(sub(b"SNAM", &[0xAA; 16]));
    parts.push(sub(b"SNAM", &[0xBB; 32]));
    parts.push(sub(b"FNPR", &[0xCC; 4]));
    parts.push(sub(b"FNPR", &[0xDD; 4]));
    parts.push(sub(b"KWDA", &[0xEE; 8]));
    parts.push(sub(b"DEST", &[0xFF; 8]));
    let rec = build_record(1, 0x2010, 131, &parts.concat());
    let mut limits = TypedInspectLimits::default();
    limits.max_opaque_fields = 2;
    let out = inspect_furn(rec.clone(), limits).unwrap();
    let TypedRecordKind::FurnV131(f) = out.fields else {
        panic!()
    };
    assert_eq!(
        (
            out.total_subrecords,
            out.total_opaque_fields,
            out.opaque_fields.len(),
            out.opaque_fields_truncated
        ),
        (16, 9, 2, true)
    );
    assert_eq!(out.opaque_fields[0].framing.tag.0, *b"VMAD");
    assert_eq!(out.opaque_fields[1].framing.tag.0, *b"FULL");
    assert_eq!(f.edid().framing.subrecord_index, 0);
    assert_eq!(f.wbdt().framing.subrecord_index, 9);
    assert_eq!(f.wbdt().raw_bytes(), &[8]);
    let cap = f.allocated_bytes()
        + out.opaque_fields.capacity() * std::mem::size_of::<TypedOpaqueField>();
    limits.max_result_bytes = cap;
    assert!(inspect_furn(rec.clone(), limits).is_ok());
    limits.max_result_bytes = cap - 1;
    assert!(matches!(
        inspect_furn(rec.clone(), limits).unwrap_err().kind,
        TypedInspectErrorKind::ResultBudgetExceeded { .. }
    ));
    limits.max_result_bytes = cap;
    limits.max_edid_bytes = 1;
    assert!(matches!(
        inspect_furn(rec, limits).unwrap_err().kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 2,
            budget_bytes: 1,
        }
    ));
}

#[test]
fn furn_body_limit_includes_opaque_framing() {
    let mut body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    let padding = 1_048_576 - body.len() - 16;
    body.extend(xxxx_sub(b"SNAM", &vec![0; padding]));
    assert_eq!(inspect(body.clone()).unwrap().decoded_body_bytes, 1_048_576);
    body.truncate(body.len() - padding - 16);
    body.extend(xxxx_sub(b"SNAM", &vec![0; padding + 1]));
    assert_eq!(
        inspect(body).unwrap_err(),
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: 1_048_577,
            budget_bytes: 1_048_576,
        }
    );
}

#[test]
fn furn_scan_limit_counts_opaque_records_after_summary_truncation() {
    let mut body: Vec<_> = TAGS
        .iter()
        .zip(BYTES)
        .flat_map(|(t, b)| sub(t, b))
        .collect();
    let opaque = sub(b"SNAM", &[]);
    body.extend(opaque.repeat(8192 - TAGS.len()));
    let out = inspect(body.clone()).unwrap();
    assert_eq!(out.total_subrecords, 8192);
    assert_eq!(out.total_opaque_fields, 8185);
    assert_eq!(out.opaque_fields.len(), 256);
    assert!(out.opaque_fields_truncated);
    body.extend(opaque);
    assert_eq!(
        inspect(body).unwrap_err(),
        TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 8192 }
    );
}
