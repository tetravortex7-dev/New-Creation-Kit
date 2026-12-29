use std::io::Write;

use ck_format::{
    parse_record_header, ByteSpan, FourCc, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE,
};
use ck_io::{MemorySource, SourceGeneration};
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::{
    inspect_typed_record_from_memory_source, TypedFieldOffset, TypedInspectErrorKind,
    TypedInspectLimits, TypedRecordKind, CLAS_DATA_BYTES, CLAS_PRPS_LEN_56, CLAS_PRPS_LEN_64,
    FOURCC_CLAS, FOURCC_DATA, FOURCC_DESC, FOURCC_EDID, FOURCC_FULL, FOURCC_PRPS,
    MAX_TYPED_BODY_BYTES,
};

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
        b"CLAS".as_slice(),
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

fn compress_body(body: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body).unwrap();
    let stream = encoder.finish().unwrap();
    [&(body.len() as u32).to_le_bytes(), stream.as_slice()].concat()
}

fn inspect_clas(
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

fn sample_prps(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add((i as u8).wrapping_mul(3)))
        .collect()
}

fn sample_data(seed: u8) -> [u8; CLAS_DATA_BYTES] {
    let mut out = [0u8; CLAS_DATA_BYTES];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    out
}

#[test]
fn clas_v131_observed_layouts_and_compressed() {
    let prps56 = sample_prps(CLAS_PRPS_LEN_56, 1);
    let prps64 = sample_prps(CLAS_PRPS_LEN_64, 9);
    let data = sample_data(0x20);

    let with_full = [
        sub(b"EDID", b"Combatant\0"),
        sub(b"FULL", &[0x01, 0x02, 0x03, 0x04]),
        sub(b"DESC", &[0x05, 0x06, 0x07, 0x08]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data),
    ]
    .concat();
    let out5 = inspect_clas(
        build_record(0x800, 0, 131, &with_full),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(out5.record_type, FOURCC_CLAS);
    assert_eq!(out5.internal_version, 131);
    assert!(!out5.is_compressed);
    assert_eq!(out5.total_subrecords, 5);
    assert_eq!(out5.total_opaque_fields, 0);
    assert!(!out5.opaque_fields_truncated);
    assert!(out5.opaque_fields.is_empty());
    let TypedRecordKind::ClasV131(f5) = out5.fields else {
        panic!()
    };
    assert_eq!(f5.edid.raw_bytes(), b"Combatant\0");
    assert_eq!(f5.edid.framing.offset, TypedFieldOffset::SourceFile(30));
    assert_eq!(f5.full.unwrap().raw_u32(), 0x0403_0201);
    assert_eq!(f5.desc.raw_u32(), 0x0807_0605);
    assert_eq!(f5.prps.raw_bytes(), prps56.as_slice());
    assert_eq!(f5.prps.len(), CLAS_PRPS_LEN_56);
    assert_eq!(f5.data.raw_bytes(), &data);

    let without_full = [
        sub(b"EDID", b"NoFull\0"),
        sub(b"DESC", &[0x00, 0x00, 0x00, 0x00]),
        sub(b"PRPS", &prps64),
        sub(b"DATA", &data),
    ]
    .concat();
    let out4 = inspect_clas(
        build_record(0x801, 0, 131, &without_full),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(out4.total_subrecords, 4);
    let TypedRecordKind::ClasV131(f4) = out4.fields else {
        panic!()
    };
    assert!(f4.full.is_none());
    assert_eq!(f4.desc.raw_u32(), 0);
    assert_eq!(f4.prps.raw_bytes(), prps64.as_slice());
    assert_eq!(f4.prps.len(), CLAS_PRPS_LEN_64);
    assert_eq!(f4.data.raw_bytes(), &data);

    let comp = inspect_clas(
        build_record(
            0x802,
            RECORD_FLAG_COMPRESSED,
            131,
            &compress_body(&with_full),
        ),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert!(comp.is_compressed);
    let TypedRecordKind::ClasV131(fc) = comp.fields else {
        panic!()
    };
    assert_eq!(fc.edid.framing.offset, TypedFieldOffset::DecodedBody(6));
    assert_eq!(fc.prps.raw_bytes(), prps56.as_slice());
    assert_eq!(fc.data.raw_bytes(), &data);
}

#[test]
fn clas_rejects_versions_duplicates_widths_extended_missing_order_and_unknown() {
    let prps56 = sample_prps(CLAS_PRPS_LEN_56, 2);
    let data = sample_data(3);
    let valid_body = [
        sub(b"EDID", b"Cls\0"),
        sub(b"FULL", &[1; 4]),
        sub(b"DESC", &[2; 4]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data),
    ]
    .concat();

    for ver in [0u16, 40, 130, 132, u16::MAX] {
        let err = inspect_clas(
            build_record(0x800, 0, ver, &valid_body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_CLAS,
                internal_version: ver,
                supported_version: 131,
                supported_versions: &[131],
            }
        );
    }

    for (tag, payload) in [
        (FOURCC_EDID, b"Cls\0".as_slice()),
        (FOURCC_FULL, &[1u8; 4]),
        (FOURCC_DESC, &[2u8; 4]),
        (FOURCC_PRPS, prps56.as_slice()),
        (FOURCC_DATA, data.as_slice()),
    ] {
        let first = sub(&tag.0, payload);
        let body = [first.clone(), first].concat();
        let err = inspect_clas(
            build_record(0x801, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::DuplicateField {
                tag,
                subrecord_index: 1,
                offset: RECORD_HEADER_SIZE + sub(&tag.0, payload).len() as u64,
            }
        );
    }

    for (tag, bad_widths, expected) in [
        (FOURCC_FULL, [0usize, 3, 5].as_slice(), 4u64),
        (FOURCC_DESC, [0, 3, 5].as_slice(), 4),
        (FOURCC_PRPS, [0, 55, 57, 60, 63, 65].as_slice(), 56),
        (FOURCC_DATA, [0, 4, 7, 9].as_slice(), 8),
    ] {
        for &w in bad_widths {
            let body = sub(&tag.0, &vec![0u8; w]);
            let err = inspect_clas(
                build_record(0x802, 0, 131, &body),
                TypedInspectLimits::default(),
            )
            .unwrap_err();
            assert_eq!(
                err.kind,
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index: 0,
                    expected,
                    actual: w as u64,
                    offset: RECORD_HEADER_SIZE + 6,
                }
            );
        }
    }

    for (tag, payload) in [
        (FOURCC_EDID, b"Cls\0".as_slice()),
        (FOURCC_FULL, &[1u8; 4]),
        (FOURCC_DESC, &[2u8; 4]),
        (FOURCC_PRPS, prps56.as_slice()),
        (FOURCC_DATA, data.as_slice()),
    ] {
        let body = xxxx_sub(&tag.0, payload);
        let err = inspect_clas(
            build_record(0x803, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedClasLayout {
                tag,
                subrecord_index: Some(0),
                offset: Some(RECORD_HEADER_SIZE + 10),
                reason: "extended_size_not_supported",
            }
        );
    }

    for (missing_tag, body) in [
        (FOURCC_EDID, Vec::new()),
        (
            FOURCC_EDID,
            [
                sub(b"DESC", &[2; 4]),
                sub(b"PRPS", &prps56),
                sub(b"DATA", &data),
            ]
            .concat(),
        ),
        (
            FOURCC_DESC,
            [
                sub(b"EDID", b"Cls\0"),
                sub(b"FULL", &[1; 4]),
                sub(b"PRPS", &prps56),
                sub(b"DATA", &data),
            ]
            .concat(),
        ),
        (
            FOURCC_PRPS,
            [
                sub(b"EDID", b"Cls\0"),
                sub(b"DESC", &[2; 4]),
                sub(b"DATA", &data),
            ]
            .concat(),
        ),
        (
            FOURCC_DATA,
            [
                sub(b"EDID", b"Cls\0"),
                sub(b"FULL", &[1; 4]),
                sub(b"DESC", &[2; 4]),
                sub(b"PRPS", &prps56),
            ]
            .concat(),
        ),
    ] {
        let err = inspect_clas(
            build_record(0x804, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedClasLayout {
                tag: missing_tag,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            }
        );
    }

    for (bad_order, expected_tag, expected_idx) in [
        (
            [
                sub(b"DESC", &[2; 4]),
                sub(b"EDID", b"Cls\0"),
                sub(b"PRPS", &prps56),
                sub(b"DATA", &data),
            ]
            .concat(),
            FOURCC_DESC,
            0usize,
        ),
        (
            [
                sub(b"EDID", b"Cls\0"),
                sub(b"DESC", &[2; 4]),
                sub(b"FULL", &[1; 4]),
                sub(b"PRPS", &prps56),
                sub(b"DATA", &data),
            ]
            .concat(),
            FOURCC_DESC,
            1,
        ),
        (
            [
                sub(b"EDID", b"Cls\0"),
                sub(b"FULL", &[1; 4]),
                sub(b"PRPS", &prps56),
                sub(b"DESC", &[2; 4]),
                sub(b"DATA", &data),
            ]
            .concat(),
            FOURCC_PRPS,
            2,
        ),
        (
            [
                sub(b"EDID", b"Cls\0"),
                sub(b"FULL", &[1; 4]),
                sub(b"DESC", &[2; 4]),
                sub(b"DATA", &data),
                sub(b"PRPS", &prps56),
            ]
            .concat(),
            FOURCC_DATA,
            3,
        ),
    ] {
        let err = inspect_clas(
            build_record(0x805, 0, 131, &bad_order),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err.kind,
            TypedInspectErrorKind::UnsupportedClasLayout {
                tag,
                subrecord_index: Some(idx),
                offset: Some(_),
                reason: "unexpected_subrecord_order",
            } if tag == expected_tag && idx == expected_idx
        ));
    }

    let with_extra = [valid_body, sub(b"ZZZZ", &[0; 4])].concat();
    let err = inspect_clas(
        build_record(0x806, 0, 131, &with_extra),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        err.kind,
        TypedInspectErrorKind::UnsupportedClasLayout {
            tag,
            subrecord_index: Some(5),
            offset: Some(_),
            reason: "unexpected_subrecord_tag",
        } if tag == FourCc(*b"ZZZZ")
    ));
}

#[test]
fn clas_budgets_remain_bounded() {
    let prps56 = sample_prps(CLAS_PRPS_LEN_56, 4);
    let data = sample_data(5);
    let body = [
        sub(b"EDID", b"ClassA\0"),
        sub(b"DESC", &[1; 4]),
        sub(b"PRPS", &prps56),
        sub(b"DATA", &data),
    ]
    .concat();

    let out = inspect_clas(
        build_record(0x810, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    let TypedRecordKind::ClasV131(fields) = out.fields else {
        panic!()
    };
    let exact = fields.edid.allocated_bytes() + fields.prps.allocated_bytes();

    let mut exact_limits = TypedInspectLimits::default();
    exact_limits.max_result_bytes = exact;
    inspect_clas(build_record(0x810, 0, 131, &body), exact_limits).unwrap();

    exact_limits.max_result_bytes = exact - 1;
    let err = inspect_clas(build_record(0x810, 0, 131, &body), exact_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes: exact,
            budget_bytes: exact - 1,
        }
    );

    let mut edid_limits = TypedInspectLimits::default();
    edid_limits.max_edid_bytes = 6;
    let err = inspect_clas(build_record(0x810, 0, 131, &body), edid_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 7,
            budget_bytes: 6,
        }
    );

    let over_1m = xxxx_sub(b"DATA", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(over_1m.len() as u64, MAX_TYPED_BODY_BYTES + 1);
    let err = inspect_clas(
        build_record(0x811, 0, 131, &over_1m),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: MAX_TYPED_BODY_BYTES + 1,
            budget_bytes: MAX_TYPED_BODY_BYTES,
        }
    );
}
