use std::io::Write;
use std::mem::size_of;

use ck_format::{
    parse_record_header, ByteSpan, FourCc, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE,
};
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
        b"STAT".as_slice(),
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

fn inspect_stat(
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

fn valid_stat_body(edid: &[u8], seed: u8, extra: usize) -> Vec<u8> {
    [
        sub(b"EDID", edid),
        sub(b"VMAD", &[]).repeat(extra),
        sub(b"OBND", &[seed; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DNAM", &[seed; 16]),
    ]
    .concat()
}
fn inspect(body: &[u8]) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    inspect_stat(build_record(0x810, 0, 131, body), Default::default())
}
#[test]
fn stat_framing_and_opaque_truncation() {
    let body = valid_stat_body(b"X\0", 5, MAX_TYPED_OPAQUE_FIELDS + 1);
    for compressed in [false, true] {
        let out = if compressed {
            inspect_stat(
                build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
                Default::default(),
            )
        } else {
            inspect(&body)
        }
        .unwrap();
        assert_eq!(out.is_compressed, compressed);
        assert_eq!(out.total_opaque_fields, 257);
        assert!(out.opaque_fields_truncated);
        assert_eq!(out.opaque_fields.len(), 256);
        let TypedRecordKind::StatV131(fields) = out.fields else {
            panic!()
        };
        let space = |off| {
            if compressed {
                TypedFieldOffset::DecodedBody(off)
            } else {
                TypedFieldOffset::SourceFile(RECORD_HEADER_SIZE + off)
            }
        };
        assert_eq!(fields.edid().unwrap().framing.offset, space(6));
        let start = 8 + 257 * 6;
        assert_eq!(fields.obnd().framing.offset, space(start + 6));
        assert_eq!(fields.modl().unwrap().framing.offset, space(start + 24));
        assert_eq!(fields.modl().unwrap().raw_bytes(), b"\xff\0");
        assert_eq!(fields.dnam().framing.offset, space(start + 32));
    }
    let mut model = vec![0xff; u16::MAX as usize];
    *model.last_mut().unwrap() = 0;
    inspect(
        &[
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", &model),
            xxxx_sub(b"VMAD", &[0; 5]),
            sub(b"DNAM", &[0; 16]),
        ]
        .concat(),
    )
    .unwrap();
}
#[test]
fn stat_only_131_before_decode() {
    assert_eq!(
        supported_internal_versions(FOURCC_STAT),
        &STAT_SUPPORTED_INTERNAL_VERSIONS
    );
    assert_eq!(STAT_DNAM8_INTERNAL_VERSIONS.len(), 18);
    assert_eq!(STAT_DNAM16_LEGACY_INTERNAL_VERSIONS.len(), 14);
    assert_eq!(STAT_SUPPORTED_INTERNAL_VERSIONS.len(), 33);
    assert!(STAT_SUPPORTED_INTERNAL_VERSIONS
        .windows(2)
        .all(|w| w[0] < w[1]));
    for version in 0..=u16::MAX {
        let in_dnam8 = STAT_DNAM8_INTERNAL_VERSIONS.contains(&version);
        let in_dnam16 = STAT_DNAM16_LEGACY_INTERNAL_VERSIONS.contains(&version);
        assert!(!(in_dnam8 && in_dnam16));
        let expected_width = if in_dnam8 {
            Some(STAT_DNAM8_BYTES)
        } else if in_dnam16 || version == 131 {
            Some(STAT_DNAM_BYTES)
        } else {
            None
        };
        assert_eq!(stat_dnam_width(version), expected_width);
        assert_eq!(
            unsupported_version_reason(FOURCC_STAT, version).is_none(),
            expected_width.is_some()
        );
        assert_eq!(
            STAT_SUPPORTED_INTERNAL_VERSIONS.contains(&version),
            expected_width.is_some()
        );
    }
    for version in [
        0,
        24,
        26,
        33,
        36,
        40,
        42,
        56,
        58,
        61,
        62,
        64,
        70,
        72,
        75,
        77,
        83,
        85,
        86,
        88,
        89,
        91,
        97,
        101,
        104,
        107,
        110,
        112,
        117,
        121,
        123,
        132,
        u16::MAX,
    ] {
        let err = inspect_stat(
            build_record(0x810, RECORD_FLAG_COMPRESSED, version, b"bad"),
            Default::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_STAT,
                internal_version: version,
                supported_version: 131,
                supported_versions: &STAT_SUPPORTED_INTERNAL_VERSIONS,
            }
        );
        assert!(err.detail.contains("stat_internal_version_not_observed"));
    }
}
#[test]
fn stat_strict_layout() {
    let tags = [b"EDID", b"OBND", b"MODL", b"DNAM"];
    let data: [&[u8]; 4] = [b"E\0", &[0; 12], b"M\0", &[0; 16]];
    let parts = std::array::from_fn::<_, 4, _>(|i| sub(tags[i], data[i]));
    let error = |parts: &[Vec<u8>]| inspect(&parts.concat()).unwrap_err().kind;
    let layout = |parts: &[Vec<u8>], expected: &[u8; 4], why: &str| {
        assert!(
            matches!(error(parts),TypedInspectErrorKind::UnsupportedStatLayout{tag,reason,..} if tag==FourCc(*expected)&&reason==why)
        );
    };
    for i in 0..4 {
        let mut bad = parts.to_vec();
        bad.insert(i, parts[i].clone());
        assert!(
            matches!(error(&bad),TypedInspectErrorKind::DuplicateField{tag,subrecord_index,..} if tag==FourCc(*tags[i])&&subrecord_index==i+1)
        );
        let mut bad = parts.clone();
        bad[i] = xxxx_sub(tags[i], data[i]);
        layout(&bad, tags[i], "extended_size_not_supported");
        if i % 2 == 0 {
            for bytes in [b"".as_slice(), b"X", b"A\0B\0", b"A\0\0"] {
                bad[i] = sub(tags[i], bytes);
                layout(
                    &bad,
                    tags[i],
                    if i == 0 {
                        "invalid_edid_termination"
                    } else {
                        "invalid_modl_termination"
                    },
                );
            }
        } else {
            let n = data[i].len();
            for len in [0, n - 1, n + 1] {
                bad[i] = sub(tags[i], &vec![0; len]);
                assert!(
                    matches!(error(&bad),TypedInspectErrorKind::WrongFieldWidth{tag,expected,actual,..} if tag==FourCc(*tags[i])&&expected==n as u64&&actual==len as u64)
                );
            }
            let mut missing = parts.to_vec();
            missing.remove(i);
            layout(&missing, tags[i], "missing_required_field");
        }
    }
    for (i, j) in [(0, 1), (1, 2), (2, 3), (1, 3)] {
        let mut bad = parts.clone();
        bad.swap(i, j);
        assert!(matches!(
            error(&bad),
            TypedInspectErrorKind::UnsupportedStatLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
    }
    let mut bad = parts.to_vec();
    bad.insert(0, sub(b"VMAD", &[]));
    layout(&bad, b"EDID", "unexpected_subrecord_order");
    assert!(matches!(
        inspect(b"EDI").unwrap_err().kind,
        TypedInspectErrorKind::MalformedSubrecordFraming { .. }
    ));
}
#[test]
fn stat_budgets_remain_bounded() {
    let body = valid_stat_body(b"BudgetStat\0", 9, 2);
    let out = inspect_stat(
        build_record(0x810, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    let TypedRecordKind::StatV131(fields) = out.fields else {
        panic!()
    };
    let exact =
        fields.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();

    let mut exact_limits = TypedInspectLimits::default();
    exact_limits.max_result_bytes = exact;
    inspect_stat(build_record(0x810, 0, 131, &body), exact_limits).unwrap();

    exact_limits.max_result_bytes = exact - 1;
    let err = inspect_stat(build_record(0x810, 0, 131, &body), exact_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes: exact,
            budget_bytes: exact - 1,
        }
    );

    let mut edid_limits = TypedInspectLimits::default();
    edid_limits.max_edid_bytes = 10;
    let err = inspect_stat(build_record(0x810, 0, 131, &body), edid_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 11,
            budget_bytes: 10,
        }
    );

    let mut at_cap = body.clone();
    at_cap.extend(xxxx_sub(
        b"VMAD",
        &vec![0; MAX_TYPED_BODY_BYTES as usize - body.len() - 16],
    ));
    assert_eq!(
        inspect(&at_cap).unwrap().decoded_body_bytes,
        MAX_TYPED_BODY_BYTES
    );
    inspect_stat(
        build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&at_cap)),
        Default::default(),
    )
    .unwrap();
    let over_1m_plain = xxxx_sub(b"VMAD", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(over_1m_plain.len() as u64, MAX_TYPED_BODY_BYTES + 1);
    let err = inspect_stat(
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
    let err = inspect_stat(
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

    let mut too_many = valid_stat_body(b"Many\0", 1, 0);
    let need = MAX_TYPED_SUBRECORDS - 4;
    too_many.extend(sub(b"FULL", &[]).repeat(need));
    assert_eq!(
        inspect(&too_many).unwrap().total_subrecords,
        MAX_TYPED_SUBRECORDS
    );
    too_many.extend(sub(b"FULL", &[]));
    let err = inspect_stat(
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

fn legacy_stat_body(
    edid: Option<&[u8]>,
    model: Option<&[u8]>,
    dnam: &[u8],
    seed: u8,
    extra: usize,
) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some(id) = edid {
        out.extend(sub(b"EDID", id));
    }
    out.extend(sub(b"VMAD", &[]).repeat(extra));
    out.extend(sub(b"OBND", &[seed; 12]));
    if let Some(m) = model {
        out.extend(sub(b"MODL", m));
    }
    out.extend(sub(b"DNAM", dnam));
    out
}

#[test]
fn stat_legacy_versions_widths_and_strict_shape() {
    let dnam8 = [0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00];
    let dnam16 = [
        0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x80,
        0x3f,
    ];
    for &ver in &STAT_DNAM8_INTERNAL_VERSIONS {
        let with_modl = legacy_stat_body(Some(b"Leg8\0"), Some(b"M\0"), &dnam8, 3, 1);
        let out =
            inspect_stat(build_record(0x820, 0, ver, &with_modl), Default::default()).unwrap();
        assert_eq!(out.internal_version, ver);
        assert!(!out.is_compressed);
        let TypedRecordKind::StatLegacy(fields) = out.fields else {
            panic!("expected StatLegacy for v{ver}")
        };
        assert_eq!(fields.edid().raw_bytes(), b"Leg8\0");
        assert_eq!(fields.obnd().raw_bytes(), &[3; 12]);
        assert_eq!(fields.modl().unwrap().raw_bytes(), b"M\0");
        assert!(matches!(fields.dnam(), StatLegacyDnam::Bytes8(_)));
        assert_eq!(fields.dnam().len(), 8);
        assert_eq!(fields.dnam().raw_bytes(), &dnam8);

        let no_modl = legacy_stat_body(Some(b"\0"), None, &dnam8, 4, 0);
        let out_no_modl =
            inspect_stat(build_record(0x821, 0, ver, &no_modl), Default::default()).unwrap();
        let TypedRecordKind::StatLegacy(f_no_modl) = out_no_modl.fields else {
            panic!()
        };
        assert_eq!(f_no_modl.edid().raw_bytes(), b"\0");
        assert!(f_no_modl.modl().is_none());

        let comp = inspect_stat(
            build_record(
                0x822,
                RECORD_FLAG_COMPRESSED,
                ver,
                &compress_body(&with_modl),
            ),
            Default::default(),
        )
        .unwrap();
        assert!(comp.is_compressed);
        let TypedRecordKind::StatLegacy(fc) = comp.fields else {
            panic!()
        };
        assert_eq!(fc.edid().framing.offset, TypedFieldOffset::DecodedBody(6));
        assert!(matches!(
            fc.dnam().framing().offset,
            TypedFieldOffset::DecodedBody(_)
        ));

        let wrong16 = legacy_stat_body(Some(b"Leg8\0"), None, &dnam16, 1, 0);
        assert!(matches!(
            inspect_stat(build_record(0x823, 0, ver, &wrong16), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::WrongFieldWidth {
                tag: FOURCC_DNAM,
                expected: 8,
                actual: 16,
                ..
            }
        ));
        let no_edid = legacy_stat_body(None, None, &dnam8, 1, 0);
        let missing_err =
            inspect_stat(build_record(0x824, 0, ver, &no_edid), Default::default()).unwrap_err();
        assert!(matches!(
            missing_err.kind,
            TypedInspectErrorKind::UnsupportedStatLayout {
                tag: FOURCC_EDID,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            }
        ));
        assert!(missing_err.detail.contains(&format!("STAT v{ver}")));
    }

    for &ver in &STAT_DNAM16_LEGACY_INTERNAL_VERSIONS {
        let with_modl = legacy_stat_body(Some(b"Leg16\0"), Some(b"\xff\0"), &dnam16, 5, 1);
        let out =
            inspect_stat(build_record(0x830, 0, ver, &with_modl), Default::default()).unwrap();
        assert_eq!(out.internal_version, ver);
        let TypedRecordKind::StatLegacy(fields) = out.fields else {
            panic!("expected StatLegacy for v{ver}")
        };
        assert_eq!(fields.edid().raw_bytes(), b"Leg16\0");
        assert!(matches!(fields.dnam(), StatLegacyDnam::Bytes16(_)));
        assert_eq!(fields.dnam().len(), 16);
        assert_eq!(fields.dnam().raw_bytes(), &dnam16);

        let no_modl = legacy_stat_body(Some(b"NoModl\0"), None, &dnam16, 6, 0);
        let TypedRecordKind::StatLegacy(f_no_modl) =
            inspect_stat(build_record(0x831, 0, ver, &no_modl), Default::default())
                .unwrap()
                .fields
        else {
            panic!()
        };
        assert!(f_no_modl.modl().is_none());

        let comp = inspect_stat(
            build_record(
                0x832,
                RECORD_FLAG_COMPRESSED,
                ver,
                &compress_body(&with_modl),
            ),
            Default::default(),
        )
        .unwrap();
        assert!(comp.is_compressed);
        assert!(matches!(comp.fields, TypedRecordKind::StatLegacy(_)));

        let wrong8 = legacy_stat_body(Some(b"Leg16\0"), None, &dnam8, 1, 0);
        assert!(matches!(
            inspect_stat(build_record(0x833, 0, ver, &wrong8), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::WrongFieldWidth {
                tag: FOURCC_DNAM,
                expected: 16,
                actual: 8,
                ..
            }
        ));
        let no_edid = legacy_stat_body(None, None, &dnam16, 1, 0);
        assert!(matches!(
            inspect_stat(build_record(0x834, 0, ver, &no_edid), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::UnsupportedStatLayout {
                tag: FOURCC_EDID,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            }
        ));
    }

    for (ver, dnam) in [
        (25u16, dnam8.as_slice()),
        (99, dnam8.as_slice()),
        (106, dnam8.as_slice()),
        (108, dnam16.as_slice()),
        (109, dnam16.as_slice()),
        (130, dnam16.as_slice()),
    ] {
        let tags = [b"EDID", b"OBND", b"MODL", b"DNAM"];
        let data: [&[u8]; 4] = [b"E\0", &[0; 12], b"M\0", dnam];
        let parts = std::array::from_fn::<_, 4, _>(|i| sub(tags[i], data[i]));
        let run_err = |body: &[u8]| {
            inspect_stat(build_record(0x840, 0, ver, body), Default::default()).unwrap_err()
        };
        for i in 0..4 {
            let mut dup = parts.to_vec();
            dup.insert(i, parts[i].clone());
            assert!(matches!(
                run_err(&dup.concat()).kind,
                TypedInspectErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    ..
                } if tag == FourCc(*tags[i]) && subrecord_index == i + 1
            ));
            let mut ext = parts.clone();
            ext[i] = xxxx_sub(tags[i], data[i]);
            let ext_err = run_err(&ext.concat());
            assert!(matches!(
                ext_err.kind,
                TypedInspectErrorKind::UnsupportedStatLayout {
                    tag,
                    reason: "extended_size_not_supported",
                    ..
                } if tag == FourCc(*tags[i])
            ));
            assert!(ext_err.detail.starts_with(&format!("STAT v{ver} ")));
            if i % 2 == 0 {
                for bad_str in [b"".as_slice(), b"X", b"A\0B\0", b"A\0\0"] {
                    let mut bad = parts.clone();
                    bad[i] = sub(tags[i], bad_str);
                    let err = run_err(&bad.concat());
                    assert!(matches!(
                        err.kind,
                        TypedInspectErrorKind::UnsupportedStatLayout { tag, reason, .. }
                            if tag == FourCc(*tags[i])
                                && reason
                                    == if i == 0 {
                                        "invalid_edid_termination"
                                    } else {
                                        "invalid_modl_termination"
                                    }
                    ));
                    assert!(err.detail.starts_with(&format!("STAT v{ver} ")));
                }
            } else {
                let n = data[i].len();
                for len in [0, n - 1, n + 1] {
                    let mut bad = parts.clone();
                    bad[i] = sub(tags[i], &vec![0; len]);
                    assert!(matches!(
                        run_err(&bad.concat()).kind,
                        TypedInspectErrorKind::WrongFieldWidth {
                            tag,
                            expected,
                            actual,
                            ..
                        } if tag == FourCc(*tags[i])
                            && expected == n as u64
                            && actual == len as u64
                    ));
                }
            }
            if i != 2 {
                let mut missing = parts.to_vec();
                missing.remove(i);
                let err = run_err(&missing.concat());
                assert!(matches!(
                    err.kind,
                    TypedInspectErrorKind::UnsupportedStatLayout {
                        tag,
                        subrecord_index: None,
                        offset: None,
                        reason: "missing_required_field",
                    } if tag == FourCc(*tags[i])
                ));
                assert!(err.detail.contains(&format!("STAT v{ver}")));
            }
        }
        for (i, j) in [(0, 1), (1, 2), (2, 3), (1, 3)] {
            let mut swapped = parts.clone();
            swapped.swap(i, j);
            assert!(matches!(
                run_err(&swapped.concat()).kind,
                TypedInspectErrorKind::UnsupportedStatLayout {
                    reason: "unexpected_subrecord_order",
                    ..
                }
            ));
        }
        let mut lead_opaque = parts.to_vec();
        lead_opaque.insert(0, sub(b"VMAD", &[]));
        assert!(matches!(
            run_err(&lead_opaque.concat()).kind,
            TypedInspectErrorKind::UnsupportedStatLayout {
                tag: FOURCC_EDID,
                subrecord_index: Some(1),
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
        let mut ok_xxxx_opaque = parts.to_vec();
        ok_xxxx_opaque.insert(2, xxxx_sub(b"VMAD", &[0; 5]));
        let out = inspect_stat(
            build_record(0x841, 0, ver, &ok_xxxx_opaque.concat()),
            Default::default(),
        )
        .unwrap();
        assert_eq!(out.total_opaque_fields, 1);
        assert!(out.opaque_fields[0].framing.extended_size);
        assert!(matches!(
            run_err(b"EDI").kind,
            TypedInspectErrorKind::MalformedSubrecordFraming { .. }
        ));
        assert!(matches!(
            inspect_stat(
                build_record(0x842, RECORD_FLAG_COMPRESSED, ver, &[4, 0, 0, 0, 0xff]),
                Default::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::DecodeFailed { .. }
        ));
    }
}

#[test]
fn stat_legacy_budgets_and_opaque_truncation() {
    for (ver, dnam) in [(99u16, [0u8; 8].as_slice()), (108u16, [0u8; 16].as_slice())] {
        let body = legacy_stat_body(Some(b"BudgetLeg\0"), Some(b"Mod\0"), dnam, 7, 2);
        let out = inspect_stat(build_record(0x850, 0, ver, &body), Default::default()).unwrap();
        let TypedRecordKind::StatLegacy(fields) = out.fields else {
            panic!()
        };
        let exact =
            fields.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();
        let mut limits = TypedInspectLimits::default();
        limits.max_result_bytes = exact;
        inspect_stat(build_record(0x850, 0, ver, &body), limits).unwrap();
        limits.max_result_bytes = exact - 1;
        assert_eq!(
            inspect_stat(build_record(0x850, 0, ver, &body), limits)
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::ResultBudgetExceeded {
                requested_bytes: exact,
                budget_bytes: exact - 1,
            }
        );

        let mut edid_limits = TypedInspectLimits::default();
        edid_limits.max_edid_bytes = 9;
        assert_eq!(
            inspect_stat(build_record(0x850, 0, ver, &body), edid_limits)
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::EdidBudgetExceeded {
                requested_bytes: 10,
                budget_bytes: 9,
            }
        );

        let many = legacy_stat_body(
            Some(b"Many\0"),
            Some(b"M\0"),
            dnam,
            1,
            MAX_TYPED_OPAQUE_FIELDS + 1,
        );
        let many_out =
            inspect_stat(build_record(0x851, 0, ver, &many), Default::default()).unwrap();
        assert_eq!(many_out.total_opaque_fields, MAX_TYPED_OPAQUE_FIELDS + 1);
        assert_eq!(many_out.opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
        assert!(many_out.opaque_fields_truncated);

        let over_1m = xxxx_sub(b"VMAD", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
        assert_eq!(
            inspect_stat(build_record(0x852, 0, ver, &over_1m), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::BodyBudgetExceeded {
                requested_bytes: MAX_TYPED_BODY_BYTES + 1,
                budget_bytes: MAX_TYPED_BODY_BYTES,
            }
        );
        assert_eq!(
            inspect_stat(
                build_record(0x853, RECORD_FLAG_COMPRESSED, ver, &compress_body(&over_1m)),
                Default::default(),
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::BodyBudgetExceeded {
                requested_bytes: MAX_TYPED_BODY_BYTES + 1,
                budget_bytes: MAX_TYPED_BODY_BYTES,
            }
        );

        let mut too_many = legacy_stat_body(Some(b"Cap\0"), Some(b"M\0"), dnam, 1, 0);
        too_many.extend(sub(b"FULL", &[]).repeat(MAX_TYPED_SUBRECORDS - 4));
        assert_eq!(
            inspect_stat(build_record(0x854, 0, ver, &too_many), Default::default())
                .unwrap()
                .total_subrecords,
            MAX_TYPED_SUBRECORDS
        );
        too_many.extend(sub(b"FULL", &[]));
        assert_eq!(
            inspect_stat(build_record(0x854, 0, ver, &too_many), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::SubrecordCountLimitExceeded {
                limit: MAX_TYPED_SUBRECORDS,
            }
        );
    }
}
