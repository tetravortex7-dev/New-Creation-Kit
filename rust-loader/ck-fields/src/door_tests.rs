use std::io::Write;
use std::mem::size_of;

use ck_format::{parse_record_header, ByteSpan, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE};
use ck_io::{MemorySource, SourceGeneration};
use flate2::write::ZlibEncoder;
use flate2::Compression;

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
        b"DOOR".as_slice(),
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

fn inspect_door(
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

const TAGS: [&[u8; 4]; 6] = [b"EDID", b"OBND", b"MODL", b"SNAM", b"ANAM", b"FNAM"];
const BYTES: [&[u8]; 6] = [b"X\0", &[1; 12], b"\xff\0", &[2; 4], &[3; 4], &[4]];
fn full() -> Vec<Vec<u8>> {
    TAGS.into_iter()
        .zip(BYTES)
        .map(|(t, b)| sub(t, b))
        .collect()
}
fn inspect(ver: u16, body: &[u8]) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    inspect_door(build_record(0x810, 0, ver, body), Default::default())
}
#[test]
fn door_header_gate_precedes_decompression() {
    assert_eq!(supported_internal_versions(FOURCC_DOOR), &[115, 126, 131]);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_DOOR, v).is_none(),
            matches!(v, 115 | 126 | 131)
        )
    }
    for v in [0, 114, 116, 125, 127, 130, 132, u16::MAX] {
        assert!(
            matches!(inspect_door(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind,
 TypedInspectErrorKind::UnsupportedInternalVersion{record_type:FOURCC_DOOR,internal_version,supported_versions:[115,126,131],..} if internal_version==v)
        );
    }
}
#[test]
fn door_strict_framing_rejects_every_selected_field_independently() {
    for v in [115, 126, 131] {
        for (i, tag) in TAGS.into_iter().enumerate() {
            let mut parts = full();
            parts.insert(i + 1, sub(tag, BYTES[i]));
            assert!(
                matches!(inspect(v,&parts.concat()).unwrap_err().kind,TypedInspectErrorKind::DuplicateField{tag:t,subrecord_index,..} if t.0==*tag && subrecord_index==i+1)
            );
            let mut parts = full();
            parts[i] = xxxx_sub(tag, BYTES[i]);
            assert!(
                matches!(inspect(v,&parts.concat()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedDoorLayout{tag:t,reason:"extended_size_not_supported",subrecord_index:Some(n),..} if t.0==*tag&&n==i)
            );
            if i == 0 || i == 2 {
                for invalid in [&[][..], b"unterminated", b"a\0b\0"] {
                    let mut parts = full();
                    parts[i] = sub(tag, invalid);
                    assert!(
                        matches!(inspect(v,&parts.concat()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedDoorLayout{tag:t,reason,..} if t.0==*tag&&reason==if i==0{"invalid_edid_termination"}else{"invalid_modl_termination"})
                    );
                }
            } else {
                for n in [BYTES[i].len() - 1, BYTES[i].len() + 1] {
                    let mut parts = full();
                    parts[i] = sub(tag, &vec![0; n]);
                    assert!(
                        matches!(inspect(v,&parts.concat()).unwrap_err().kind,TypedInspectErrorKind::WrongFieldWidth{tag:t,expected,actual,..} if t.0==*tag&&expected==BYTES[i].len() as u64 &&actual==n as u64)
                    );
                }
            }
            if i < 5 {
                let mut parts = full();
                parts.swap(i, i + 1);
                assert!(matches!(
                    inspect(v, &parts.concat()).unwrap_err().kind,
                    TypedInspectErrorKind::UnsupportedDoorLayout {
                        reason: "unexpected_subrecord_order",
                        ..
                    }
                ));
            }
            if matches!(i, 0 | 1 | 5) {
                let mut parts = full();
                parts.remove(i);
                assert!(
                    matches!(inspect(v,&parts.concat()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedDoorLayout{tag:t,subrecord_index:None,offset:None,reason:"missing_required_field"} if t.0==*tag)
                );
            }
        }
        let mut parts = full();
        parts.insert(0, sub(b"VMAD", b""));
        assert!(matches!(
            inspect(v, &parts.concat()).unwrap_err().kind,
            TypedInspectErrorKind::UnsupportedDoorLayout {
                tag: FOURCC_EDID,
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
        let mut cut = full().concat();
        cut.pop();
        assert!(inspect(v, &cut).is_err());
    }
}
#[test]
fn door_optional_shapes_offsets_opaque_and_exact_dynamic_budget() {
    for v in [115, 126, 131] {
        for mask in 0..8 {
            let mut fields: Vec<_> = full()
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !(2..=4).contains(i) || mask & (1 << (i - 2)) != 0)
                .map(|(_, s)| s)
                .collect();
            fields.insert(1, xxxx_sub(b"VMAD", &[8; 3]));
            fields.push(sub(b"ZZZZ", b""));
            let body = fields.concat();
            for compressed in [false, true] {
                let rec = build_record(
                    1,
                    if compressed {
                        RECORD_FLAG_COMPRESSED
                    } else {
                        0
                    },
                    v,
                    &if compressed {
                        compress_body(&body)
                    } else {
                        body.clone()
                    },
                );
                let limits = TypedInspectLimits {
                    max_opaque_fields: 1,
                    ..Default::default()
                };
                let out = inspect_door(rec.clone(), limits).unwrap();
                let f = match (&out.fields, v) {
                    (TypedRecordKind::DoorV131(f), 131)
                    | (TypedRecordKind::DoorLegacy(f), 115 | 126) => f,
                    _ => panic!(),
                };
                assert_eq!(f.edid().raw_bytes(), BYTES[0]);
                assert_eq!(f.obnd().raw_bytes(), BYTES[1]);
                assert_eq!(f.fnam().raw_bytes(), BYTES[5]);
                for (i, val) in [
                    f.modl().map(|f| f.raw_bytes()),
                    f.snam().map(|f| f.raw_bytes()),
                    f.anam().map(|f| f.raw_bytes()),
                ]
                .into_iter()
                .enumerate()
                {
                    assert_eq!(val, (mask & (1 << i) != 0).then_some(BYTES[i + 2]));
                }
                assert_eq!(out.total_opaque_fields, 2);
                assert!(out.opaque_fields_truncated);
                assert_eq!(out.opaque_fields.len(), 1);
                assert!(out.opaque_fields[0].framing.extended_size);
                let space = |offset| {
                    if compressed {
                        TypedFieldOffset::DecodedBody(offset)
                    } else {
                        TypedFieldOffset::SourceFile(24 + offset)
                    }
                };
                assert_eq!(f.edid().framing.offset, space(6));
                assert_eq!(f.obnd().framing.offset, space(33));
                let exact = f.allocated_bytes()
                    + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();
                for (cap, pass) in [(exact, true), (exact - 1, false)] {
                    let result = inspect_door(
                        rec.clone(),
                        TypedInspectLimits {
                            max_result_bytes: cap,
                            ..limits
                        },
                    );
                    if pass {
                        result.unwrap();
                    } else {
                        assert!(
                            matches!(result.unwrap_err().kind,TypedInspectErrorKind::ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==exact &&budget_bytes==cap)
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn door_budgets_body_count_edid_and_long_normal_model() {
    let mut parts = full();
    let mut long = vec![0xff; u16::MAX as usize];
    *long.last_mut().unwrap() = 0;
    parts[2] = sub(b"MODL", &long);
    let rec = build_record(1, 0, 131, &parts.concat());
    let limits = TypedInspectLimits::default();
    let out = inspect_door(rec.clone(), limits).unwrap();
    assert_eq!(out.total_subrecords, 6);
    for (l, n) in [
        (
            TypedInspectLimits {
                max_edid_bytes: 1,
                ..limits
            },
            0,
        ),
        (
            TypedInspectLimits {
                max_subrecords: 5,
                ..limits
            },
            1,
        ),
        (
            TypedInspectLimits {
                max_body_bytes: 100,
                ..limits
            },
            2,
        ),
    ] {
        let err = inspect_door(rec.clone(), l).unwrap_err().kind;
        assert!(matches!(
            (err, n),
            (
                TypedInspectErrorKind::EdidBudgetExceeded {
                    requested_bytes: 2,
                    budget_bytes: 1
                },
                0
            ) | (
                TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 5 },
                1
            ) | (
                TypedInspectErrorKind::BodyBudgetExceeded {
                    budget_bytes: 100,
                    ..
                },
                2
            )
        ));
    }
}
