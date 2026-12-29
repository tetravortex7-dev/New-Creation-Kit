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
    assert_eq!(supported_internal_versions(FOURCC_CONT), &[131]);
    for v in [0, 121, 127, 128, 129, 130, 132, 65535] {
        assert!(
            matches!(inspect_cont(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedInternalVersion{record_type:FOURCC_CONT,internal_version,..} if internal_version==v)
        );
    }
    assert!(matches!(
        inspect_cont(
            build_record(1, RECORD_FLAG_COMPRESSED, 131, &[]),
            Default::default()
        )
        .unwrap_err()
        .kind,
        TypedInspectErrorKind::UnsupportedContLayout {
            tag: FOURCC_CONT,
            subrecord_index: None,
            offset: None,
            reason: "compressed_cont_not_supported",
        }
    ));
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
