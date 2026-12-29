use std::io::Write;
use std::mem::size_of;

use ck_format::{
    parse_record_header, ByteSpan, FourCc, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE,
};
use ck_io::{MemorySource, SourceGeneration};
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::{
    inspect_typed_record_from_memory_source, TypedFieldOffset, TypedInspectErrorKind,
    TypedInspectLimits, TypedOpaqueField, TypedRecordKind, FOURCC_ACBS, FOURCC_AIDT, FOURCC_DATA,
    FOURCC_DNAM, FOURCC_EDID, FOURCC_NPC, FOURCC_OBND, MAX_TYPED_BODY_BYTES,
    MAX_TYPED_OPAQUE_FIELDS, MAX_TYPED_SUBRECORDS, NPC_ACBS_BYTES, NPC_AIDT_BYTES, NPC_DATA_BYTES,
    NPC_DNAM_BYTES, NPC_OBND_BYTES,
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
        b"NPC_".as_slice(),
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

fn inspect_npc(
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

fn sample_bytes<const N: usize>(seed: u8) -> [u8; N] {
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = seed.wrapping_add((i as u8).wrapping_mul(7));
    }
    out
}

fn valid_npc_body(edid: &[u8], seed: u8, extra_fulls: usize) -> Vec<u8> {
    let obnd = sample_bytes::<NPC_OBND_BYTES>(seed);
    let acbs = sample_bytes::<NPC_ACBS_BYTES>(seed.wrapping_add(1));
    let aidt = sample_bytes::<NPC_AIDT_BYTES>(seed.wrapping_add(2));
    let dnam = sample_bytes::<NPC_DNAM_BYTES>(seed.wrapping_add(3));
    let mut body = sub(b"EDID", edid);
    body.extend(sub(b"VMAD", &[0u8; 16]));
    body.extend(sub(b"OBND", &obnd));
    body.extend(sub(b"ACBS", &acbs));
    body.extend(sub(b"SNAM", &[1, 2, 3, 4, 0, 0, 0, 0]));
    body.extend(sub(b"RNAM", &[0x11, 0x22, 0x33, 0x44]));
    body.extend(sub(b"CNAM", &[0x55, 0x66, 0x77, 0x88]));
    for i in 0..extra_fulls {
        body.extend(sub(b"FULL", &(i as u32).to_le_bytes()));
    }
    body.extend(sub(b"AIDT", &aidt));
    body.extend(xxxx_sub(b"QNAM", &[0xAA; 12]));
    body.extend(sub(b"DATA", &[]));
    body.extend(sub(b"DNAM", &dnam));
    body.extend(sub(b"NAM4", &[0xBB; 4]));
    body
}

#[test]
fn npc_v131_compressed_uncompressed_and_opaque_truncation() {
    let body = valid_npc_body(b"WorkshopNPC\0", 1, 28);
    let compressed = compress_body(&body);
    assert!(compressed.len() < body.len());

    let out = inspect_npc(
        build_record(0x800, RECORD_FLAG_COMPRESSED, 131, &compressed),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(out.record_type, FOURCC_NPC);
    assert_eq!(out.internal_version, 131);
    assert!(out.is_compressed);
    assert_eq!(out.decoded_body_bytes, body.len() as u64);
    assert_eq!(out.total_subrecords, 6 + 6 + 28);
    assert_eq!(out.total_opaque_fields, 34);
    assert!(!out.opaque_fields_truncated);
    assert_eq!(out.opaque_fields.len(), 34);
    assert!(out
        .opaque_fields
        .iter()
        .any(|o| o.framing.tag == FourCc(*b"QNAM") && o.framing.extended_size));
    assert_eq!(
        out.opaque_fields
            .iter()
            .filter(|o| o.framing.tag == FourCc(*b"FULL"))
            .count(),
        28
    );
    let TypedRecordKind::NpcV131(fields) = out.fields else {
        panic!()
    };
    assert_eq!(fields.edid().raw_bytes(), b"WorkshopNPC\0");
    assert_eq!(fields.edid().framing.subrecord_index, 0);
    assert_eq!(
        fields.edid().framing.offset,
        TypedFieldOffset::DecodedBody(6)
    );
    assert_eq!(
        fields.obnd().raw_bytes(),
        &sample_bytes::<NPC_OBND_BYTES>(1)
    );
    assert_eq!(
        fields.acbs().raw_bytes(),
        &sample_bytes::<NPC_ACBS_BYTES>(2)
    );
    assert_eq!(
        fields.aidt().raw_bytes(),
        &sample_bytes::<NPC_AIDT_BYTES>(3)
    );
    assert_eq!(fields.data().raw_bytes(), &[0u8; NPC_DATA_BYTES]);
    assert!(fields.data().is_empty());
    assert_eq!(
        fields.dnam().raw_bytes(),
        &sample_bytes::<NPC_DNAM_BYTES>(4)
    );

    let plain = inspect_npc(
        build_record(0x801, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert!(!plain.is_compressed);
    let TypedRecordKind::NpcV131(pf) = plain.fields else {
        panic!()
    };
    assert_eq!(
        pf.edid().framing.offset,
        TypedFieldOffset::SourceFile(RECORD_HEADER_SIZE + 6)
    );
    assert_eq!(pf.obnd().raw_bytes(), fields.obnd().raw_bytes());
    assert_eq!(pf.dnam().raw_bytes(), fields.dnam().raw_bytes());

    let many_opaque = valid_npc_body(b"ManyOpaque\0", 5, 260);
    let many_out = inspect_npc(
        build_record(
            0x802,
            RECORD_FLAG_COMPRESSED,
            131,
            &compress_body(&many_opaque),
        ),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(many_out.total_opaque_fields, 266);
    assert_eq!(many_out.opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert!(many_out.opaque_fields_truncated);
}

#[test]
fn npc_rejects_versions_malformed_duplicates_widths_extended_missing_and_order() {
    let obnd = sample_bytes::<NPC_OBND_BYTES>(1);
    let acbs = sample_bytes::<NPC_ACBS_BYTES>(2);
    let aidt = sample_bytes::<NPC_AIDT_BYTES>(3);
    let dnam = sample_bytes::<NPC_DNAM_BYTES>(4);

    for ver in [0u16, 126, 128, 132, u16::MAX] {
        let err = inspect_npc(
            build_record(0x800, RECORD_FLAG_COMPRESSED, ver, &[0xFF, 0x00]),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_NPC,
                internal_version: ver,
                supported_version: 131,
                supported_versions: &[127, 129, 130, 131],
            }
        );
        assert!(err
            .detail
            .contains("typed_inspection_verified_only_for_npc_internal_versions_127_129_130_131"));
    }

    let bad_zlib = inspect_npc(
        build_record(
            0x801,
            RECORD_FLAG_COMPRESSED,
            131,
            &[10, 0, 0, 0, 0x78, 0x9C, 0xFF, 0xFF],
        ),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        bad_zlib.kind,
        TypedInspectErrorKind::DecodeFailed { .. }
    ));

    for (tag, payload) in [
        (FOURCC_EDID, b"Npc\0".as_slice()),
        (FOURCC_OBND, obnd.as_slice()),
        (FOURCC_ACBS, acbs.as_slice()),
        (FOURCC_AIDT, aidt.as_slice()),
        (FOURCC_DATA, [].as_slice()),
        (FOURCC_DNAM, dnam.as_slice()),
    ] {
        let first = sub(&tag.0, payload);
        let body = [first.clone(), first].concat();
        let err = inspect_npc(
            build_record(0x802, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::DuplicateField {
                tag,
                subrecord_index: 1,
                offset: sub(&tag.0, payload).len() as u64,
            }
        );
    }

    for (tag, bad_widths, expected) in [
        (FOURCC_OBND, [0usize, 11, 13].as_slice(), 12u64),
        (FOURCC_ACBS, [0, 19, 21].as_slice(), 20),
        (FOURCC_AIDT, [0, 23, 25].as_slice(), 24),
        (FOURCC_DATA, [1, 4].as_slice(), 0),
        (FOURCC_DNAM, [0, 7, 9].as_slice(), 8),
    ] {
        for &w in bad_widths {
            let body = [sub(b"EDID", b"W\0"), sub(&tag.0, &vec![0u8; w])].concat();
            let err = inspect_npc(
                build_record(0x803, 0, 131, &body),
                TypedInspectLimits::default(),
            )
            .unwrap_err();
            assert_eq!(
                err.kind,
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index: 1,
                    expected,
                    actual: w as u64,
                    offset: RECORD_HEADER_SIZE + sub(b"EDID", b"W\0").len() as u64 + 6,
                }
            );
        }
    }

    for (tag, payload) in [
        (FOURCC_EDID, b"Npc\0".as_slice()),
        (FOURCC_OBND, obnd.as_slice()),
        (FOURCC_ACBS, acbs.as_slice()),
        (FOURCC_AIDT, aidt.as_slice()),
        (FOURCC_DATA, [].as_slice()),
        (FOURCC_DNAM, dnam.as_slice()),
    ] {
        let body = xxxx_sub(&tag.0, payload);
        let err = inspect_npc(
            build_record(0x804, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedNpcLayout {
                tag,
                subrecord_index: Some(0),
                offset: Some(RECORD_HEADER_SIZE + 10),
                reason: "extended_size_not_supported",
            }
        );
        assert_eq!(
            err.detail,
            format!("NPC_ v131 does not support XXXX extended size on selected {tag} subrecord")
        );
    }

    let parts = [
        (FOURCC_EDID, sub(b"EDID", b"Npc\0")),
        (FOURCC_OBND, sub(b"OBND", &obnd)),
        (FOURCC_ACBS, sub(b"ACBS", &acbs)),
        (FOURCC_AIDT, sub(b"AIDT", &aidt)),
        (FOURCC_DATA, sub(b"DATA", &[])),
        (FOURCC_DNAM, sub(b"DNAM", &dnam)),
    ];
    for skip in 0..parts.len() {
        let mut body = Vec::new();
        for (i, (_, bytes)) in parts.iter().enumerate() {
            if i != skip {
                body.extend_from_slice(bytes);
            }
        }
        let err = inspect_npc(
            build_record(0x805, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedNpcLayout {
                tag: parts[skip].0,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            }
        );
    }

    let opaque_first = [
        sub(b"FULL", &[1; 4]),
        parts[0].1.clone(),
        parts[1].1.clone(),
        parts[2].1.clone(),
        parts[3].1.clone(),
        parts[4].1.clone(),
        parts[5].1.clone(),
    ]
    .concat();
    let err = inspect_npc(
        build_record(0x806, 0, 131, &opaque_first),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        err.kind,
        TypedInspectErrorKind::UnsupportedNpcLayout {
            tag,
            subrecord_index: Some(1),
            offset: Some(_),
            reason: "unexpected_subrecord_order",
        } if tag == FOURCC_EDID
    ));

    for swap in 0..5 {
        let mut reordered = parts.clone();
        reordered.swap(swap, swap + 1);
        let body: Vec<u8> = reordered
            .iter()
            .flat_map(|(_, b)| b.iter().copied())
            .collect();
        let err = inspect_npc(
            build_record(0x807, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err.kind,
            TypedInspectErrorKind::UnsupportedNpcLayout {
                tag,
                subrecord_index: Some(idx),
                offset: Some(_),
                reason: "unexpected_subrecord_order",
            } if tag == reordered[swap].0 && idx == swap
        ));
    }
}

#[test]
fn npc_budgets_remain_bounded() {
    let body = valid_npc_body(b"BudgetNpc\0", 9, 2);
    let out = inspect_npc(
        build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
        TypedInspectLimits::default(),
    )
    .unwrap();
    let TypedRecordKind::NpcV131(fields) = out.fields else {
        panic!()
    };
    let exact =
        fields.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();

    let mut exact_limits = TypedInspectLimits::default();
    exact_limits.max_result_bytes = exact;
    inspect_npc(
        build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
        exact_limits,
    )
    .unwrap();

    exact_limits.max_result_bytes = exact - 1;
    let err = inspect_npc(
        build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
        exact_limits,
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes: exact,
            budget_bytes: exact - 1,
        }
    );

    let mut edid_limits = TypedInspectLimits::default();
    edid_limits.max_edid_bytes = 9;
    let err = inspect_npc(build_record(0x810, 0, 131, &body), edid_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 10,
            budget_bytes: 9,
        }
    );

    let over_1m_plain = xxxx_sub(b"FULL", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(over_1m_plain.len() as u64, MAX_TYPED_BODY_BYTES + 1);
    let err = inspect_npc(
        build_record(0x811, 0, 131, &over_1m_plain),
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

    let over_1m_comp = compress_body(&over_1m_plain);
    assert!((over_1m_comp.len() as u64) < MAX_TYPED_BODY_BYTES);
    let err = inspect_npc(
        build_record(0x812, RECORD_FLAG_COMPRESSED, 131, &over_1m_comp),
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

    let mut too_many = valid_npc_body(b"Many\0", 1, 0);
    let need = MAX_TYPED_SUBRECORDS + 1 - 12;
    too_many.extend(sub(b"FULL", &[]).repeat(need));
    let err = inspect_npc(
        build_record(
            0x813,
            RECORD_FLAG_COMPRESSED,
            131,
            &compress_body(&too_many),
        ),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::SubrecordCountLimitExceeded {
            limit: MAX_TYPED_SUBRECORDS,
        }
    );
}

#[test]
fn npc_legacy_versions_127_129_130_allowlist_and_fail_closed() {
    assert_eq!(
        crate::supported_internal_versions(FOURCC_NPC),
        &[127, 129, 130, 131]
    );
    for ver in 0..=u16::MAX {
        let supported = matches!(ver, 127 | 129 | 130 | 131);
        assert_eq!(
            crate::unsupported_version_reason(FOURCC_NPC, ver).is_none(),
            supported
        );
    }

    let body = valid_npc_body(b"LegacyNpc\0", 11, 3);
    let comp = compress_body(&body);
    for ver in [127u16, 129, 130] {
        let out = inspect_npc(
            build_record(0x820, RECORD_FLAG_COMPRESSED, ver, &comp),
            TypedInspectLimits::default(),
        )
        .unwrap();
        assert_eq!(out.record_type, FOURCC_NPC);
        assert_eq!(out.internal_version, ver);
        assert!(out.is_compressed);
        let TypedRecordKind::NpcLegacy(fields) = out.fields else {
            panic!("expected NpcLegacy for v{ver}")
        };
        assert_eq!(fields.edid().raw_bytes(), b"LegacyNpc\0");
        assert_eq!(
            fields.obnd().raw_bytes(),
            &sample_bytes::<NPC_OBND_BYTES>(11)
        );
        assert_eq!(
            fields.acbs().raw_bytes(),
            &sample_bytes::<NPC_ACBS_BYTES>(12)
        );
        assert_eq!(
            fields.aidt().raw_bytes(),
            &sample_bytes::<NPC_AIDT_BYTES>(13)
        );
        assert!(fields.data().is_empty());
        assert_eq!(
            fields.dnam().raw_bytes(),
            &sample_bytes::<NPC_DNAM_BYTES>(14)
        );

        let plain = inspect_npc(
            build_record(0x821, 0, ver, &body),
            TypedInspectLimits::default(),
        )
        .unwrap();
        assert!(!plain.is_compressed);
        assert!(matches!(plain.fields, TypedRecordKind::NpcLegacy(_)));

        let bad_width = [sub(b"EDID", b"Bad\0"), sub(b"DNAM", &[0; 7])].concat();
        assert!(matches!(
            inspect_npc(
                build_record(0x822, RECORD_FLAG_COMPRESSED, ver, &compress_body(&bad_width)),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::WrongFieldWidth {
                tag,
                expected: 8,
                actual: 7,
                ..
            } if tag == FOURCC_DNAM
        ));

        let bad_dup = [sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat();
        assert!(matches!(
            inspect_npc(
                build_record(0x823, 0, ver, &bad_dup),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::DuplicateField { tag, .. } if tag == FOURCC_EDID
        ));

        let bad_ext = xxxx_sub(b"EDID", b"Ext\0");
        let ext_err = inspect_npc(
            build_record(0x824, 0, ver, &bad_ext),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            ext_err.kind,
            TypedInspectErrorKind::UnsupportedNpcLayout {
                reason: "extended_size_not_supported",
                ..
            }
        ));
        assert_eq!(
            ext_err.detail,
            format!("NPC_ v{ver} does not support XXXX extended size on selected EDID subrecord")
        );

        let bad_missing = [
            sub(b"EDID", b"M\0"),
            sub(b"OBND", &sample_bytes::<NPC_OBND_BYTES>(1)),
            sub(b"ACBS", &sample_bytes::<NPC_ACBS_BYTES>(2)),
            sub(b"AIDT", &sample_bytes::<NPC_AIDT_BYTES>(3)),
            sub(b"DATA", &[]),
        ]
        .concat();
        assert!(matches!(
            inspect_npc(
                build_record(0x825, 0, ver, &bad_missing),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedNpcLayout {
                tag,
                reason: "missing_required_field",
                ..
            } if tag == FOURCC_DNAM
        ));

        let bad_order = [
            sub(b"EDID", b"O\0"),
            sub(b"OBND", &sample_bytes::<NPC_OBND_BYTES>(1)),
            sub(b"AIDT", &sample_bytes::<NPC_AIDT_BYTES>(3)),
            sub(b"ACBS", &sample_bytes::<NPC_ACBS_BYTES>(2)),
            sub(b"DATA", &[]),
            sub(b"DNAM", &sample_bytes::<NPC_DNAM_BYTES>(4)),
        ]
        .concat();
        assert!(matches!(
            inspect_npc(
                build_record(0x826, 0, ver, &bad_order),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedNpcLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));

        let bad_zlib = inspect_npc(
            build_record(
                0x827,
                RECORD_FLAG_COMPRESSED,
                ver,
                &[10, 0, 0, 0, 0x78, 0x9C, 0xFF, 0xFF],
            ),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            bad_zlib.kind,
            TypedInspectErrorKind::DecodeFailed { .. }
        ));
    }
}
