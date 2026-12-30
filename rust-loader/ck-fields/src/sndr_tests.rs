use ck_format::{parse_record_header, ByteSpan, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE};
use ck_io::{MemorySource, SourceGeneration};
use std::mem::size_of;

use crate::*;
use TypedInspectErrorKind::*;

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
        b"SNDR".as_slice(),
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

fn inspect_sndr(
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

fn reject(body: &[u8]) -> TypedInspectErrorKind {
    inspect_sndr(build_record(1, 0, 131, body), Default::default())
        .unwrap_err()
        .kind
}

#[test]
fn sndr_dispatch_version_and_flag_precedence() {
    assert!(is_supported_typed_record_type(FOURCC_SNDR));
    assert_eq!(supported_internal_versions(FOURCC_SNDR), &[131]);
    assert_eq!(unsupported_version_reason(FOURCC_SNDR, 131), None);
    for v in [0, 57, 112, 126, 130, 132, u16::MAX] {
        assert_eq!(
            unsupported_version_reason(FOURCC_SNDR, v),
            Some("typed_inspection_verified_only_for_internal_version_131")
        );
        assert!(matches!(
            inspect_sndr(
                build_record(1, RECORD_FLAG_COMPRESSED, v, &[]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            UnsupportedInternalVersion {
                record_type: FOURCC_SNDR,
                internal_version,
                supported_version: 131,
                supported_versions: &[131],
            } if internal_version == v
        ));
    }
    for bit in 0..32 {
        let flags = 1u32 << bit;
        let expected = if flags == RECORD_FLAG_COMPRESSED {
            "compressed_sndr_not_supported"
        } else {
            "unobserved_sndr_flags"
        };
        assert!(matches!(
            inspect_sndr(build_record(1, flags, 131, &[]), Default::default())
                .unwrap_err()
                .kind,
            UnsupportedSndrLayout {
                tag: FOURCC_SNDR,
                subrecord_index: None,
                offset: None,
                reason,
            } if reason == expected
        ));
    }
}

#[test]
fn sndr_optional_subsets_physical_order_and_opaque_preservation() {
    for mask in 0u8..8 {
        let mut parts: Vec<(&[u8; 4], Vec<u8>, bool)> = vec![
            (b"EDID", b"SynthSndr\0".to_vec(), true),
            (b"CNAM", vec![0x53, 0x54, 0x44, 0x53], true),
        ];
        if (mask & 1) != 0 {
            parts.push((b"GNAM", vec![0x11, 0x22, 0x33, 0x00], true));
        }
        parts.push((b"ANAM", b"sound\\fx\\dummy1.wav\0".to_vec(), false));
        parts.push((b"ANAM", b"sound\\fx\\dummy2.wav\0".to_vec(), false));
        if (mask & 2) != 0 {
            parts.push((b"ONAM", vec![0x44, 0x55, 0x66, 0x00], true));
        }
        parts.push((b"CTDA", vec![0xaa; 32], false));
        if (mask & 4) != 0 {
            parts.push((b"LNAM", vec![0x77, 0x88, 0x99, 0x00], true));
        }
        parts.push((b"BNAM", vec![0xbb; 6], false));
        parts.push((b"DNAM", vec![0xcc; 10], false));

        let body: Vec<u8> = parts
            .iter()
            .flat_map(|(tag, data, _)| sub(tag, data))
            .collect();
        let out = inspect_sndr(build_record(1, 0, 131, &body), Default::default()).unwrap();
        assert_eq!(out.record_type, FOURCC_SNDR);
        assert_eq!(out.internal_version, 131);
        assert!(!out.is_compressed);
        assert_eq!(out.decoded_body_bytes, body.len() as u64);
        assert_eq!(out.total_subrecords, parts.len());
        assert_eq!(out.total_opaque_fields, 5);
        assert!(!out.opaque_fields_truncated);
        assert_eq!(out.opaque_fields.len(), 5);

        let TypedRecordKind::SndrV131(fields) = out.fields else {
            panic!()
        };
        let expected_selected: Vec<(usize, &[u8; 4], &[u8])> = parts
            .iter()
            .enumerate()
            .filter(|(_, (_, _, sel))| *sel)
            .map(|(i, (t, b, _))| (i, *t, b.as_slice()))
            .collect();
        assert_eq!(fields.raw_fields().len(), expected_selected.len());
        assert_eq!(fields.raw(b"EDID"), Some(b"SynthSndr\0".as_slice()));
        assert_eq!(
            fields.raw(b"CNAM"),
            Some([0x53, 0x54, 0x44, 0x53].as_slice())
        );
        assert_eq!(fields.raw(b"GNAM").is_some(), (mask & 1) != 0);
        assert_eq!(fields.raw(b"ONAM").is_some(), (mask & 2) != 0);
        assert_eq!(fields.raw(b"LNAM").is_some(), (mask & 4) != 0);
        assert_eq!(fields.field(b"ANAM"), None);

        let mut offsets = Vec::new();
        let mut cursor = 24u64;
        for (_, data, _) in &parts {
            offsets.push(cursor + 6);
            cursor += 6 + data.len() as u64;
        }
        for ((frame, raw), (idx, tag, expected_raw)) in
            fields.raw_fields().zip(expected_selected.iter())
        {
            assert_eq!(frame.tag.0, **tag);
            assert_eq!(frame.subrecord_index, *idx);
            assert_eq!(frame.offset, TypedFieldOffset::SourceFile(offsets[*idx]));
            assert_eq!(frame.data_len, expected_raw.len() as u64);
            assert!(!frame.extended_size);
            assert_eq!(raw, *expected_raw);
        }
        let expected_opaque: Vec<(usize, &[u8; 4], usize)> = parts
            .iter()
            .enumerate()
            .filter(|(_, (_, _, sel))| !*sel)
            .map(|(i, (t, b, _))| (i, *t, b.len()))
            .collect();
        for (opaque, (idx, tag, len)) in out.opaque_fields.iter().zip(expected_opaque.iter()) {
            assert_eq!(opaque.framing.tag.0, **tag);
            assert_eq!(opaque.framing.subrecord_index, *idx);
            assert_eq!(
                opaque.framing.offset,
                TypedFieldOffset::SourceFile(offsets[*idx])
            );
            assert_eq!(opaque.framing.data_len, *len as u64);
            assert!(!opaque.framing.extended_size);
        }
    }

    let reordered = [
        sub(b"BNAM", &[1; 10]),
        sub(b"LNAM", &[4; 4]),
        sub(b"CNAM", &[2; 4]),
        sub(b"ONAM", &[3; 4]),
        sub(b"EDID", b"\xff\0"),
        sub(b"GNAM", &[5; 4]),
        xxxx_sub(b"DNAM", &[9; 12]),
    ]
    .concat();
    let out = inspect_sndr(build_record(2, 0, 131, &reordered), Default::default()).unwrap();
    let TypedRecordKind::SndrV131(fields) = out.fields else {
        panic!()
    };
    let tags: Vec<[u8; 4]> = fields.raw_fields().map(|(f, _)| f.tag.0).collect();
    assert_eq!(tags, [*b"LNAM", *b"CNAM", *b"ONAM", *b"EDID", *b"GNAM"]);
    let indices: Vec<usize> = fields
        .raw_fields()
        .map(|(f, _)| f.subrecord_index)
        .collect();
    assert_eq!(indices, [1, 2, 3, 4, 5]);
    assert_eq!(out.total_opaque_fields, 2);
    assert_eq!(out.opaque_fields[0].framing.tag.0, *b"BNAM");
    assert_eq!(out.opaque_fields[0].framing.subrecord_index, 0);
    assert!(!out.opaque_fields[0].framing.extended_size);
    assert_eq!(out.opaque_fields[1].framing.tag.0, *b"DNAM");
    assert_eq!(out.opaque_fields[1].framing.subrecord_index, 6);
    assert!(out.opaque_fields[1].framing.extended_size);
}

#[test]
fn sndr_edid_lengths_and_negative_validation() {
    for len in [1usize, 2, 8, 66, 65535] {
        let mut edid = vec![0xfe; len];
        edid[len - 1] = 0;
        let body = [sub(b"EDID", &edid), sub(b"CNAM", &[1, 2, 3, 4])].concat();
        let out = inspect_sndr(build_record(1, 0, 131, &body), Default::default()).unwrap();
        let TypedRecordKind::SndrV131(fields) = out.fields else {
            panic!()
        };
        assert_eq!(fields.raw(b"EDID"), Some(edid.as_slice()));
    }

    assert!(matches!(
        reject(&[]),
        UnsupportedSndrLayout {
            tag: FOURCC_EDID,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        }
    ));
    assert!(matches!(
        reject(&sub(b"CNAM", &[1; 4])),
        UnsupportedSndrLayout {
            tag: FOURCC_EDID,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        }
    ));
    assert!(matches!(
        reject(&sub(b"EDID", b"a\0")),
        UnsupportedSndrLayout {
            tag: FOURCC_CNAM,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        }
    ));

    for bad_edid in [b"".as_slice(), b"abc", b"a\0b\0", b"\0\0"] {
        let body = [sub(b"EDID", bad_edid), sub(b"CNAM", &[1; 4])].concat();
        assert!(matches!(
            reject(&body),
            UnsupportedSndrLayout {
                tag: FOURCC_EDID,
                subrecord_index: Some(0),
                offset: Some(24),
                reason: "invalid_edid_termination",
            }
        ));
    }

    let base = vec![
        sub(b"EDID", b"x\0"),
        sub(b"CNAM", &[1; 4]),
        sub(b"GNAM", &[2; 4]),
        sub(b"ONAM", &[3; 4]),
        sub(b"LNAM", &[4; 4]),
    ];
    for (i, field) in base.iter().enumerate() {
        let tag: &[u8; 4] = field[..4].try_into().unwrap();
        let header_off = 24 + base[..i].concat().len() as u64;

        let mut dup = base.clone();
        dup.insert(i, field.clone());
        assert!(matches!(
            reject(&dup.concat()),
            DuplicateField {
                tag: t,
                subrecord_index,
                offset,
            } if t.0 == *tag && subrecord_index == i + 1 && offset == header_off + field.len() as u64
        ));

        let mut ext = base.clone();
        ext[i] = xxxx_sub(tag, &field[6..]);
        assert!(matches!(
            reject(&ext.concat()),
            UnsupportedSndrLayout {
                tag: t,
                subrecord_index: Some(idx),
                offset: Some(off),
                reason: "extended_size_not_supported",
            } if t.0 == *tag && idx == i && off == header_off + 10
        ));

        if tag != b"EDID" {
            for bad_len in [0usize, 3, 5, 8] {
                let mut bad_w = base.clone();
                bad_w[i] = sub(tag, &vec![0u8; bad_len]);
                assert!(matches!(
                    reject(&bad_w.concat()),
                    WrongFieldWidth {
                        tag: t,
                        subrecord_index,
                        offset,
                        expected: 4,
                        actual,
                    } if t.0 == *tag && subrecord_index == i && offset == header_off + 6 && actual == bad_len as u64
                ));
            }
        }
    }

    let valid = base.concat();
    assert!(matches!(
        reject(&valid[..valid.len() - 1]),
        MalformedSubrecordFraming { .. }
    ));
}

#[test]
fn sndr_budgets_opaque_truncation_and_subrecord_cap() {
    let body = [
        sub(b"EDID", b"abcd\0"),
        sub(b"CNAM", &[1; 4]),
        sub(b"GNAM", &[2; 4]),
        sub(b"ANAM", b"a.wav\0"),
        sub(b"BNAM", &[0; 6]),
    ]
    .concat();
    let run = |limits| inspect_sndr(build_record(1, 0, 131, &body), limits);
    let out = run(Default::default()).unwrap();
    let TypedRecordKind::SndrV131(fields) = out.fields else {
        panic!()
    };
    let exact =
        fields.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();
    assert_eq!(
        exact,
        3 * size_of::<(TypedFieldFraming, Vec<u8>)>()
            + 5
            + 4
            + 4
            + 2 * size_of::<TypedOpaqueField>()
    );
    assert!(run(TypedInspectLimits {
        max_result_bytes: exact,
        ..Default::default()
    })
    .is_ok());
    assert!(matches!(
        run(TypedInspectLimits {
            max_result_bytes: exact - 1,
            ..Default::default()
        })
        .unwrap_err()
        .kind,
        ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } if requested_bytes == exact && budget_bytes == exact - 1
    ));
    assert!(matches!(
        run(TypedInspectLimits {
            max_edid_bytes: 4,
            ..Default::default()
        })
        .unwrap_err()
        .kind,
        EdidBudgetExceeded {
            requested_bytes: 5,
            budget_bytes: 4,
        }
    ));
    assert!(matches!(
        run(TypedInspectLimits {
            max_body_bytes: body.len() as u64 - 1,
            ..Default::default()
        })
        .unwrap_err()
        .kind,
        BodyBudgetExceeded { .. }
    ));

    let mut many_opaque = vec![sub(b"EDID", b"x\0"), sub(b"CNAM", &[1; 4])];
    for _ in 0..260 {
        many_opaque.push(sub(b"CTDA", &[0; 4]));
    }
    let out = inspect_sndr(
        build_record(1, 0, 131, &many_opaque.concat()),
        Default::default(),
    )
    .unwrap();
    assert_eq!(out.total_subrecords, 262);
    assert_eq!(out.total_opaque_fields, 260);
    assert_eq!(out.opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert!(out.opaque_fields_truncated);

    assert!(matches!(
        inspect_sndr(
            build_record(1, 0, 131, &many_opaque.concat()),
            TypedInspectLimits {
                max_subrecords: 261,
                ..Default::default()
            }
        )
        .unwrap_err()
        .kind,
        SubrecordCountLimitExceeded { limit: 261 }
    ));
}
