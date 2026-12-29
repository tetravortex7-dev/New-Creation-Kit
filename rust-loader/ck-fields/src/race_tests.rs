use std::io::Write;
use std::mem::size_of;

use ck_format::{parse_record_header, ByteSpan, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE};
use ck_io::{MemorySource, SourceGeneration};
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::{
    inspect_typed_record_from_memory_source, TypedFieldOffset, TypedInspectErrorKind,
    TypedInspectLimits, TypedOpaqueField, TypedRecordKind, FOURCC_BOD2, FOURCC_DATA, FOURCC_EDID,
    FOURCC_PNAM, FOURCC_RACE, FOURCC_UNAM, MAX_TYPED_OPAQUE_FIELDS, MAX_TYPED_RACE_BODY_BYTES,
    MAX_TYPED_RACE_SUBRECORDS, RACE_DATA_BYTES,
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
        b"RACE".as_slice(),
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

fn inspect_race(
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

fn sample_data(seed: u8) -> [u8; RACE_DATA_BYTES] {
    let mut out = [0u8; RACE_DATA_BYTES];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    out
}

#[test]
fn race_v131_fields_compressed_xxxx_and_absent() {
    let data = sample_data(7);
    let body = [
        sub(b"EDID", b"HumanRace\0"),
        sub(b"FULL", &[1, 2, 3, 4]),
        xxxx_sub(b"DATA", &data),
        sub(b"BOD2", &[0x01, 0x02, 0x03, 0x04]),
        sub(b"PNAM", &[0x00, 0x00, 0x80, 0x3F]),
        sub(b"UNAM", &[0x00, 0x00, 0x00, 0x40]),
        sub(b"ATKD", &[0xAA; 44]),
    ]
    .concat();

    let plain = inspect_race(
        build_record(0x13746, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(plain.record_type, FOURCC_RACE);
    assert_eq!(plain.internal_version, 131);
    assert!(!plain.is_compressed);
    assert_eq!(plain.total_subrecords, 7);
    assert_eq!(plain.total_opaque_fields, 2);
    assert!(!plain.opaque_fields_truncated);
    let TypedRecordKind::RaceV131(fields) = plain.fields else {
        panic!()
    };
    let edid = fields.edid.unwrap();
    assert_eq!(edid.raw_bytes(), b"HumanRace\0");
    assert_eq!(edid.framing.offset, TypedFieldOffset::SourceFile(30));
    let race_data = fields.data.unwrap();
    assert_eq!(race_data.raw_bytes(), &data);
    assert!(race_data.framing.extended_size);
    assert_eq!(race_data.framing.subrecord_index, 2);
    assert_eq!(fields.bod2.unwrap().raw_u32(), 0x04030201);
    assert_eq!(fields.pnam.unwrap().raw_u32(), 0x3F800000);
    assert_eq!(fields.unam.unwrap().raw_u32(), 0x40000000);

    let compressed = inspect_race(
        build_record(0x13746, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert!(compressed.is_compressed);
    let TypedRecordKind::RaceV131(c_fields) = compressed.fields else {
        panic!()
    };
    assert_eq!(
        c_fields.edid.unwrap().framing.offset,
        TypedFieldOffset::DecodedBody(6)
    );
    assert_eq!(c_fields.data.unwrap().raw_bytes(), &data);

    let empty = inspect_race(
        build_record(0x800, 0, 131, &sub(b"DESC", b"\0")),
        TypedInspectLimits::default(),
    )
    .unwrap();
    let TypedRecordKind::RaceV131(e_fields) = empty.fields else {
        panic!()
    };
    assert!(e_fields.edid.is_none());
    assert!(e_fields.data.is_none());
    assert!(e_fields.bod2.is_none());
    assert!(e_fields.pnam.is_none());
    assert!(e_fields.unam.is_none());
    assert_eq!(empty.total_opaque_fields, 1);
}

#[test]
fn race_rejects_unproven_versions_duplicates_and_wrong_widths() {
    let data = sample_data(1);
    for ver in [0u16, 40, 130, 132, u16::MAX] {
        let err = inspect_race(
            build_record(0x800, 0, ver, &sub(b"EDID", b"R\0")),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_RACE,
                internal_version: ver,
                supported_version: 131,
                supported_versions: &[131],
            }
        );
    }

    for (tag, payload) in [
        (FOURCC_EDID, b"R\0".as_slice()),
        (FOURCC_DATA, data.as_slice()),
        (FOURCC_BOD2, &[0; 4]),
        (FOURCC_PNAM, &[0; 4]),
        (FOURCC_UNAM, &[0; 4]),
    ] {
        let first = sub(&tag.0, payload);
        let expected_offset = RECORD_HEADER_SIZE + first.len() as u64;
        let body = [first.clone(), first].concat();
        let err = inspect_race(
            build_record(0x801, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::DuplicateField {
                tag,
                subrecord_index: 1,
                offset: expected_offset,
            }
        );
    }

    for width in [0usize, 199, 201] {
        let body = sub(b"DATA", &vec![0u8; width]);
        let err = inspect_race(
            build_record(0x802, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::WrongFieldWidth {
                tag: FOURCC_DATA,
                subrecord_index: 0,
                expected: RACE_DATA_BYTES as u64,
                actual: width as u64,
                offset: RECORD_HEADER_SIZE + 6,
            }
        );
    }

    for tag in [FOURCC_BOD2, FOURCC_PNAM, FOURCC_UNAM] {
        for width in [0usize, 3, 5] {
            let body = sub(&tag.0, &vec![0u8; width]);
            let err = inspect_race(
                build_record(0x803, 0, 131, &body),
                TypedInspectLimits::default(),
            )
            .unwrap_err();
            assert_eq!(
                err.kind,
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index: 0,
                    expected: 4,
                    actual: width as u64,
                    offset: RECORD_HEADER_SIZE + 6,
                }
            );
        }
    }
}

#[test]
fn race_streaming_subrecord_cap_and_result_budget() {
    let data = sample_data(3);
    let mut body = [
        sub(b"EDID", b"HumanRace\0"),
        sub(b"DATA", &data),
        sub(b"BOD2", &[1; 4]),
        sub(b"PNAM", &[2; 4]),
        sub(b"UNAM", &[3; 4]),
    ]
    .concat();
    let opaque_count = 31_239 - 5;
    body.extend(sub(b"MNAM", &[]).repeat(opaque_count));
    let mut limits = TypedInspectLimits::default();
    limits.max_subrecords = MAX_TYPED_RACE_SUBRECORDS;
    let out = inspect_race(build_record(0x13746, 0, 131, &body), limits).unwrap();
    assert_eq!(out.total_subrecords, 31_239);
    assert_eq!(out.total_opaque_fields, opaque_count);
    assert_eq!(out.opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert!(out.opaque_fields_truncated);

    let exact_cap = sub(b"MNAM", &[]).repeat(MAX_TYPED_RACE_SUBRECORDS);
    let ok = inspect_race(build_record(0x804, 0, 131, &exact_cap), limits).unwrap();
    assert_eq!(ok.total_subrecords, MAX_TYPED_RACE_SUBRECORDS);

    let over_cap = sub(b"MNAM", &[]).repeat(MAX_TYPED_RACE_SUBRECORDS + 1);
    let err = inspect_race(build_record(0x805, 0, 131, &over_cap), limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::SubrecordCountLimitExceeded {
            limit: MAX_TYPED_RACE_SUBRECORDS
        }
    );

    let small_body = [
        sub(b"EDID", b"R\0"),
        sub(b"DATA", &data),
        sub(b"FULL", &[0; 4]),
    ]
    .concat();
    let exact_bytes = 2 + RACE_DATA_BYTES + size_of::<TypedOpaqueField>();
    let mut exact_limits = TypedInspectLimits::default();
    exact_limits.max_result_bytes = exact_bytes;
    inspect_race(build_record(0x806, 0, 131, &small_body), exact_limits).unwrap();
    exact_limits.max_result_bytes = exact_bytes - 1;
    let err = inspect_race(build_record(0x806, 0, 131, &small_body), exact_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes: exact_bytes,
            budget_bytes: exact_bytes - 1,
        }
    );

    let mut body_limits = TypedInspectLimits::default();
    body_limits.max_body_bytes = MAX_TYPED_RACE_BODY_BYTES;
    body_limits.max_subrecords = MAX_TYPED_RACE_SUBRECORDS;
    let exact_body = xxxx_sub(b"ATKD", &vec![0u8; MAX_TYPED_RACE_BODY_BYTES as usize - 16]);
    assert_eq!(exact_body.len() as u64, MAX_TYPED_RACE_BODY_BYTES);
    let ok_body = inspect_race(build_record(0x807, 0, 131, &exact_body), body_limits).unwrap();
    assert_eq!(ok_body.decoded_body_bytes, MAX_TYPED_RACE_BODY_BYTES);
    assert_eq!(ok_body.total_opaque_fields, 1);

    let over_body = xxxx_sub(b"ATKD", &vec![0u8; MAX_TYPED_RACE_BODY_BYTES as usize - 15]);
    assert_eq!(over_body.len() as u64, MAX_TYPED_RACE_BODY_BYTES + 1);
    let err = inspect_race(build_record(0x808, 0, 131, &over_body), body_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: MAX_TYPED_RACE_BODY_BYTES + 1,
            budget_bytes: MAX_TYPED_RACE_BODY_BYTES,
        }
    );

    let short_compressed_over = compress_body(&over_body);
    let stream_len = (short_compressed_over.len() - 4) as u64;
    assert!(stream_len < MAX_TYPED_RACE_BODY_BYTES);
    let err = inspect_race(
        build_record(0x809, RECORD_FLAG_COMPRESSED, 131, &short_compressed_over),
        body_limits,
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: MAX_TYPED_RACE_BODY_BYTES + 1,
            budget_bytes: MAX_TYPED_RACE_BODY_BYTES,
        }
    );
}
