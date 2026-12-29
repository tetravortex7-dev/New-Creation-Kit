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
    TypedInspectLimits, TypedOpaqueField, TypedRecordKind, FOURCC_DATA, FOURCC_EDID, FOURCC_MISC,
    FOURCC_OBND, MAX_TYPED_BODY_BYTES, MAX_TYPED_OPAQUE_FIELDS, MAX_TYPED_SUBRECORDS,
    MISC_DATA_BYTES, MISC_OBND_BYTES, MISC_SUPPORTED_INTERNAL_VERSIONS,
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
        b"MISC".as_slice(),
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

fn inspect_misc(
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

fn valid_misc_body(edid: &[u8], seed: u8, extra_opaque: usize) -> Vec<u8> {
    let obnd = sample_bytes::<MISC_OBND_BYTES>(seed);
    let data = sample_bytes::<MISC_DATA_BYTES>(seed.wrapping_add(1));
    let mut body = sub(b"EDID", edid);
    body.extend(sub(b"VMAD", &[0u8; 16]));
    body.extend(sub(b"OBND", &obnd));
    body.extend(sub(b"FULL", &[1, 2, 3, 4]));
    body.extend(xxxx_sub(b"MODT", &[0xAA; 12]));
    for i in 0..extra_opaque {
        body.extend(sub(b"CVPA", &(i as u64).to_le_bytes()));
    }
    body.extend(sub(b"DATA", &data));
    body.extend(sub(b"KWDA", &[0xBB; 4]));
    body
}

#[test]
fn misc_v131_uncompressed_compressed_and_opaque_truncation() {
    let body = valid_misc_body(b"shipment_Copper_large\0", 1, 5);
    let plain = inspect_misc(
        build_record(0x800, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(plain.record_type, FOURCC_MISC);
    assert_eq!(plain.internal_version, 131);
    assert!(!plain.is_compressed);
    assert_eq!(plain.decoded_body_bytes, body.len() as u64);
    assert_eq!(plain.total_subrecords, 3 + 4 + 5);
    assert_eq!(plain.total_opaque_fields, 9);
    assert!(!plain.opaque_fields_truncated);
    assert_eq!(plain.opaque_fields.len(), 9);
    assert!(plain
        .opaque_fields
        .iter()
        .any(|o| o.framing.tag == FourCc(*b"MODT") && o.framing.extended_size));
    let TypedRecordKind::MiscV131(fields) = plain.fields else {
        panic!()
    };
    assert_eq!(fields.edid().raw_bytes(), b"shipment_Copper_large\0");
    assert_eq!(fields.edid().framing.subrecord_index, 0);
    assert_eq!(
        fields.edid().framing.offset,
        TypedFieldOffset::SourceFile(RECORD_HEADER_SIZE + 6)
    );
    assert_eq!(
        fields.obnd().raw_bytes(),
        &sample_bytes::<MISC_OBND_BYTES>(1)
    );
    assert_eq!(fields.obnd().len(), 12);
    assert!(!fields.obnd().is_empty());
    assert_eq!(
        fields.data().raw_bytes(),
        &sample_bytes::<MISC_DATA_BYTES>(2)
    );
    assert_eq!(fields.data().len(), 8);
    assert!(!fields.data().is_empty());

    let compressed = compress_body(&body);
    assert!(compressed.len() < body.len());
    let comp_out = inspect_misc(
        build_record(0x801, RECORD_FLAG_COMPRESSED, 131, &compressed),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert!(comp_out.is_compressed);
    let TypedRecordKind::MiscV131(cf) = comp_out.fields else {
        panic!()
    };
    assert_eq!(cf.edid().framing.offset, TypedFieldOffset::DecodedBody(6));
    assert_eq!(cf.obnd().raw_bytes(), fields.obnd().raw_bytes());
    assert_eq!(cf.data().raw_bytes(), fields.data().raw_bytes());

    let many_opaque = valid_misc_body(b"ManyOpaque\0", 5, 260);
    let many_out = inspect_misc(
        build_record(0x802, 0, 131, &many_opaque),
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(many_out.total_opaque_fields, 264);
    assert_eq!(many_out.opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert!(many_out.opaque_fields_truncated);
}

#[test]
fn misc_rejects_versions_malformed_duplicates_widths_extended_missing_and_order() {
    let obnd = sample_bytes::<MISC_OBND_BYTES>(1);
    let data = sample_bytes::<MISC_DATA_BYTES>(2);

    for ver in [0u16, 85, 87, 110, 113, 118, 121, 125, 132, u16::MAX] {
        let err = inspect_misc(
            build_record(0x800, 0, ver, &[0xFF, 0x00]),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_MISC,
                internal_version: ver,
                supported_version: 131,
                supported_versions: &MISC_SUPPORTED_INTERNAL_VERSIONS,
            }
        );
        assert!(err.detail.contains(
            "typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131"
        ));
    }

    let bad_zlib = inspect_misc(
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
        (FOURCC_EDID, b"Misc\0".as_slice()),
        (FOURCC_OBND, obnd.as_slice()),
        (FOURCC_DATA, data.as_slice()),
    ] {
        let first = sub(&tag.0, payload);
        let body = [first.clone(), first].concat();
        let err = inspect_misc(
            build_record(0x802, 0, 131, &body),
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
        (FOURCC_OBND, [0usize, 11, 13].as_slice(), 12u64),
        (FOURCC_DATA, [0, 4, 7, 9].as_slice(), 8),
    ] {
        for &w in bad_widths {
            let body = [sub(b"EDID", b"W\0"), sub(&tag.0, &vec![0u8; w])].concat();
            let err = inspect_misc(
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
        (FOURCC_EDID, b"Misc\0".as_slice()),
        (FOURCC_OBND, obnd.as_slice()),
        (FOURCC_DATA, data.as_slice()),
    ] {
        let body = xxxx_sub(&tag.0, payload);
        let err = inspect_misc(
            build_record(0x804, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedMiscLayout {
                tag,
                subrecord_index: Some(0),
                offset: Some(RECORD_HEADER_SIZE + 10),
                reason: "extended_size_not_supported",
            }
        );
        assert_eq!(
            err.detail,
            format!("MISC v131 does not support XXXX extended size on selected {tag} subrecord")
        );
    }

    let parts = [
        (FOURCC_EDID, sub(b"EDID", b"Misc\0")),
        (FOURCC_OBND, sub(b"OBND", &obnd)),
        (FOURCC_DATA, sub(b"DATA", &data)),
    ];
    for skip in 0..parts.len() {
        let mut body = Vec::new();
        for (i, (_, bytes)) in parts.iter().enumerate() {
            if i != skip {
                body.extend_from_slice(bytes);
            }
        }
        let err = inspect_misc(
            build_record(0x805, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedMiscLayout {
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
    ]
    .concat();
    let err = inspect_misc(
        build_record(0x806, 0, 131, &opaque_first),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        err.kind,
        TypedInspectErrorKind::UnsupportedMiscLayout {
            tag,
            subrecord_index: Some(1),
            offset: Some(_),
            reason: "unexpected_subrecord_order",
        } if tag == FOURCC_EDID
    ));

    for swap in 0..2 {
        let mut reordered = parts.clone();
        reordered.swap(swap, swap + 1);
        let body: Vec<u8> = reordered
            .iter()
            .flat_map(|(_, b)| b.iter().copied())
            .collect();
        let err = inspect_misc(
            build_record(0x807, 0, 131, &body),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err.kind,
            TypedInspectErrorKind::UnsupportedMiscLayout {
                tag,
                subrecord_index: Some(idx),
                offset: Some(_),
                reason: "unexpected_subrecord_order",
            } if tag == reordered[swap].0 && idx == swap
        ));
    }
}

#[test]
fn misc_budgets_remain_bounded() {
    let body = valid_misc_body(b"BudgetMisc\0", 9, 2);
    let out = inspect_misc(
        build_record(0x810, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    let TypedRecordKind::MiscV131(fields) = out.fields else {
        panic!()
    };
    let exact =
        fields.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();

    let mut exact_limits = TypedInspectLimits::default();
    exact_limits.max_result_bytes = exact;
    inspect_misc(build_record(0x810, 0, 131, &body), exact_limits).unwrap();

    exact_limits.max_result_bytes = exact - 1;
    let err = inspect_misc(build_record(0x810, 0, 131, &body), exact_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes: exact,
            budget_bytes: exact - 1,
        }
    );

    let mut edid_limits = TypedInspectLimits::default();
    edid_limits.max_edid_bytes = 10;
    let err = inspect_misc(build_record(0x810, 0, 131, &body), edid_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 11,
            budget_bytes: 10,
        }
    );

    let over_1m_plain = xxxx_sub(b"VMAD", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(over_1m_plain.len() as u64, MAX_TYPED_BODY_BYTES + 1);
    let err = inspect_misc(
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
    let err = inspect_misc(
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

    let mut too_many = valid_misc_body(b"Many\0", 1, 0);
    let need = MAX_TYPED_SUBRECORDS + 1 - 7;
    too_many.extend(sub(b"FULL", &[]).repeat(need));
    let err = inspect_misc(
        build_record(0x813, 0, 131, &too_many),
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
fn misc_legacy_versions_allowlist_and_fail_closed() {
    assert_eq!(
        crate::supported_internal_versions(FOURCC_MISC),
        &[86, 111, 112, 119, 120, 126, 127, 128, 129, 130, 131]
    );
    for ver in 0..=u16::MAX {
        let supported = matches!(ver, 86 | 111 | 112 | 119 | 120 | 126..=131);
        assert_eq!(
            crate::unsupported_version_reason(FOURCC_MISC, ver).is_none(),
            supported
        );
    }

    let body = valid_misc_body(b"LegacyMisc\0", 11, 3);
    let comp = compress_body(&body);
    for ver in [86u16, 111, 112, 119, 120, 126, 127, 128, 129, 130] {
        let out = inspect_misc(
            build_record(0x820, 0, ver, &body),
            TypedInspectLimits::default(),
        )
        .unwrap();
        assert_eq!(out.record_type, FOURCC_MISC);
        assert_eq!(out.internal_version, ver);
        assert!(!out.is_compressed);
        let TypedRecordKind::MiscLegacy(fields) = out.fields else {
            panic!("expected MiscLegacy for v{ver}")
        };
        assert_eq!(fields.edid().raw_bytes(), b"LegacyMisc\0");
        assert_eq!(
            fields.obnd().raw_bytes(),
            &sample_bytes::<MISC_OBND_BYTES>(11)
        );
        assert_eq!(
            fields.data().raw_bytes(),
            &sample_bytes::<MISC_DATA_BYTES>(12)
        );

        let comp_out = inspect_misc(
            build_record(0x821, RECORD_FLAG_COMPRESSED, ver, &comp),
            TypedInspectLimits::default(),
        )
        .unwrap();
        assert!(comp_out.is_compressed);
        assert!(matches!(comp_out.fields, TypedRecordKind::MiscLegacy(_)));

        let bad_width = [sub(b"EDID", b"Bad\0"), sub(b"DATA", &[0; 7])].concat();
        assert!(matches!(
            inspect_misc(
                build_record(0x822, 0, ver, &bad_width),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::WrongFieldWidth {
                tag,
                expected: 8,
                actual: 7,
                ..
            } if tag == FOURCC_DATA
        ));

        let bad_dup = [sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat();
        assert!(matches!(
            inspect_misc(
                build_record(0x823, 0, ver, &bad_dup),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::DuplicateField { tag, .. } if tag == FOURCC_EDID
        ));

        let bad_ext = xxxx_sub(b"EDID", b"Ext\0");
        let ext_err = inspect_misc(
            build_record(0x824, 0, ver, &bad_ext),
            TypedInspectLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            ext_err.kind,
            TypedInspectErrorKind::UnsupportedMiscLayout {
                reason: "extended_size_not_supported",
                ..
            }
        ));
        assert_eq!(
            ext_err.detail,
            format!("MISC v{ver} does not support XXXX extended size on selected EDID subrecord")
        );

        let bad_missing = [
            sub(b"EDID", b"M\0"),
            sub(b"OBND", &sample_bytes::<MISC_OBND_BYTES>(1)),
        ]
        .concat();
        assert!(matches!(
            inspect_misc(
                build_record(0x825, 0, ver, &bad_missing),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedMiscLayout {
                tag,
                reason: "missing_required_field",
                ..
            } if tag == FOURCC_DATA
        ));

        let bad_order = [
            sub(b"EDID", b"O\0"),
            sub(b"DATA", &sample_bytes::<MISC_DATA_BYTES>(2)),
            sub(b"OBND", &sample_bytes::<MISC_OBND_BYTES>(1)),
        ]
        .concat();
        assert!(matches!(
            inspect_misc(
                build_record(0x826, 0, ver, &bad_order),
                TypedInspectLimits::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedMiscLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));

        let bad_zlib = inspect_misc(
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

#[test]
fn misc_requires_one_final_edid_nul() {
    for ver in MISC_SUPPORTED_INTERNAL_VERSIONS {
        for edid in [b"".as_slice(), b"A", b"A\0B\0", b"A\0\0"] {
            let body = valid_misc_body(edid, 1, 0);
            let err = inspect_misc(
                build_record(0x810, 0, ver, &body),
                TypedInspectLimits::default(),
            )
            .unwrap_err();
            assert!(matches!(
                err.kind,
                TypedInspectErrorKind::UnsupportedMiscLayout {
                    tag: FOURCC_EDID,
                    subrecord_index: Some(0),
                    offset: Some(_),
                    reason: "invalid_edid_termination",
                }
            ));
        }
    }
}
