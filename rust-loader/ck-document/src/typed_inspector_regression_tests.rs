use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::{
    CancelControl, Document, DocumentConfig, Error, FourCc, InspectorProjection, LoadProfile,
    OpenRequest, PluginInput, SlotRange, TypedFieldOffset, TypedInspectionCoverage,
    TypedInspectionPayload, TypedRecordErrorKind, MAX_TYPED_OPAQUE_FIELDS,
};
use ck_format::{FILE_FLAG_ESM, RECORD_FLAG_COMPRESSED};
use std::path::PathBuf;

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

pub(crate) fn zlib_stored_payload(body: &[u8]) -> Vec<u8> {
    assert!(body.len() <= u16::MAX as usize);
    let len = body.len() as u16;
    let nlen = !len;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in body {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let adler = ((b << 16) | a).to_be_bytes();
    let mut out = Vec::with_capacity(4 + 2 + 5 + body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01, 0x01]);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&nlen.to_le_bytes());
    out.extend_from_slice(body);
    out.extend_from_slice(&adler);
    out
}

#[test]
fn malformed_duplicates_wrong_widths_truncation_compressed_and_budgets() {
    let dup_edid = record(
        b"GLOB",
        0x801,
        0,
        &[sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat(),
    );
    let dup_fltv = record(
        b"GLOB",
        0x802,
        0,
        &[sub(b"FLTV", &[0; 4]), sub(b"FLTV", &[1, 0, 0, 0])].concat(),
    );
    let bad_fltv = record(b"GLOB", 0x803, 0, &sub(b"FLTV", &[0; 2]));
    let trunc_glob = record(b"GLOB", 0x804, 0, b"FLTV\x04\x00\x01\x02");
    let big_edid = record(b"GLOB", 0x805, 0, &xxxx_sub(b"EDID", &vec![b'X'; 65_537]));
    let compressed_ok_body = [
        sub(b"EDID", b"CompGlob\0"),
        sub(b"FLTV", &3.25f32.to_bits().to_le_bytes()),
    ]
    .concat();
    let comp_glob = record(
        b"GLOB",
        0x806,
        RECORD_FLAG_COMPRESSED,
        &zlib_stored_payload(&compressed_ok_body),
    );
    let comp_trunc = record(
        b"GLOB",
        0x807,
        RECORD_FLAG_COMPRESSED,
        &zlib_stored_payload(b"EDI"),
    );

    let dup_cnam = record(
        b"KYWD",
        0x810,
        0,
        &[sub(b"CNAM", &[0; 4]), sub(b"CNAM", &[0; 4])].concat(),
    );
    let dup_tnam = record(
        b"KYWD",
        0x811,
        0,
        &[sub(b"TNAM", &[0; 4]), sub(b"TNAM", &[0; 4])].concat(),
    );
    let bad_cnam = record(b"KYWD", 0x812, 0, &sub(b"CNAM", &[0; 3]));
    let bad_tnam = record(b"KYWD", 0x813, 0, &sub(b"TNAM", &[0; 8]));
    let many_opaque = record(b"KYWD", 0x814, 0, &sub(b"ZZZZ", &[]).repeat(260));

    let plugin = [
        tes4(FILE_FLAG_ESM, 12, &[]),
        group(
            b"GLOB",
            &[
                dup_edid, dup_fltv, bad_fltv, trunc_glob, big_edid, comp_glob, comp_trunc,
            ],
        ),
        group(
            b"KYWD",
            &[dup_cnam, dup_tnam, bad_cnam, bad_tnam, many_opaque],
        ),
    ]
    .concat();

    let doc = open_doc(vec![PluginInput::from_memory("Edge.esm", plugin, false)]);
    let rev = doc.revision();

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x801),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::DuplicateField { tag, .. } if tag == FourCc(*b"EDID"))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x802),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::DuplicateField { tag, .. } if tag == FourCc(*b"FLTV"))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x803),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::WrongFieldWidth { tag, expected: 4, actual: 2, .. } if tag == FourCc(*b"FLTV"))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x804),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::MalformedSubrecordFraming { .. })
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x805),
        Err(Error::ResultBudgetExceeded { .. })
    ));

    let comp = doc.inspect_typed_by_key(&rev, "edge.esm", 0x806).unwrap();
    assert_eq!(comp.winner_is_compressed, Some(true));
    let TypedInspectionPayload::GlobV131 { fields, .. } = comp.payload else {
        panic!("expected compressed GlobV131");
    };
    let edid = fields.edid.unwrap();
    assert_eq!(edid.text_utf8(), Some("CompGlob"));
    assert_eq!(edid.framing.offset, TypedFieldOffset::DecodedBody(6));
    let fltv = fields.fltv.unwrap();
    assert_eq!(fltv.raw_bits(), 3.25f32.to_bits());
    assert!(matches!(
        fltv.framing.offset,
        TypedFieldOffset::DecodedBody(_)
    ));

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x807),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::MalformedSubrecordFraming { .. })
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x810),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::DuplicateField { tag, .. } if tag == FourCc(*b"CNAM"))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x811),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::DuplicateField { tag, .. } if tag == FourCc(*b"TNAM"))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x812),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::WrongFieldWidth { tag, expected: 4, actual: 3, .. } if tag == FourCc(*b"CNAM"))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "edge.esm", 0x813),
        Err(Error::MalformedRecord(err))
            if matches!(err.kind, TypedRecordErrorKind::WrongFieldWidth { tag, expected: 4, actual: 8, .. } if tag == FourCc(*b"TNAM"))
    ));

    let capped = doc.inspect_typed_by_key(&rev, "edge.esm", 0x814).unwrap();
    let TypedInspectionPayload::KywdV131 {
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    } = capped.payload
    else {
        panic!("expected KywdV131");
    };
    assert_eq!(total_opaque_fields, 260);
    assert_eq!(opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    assert!(opaque_fields_truncated);

    let comp_handle = doc.find_form("edge.esm", 0x806).unwrap();
    assert!(matches!(
        doc.inspect_typed_form_with_budget(&rev, comp_handle, 64),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: 64,
            ..
        })
    ));
}

#[test]
#[ignore]
fn opt_in_installed_fallout4_esm_glob_and_kywd_read_only() {
    let path = std::env::var_os("NCK_FALLOUT4_ESM").map_or_else(
        || {
            PathBuf::from(
                r"C:\Program Files (x86)\Steam\steamapps\common\Fallout 4\Data\Fallout4.esm",
            )
        },
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "Fallout4.esm not found at {path:?}; set NCK_FALLOUT4_ESM to run opt-in master test"
    );

    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_file(path, false).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let status_before = doc.status();
    assert!(!status_before.is_dirty);
    assert_eq!(status_before.edit_sequence, 0);

    let glob = doc
        .inspect_typed_by_key(&rev, "fallout4.esm", 0x0024A3C7)
        .unwrap();
    assert!(glob.read_only);
    assert_eq!(
        glob.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    assert_eq!(glob.winner_record_type, Some(FourCc(*b"GLOB")));
    assert_eq!(glob.winner_internal_version, Some(131));
    assert_eq!(glob.winner_plugin_localized, Some(true));
    let TypedInspectionPayload::GlobV131 { fields: gf, .. } = glob.payload else {
        panic!("expected GlobV131 for fallout4.esm:0024A3C7");
    };
    let g_edid = gf.edid.expect("expected EDID on GLOB 0024A3C7");
    assert_eq!(g_edid.raw_bytes(), b"VRWorkshopShared_IsInstalled\0");
    assert_eq!(g_edid.text_utf8(), Some("VRWorkshopShared_IsInstalled"));
    assert!(g_edid.nul_terminated());
    assert!(!g_edid.has_interior_nul());
    let fltv = gf.fltv.expect("expected FLTV on GLOB 0024A3C7");
    assert_eq!(fltv.raw_bits(), 0x0000_0000);
    assert_eq!(fltv.raw_bytes(), [0x00, 0x00, 0x00, 0x00]);

    let kywd = doc
        .inspect_typed_by_key(&rev, "fallout4.esm", 0x0024A4C2)
        .unwrap();
    assert!(kywd.read_only);
    assert_eq!(
        kywd.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    assert_eq!(kywd.winner_record_type, Some(FourCc(*b"KYWD")));
    assert_eq!(kywd.winner_internal_version, Some(131));
    assert_eq!(kywd.winner_plugin_localized, Some(true));
    let TypedInspectionPayload::KywdV131 { fields: kf, .. } = kywd.payload else {
        panic!("expected KywdV131 for fallout4.esm:0024A4C2");
    };
    let k_edid = kf.edid.expect("expected EDID on KYWD 0024A4C2");
    assert_eq!(k_edid.raw_bytes(), b"BypassDestroyedExplosionTest\0");
    assert_eq!(k_edid.text_utf8(), Some("BypassDestroyedExplosionTest"));
    assert!(k_edid.nul_terminated());
    assert!(!k_edid.has_interior_nul());
    let cnam = kf.cnam.expect("expected CNAM on KYWD 0024A4C2");
    assert_eq!(cnam.raw_u32(), 0x00FF_FFFF);
    assert_eq!(cnam.raw_bytes(), [0xFF, 0xFF, 0xFF, 0x00]);
    let tnam = kf.tnam.expect("expected TNAM on KYWD 0024A4C2");
    assert_eq!(tnam.raw_u32(), 0x0000_0000);
    assert_eq!(tnam.raw_bytes(), [0x00, 0x00, 0x00, 0x00]);

    let legacy_glob = doc
        .inspect_form(&rev, glob.handle, SlotRange::default())
        .unwrap();
    assert!(matches!(
        legacy_glob.projection,
        InspectorProjection::NativeOnlyOpaque { .. }
    ));
    let legacy_kywd = doc
        .inspect_form(&rev, kywd.handle, SlotRange::default())
        .unwrap();
    assert!(matches!(
        legacy_kywd.projection,
        InspectorProjection::NativeOnlyOpaque { .. }
    ));

    assert_eq!(doc.status(), status_before);
}

#[test]
fn typed_remaining_budget_checks_edid_and_opaque_before_return() {
    use crate::{TypedFormInspector, TypedOpaqueField, MAX_TYPED_SUBRECORDS};
    use std::mem::size_of;
    let edid_only = record(b"GLOB", 0x801, 0, &sub(b"EDID", b"abcd\0"));
    let opaque_only = record(b"GLOB", 0x802, 0, &sub(b"ZZZZ", &[]));
    let combined = record(
        b"GLOB",
        0x803,
        0,
        &[sub(b"EDID", b"abcd\0"), sub(b"ZZZZ", &[])].concat(),
    );
    let body = sub(b"ZZZZ", &[]).repeat(MAX_TYPED_SUBRECORDS);
    let malformed_suffix = [body.clone(), b"BAD".to_vec()].concat();
    let raw_at_cap = record(b"GLOB", 0x804, 0, &body);
    let compressed_over_cap = record(
        b"GLOB",
        0x805,
        RECORD_FLAG_COMPRESSED,
        &zlib_stored_payload(&malformed_suffix),
    );
    let plugin = [
        tes4(FILE_FLAG_ESM, 5, &[]),
        group(
            b"GLOB",
            &[
                edid_only,
                opaque_only,
                combined,
                raw_at_cap,
                compressed_over_cap,
            ],
        ),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Budget.esm", plugin, false)]);
    let rev = doc.revision();
    let base = size_of::<TypedFormInspector>();
    let opaque = size_of::<TypedOpaqueField>();
    for (id, dynamic) in [(0x801, 5), (0x802, opaque), (0x803, 5 + opaque)] {
        let handle = doc.find_form("budget.esm", id).unwrap();
        assert!(
            matches!(doc.inspect_typed_form_with_budget(&rev, handle, base+dynamic-1),
            Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == base+dynamic && budget_bytes == base+dynamic-1)
        );
        let result = doc
            .inspect_typed_form_with_budget(&rev, handle, base + dynamic)
            .unwrap();
        assert_eq!(result.result_bytes, base + dynamic);
    }
    let exact = doc.inspect_typed_by_key(&rev, "budget.esm", 0x804).unwrap();
    assert!(matches!(exact.payload, TypedInspectionPayload::GlobV131 {
        total_subrecords, .. } if total_subrecords == MAX_TYPED_SUBRECORDS));
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "budget.esm", 0x805),
        Err(Error::MalformedRecord(err)) if matches!(err.kind,
          TypedRecordErrorKind::SubrecordCountLimitExceeded { limit } if limit == MAX_TYPED_SUBRECORDS))
    );
}

pub(crate) fn zlib_fixed_deflate_prefix_and_zeros(prefix: &[u8], zero_count: usize) -> Vec<u8> {
    let total_len = prefix.len() + zero_count;
    let mut out = Vec::with_capacity(64 + zero_count / 150);
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01]);
    let mut cur = 0u8;
    let mut nbits = 0u8;
    let mut push_bit = |bit: u8, buf: &mut Vec<u8>| {
        cur |= (bit & 1) << nbits;
        nbits += 1;
        if nbits == 8 {
            buf.push(cur);
            cur = 0;
            nbits = 0;
        }
    };
    let push_msb =
        |code: u16, width: u8, push: &mut dyn FnMut(u8, &mut Vec<u8>), buf: &mut Vec<u8>| {
            for shift in (0..width).rev() {
                push(((code >> shift) & 1) as u8, buf);
            }
        };
    let push_lit = |b: u8, push: &mut dyn FnMut(u8, &mut Vec<u8>), buf: &mut Vec<u8>| {
        if b <= 143 {
            push_msb(48 + u16::from(b), 8, push, buf);
        } else {
            push_msb(400 + u16::from(b - 144), 9, push, buf);
        }
    };
    push_bit(1, &mut out);
    push_bit(1, &mut out);
    push_bit(0, &mut out);
    for &b in prefix {
        push_lit(b, &mut push_bit, &mut out);
    }
    if zero_count > 0 {
        push_lit(0, &mut push_bit, &mut out);
        let mut rem = zero_count - 1;
        while rem >= 258 {
            push_msb(197, 8, &mut push_bit, &mut out);
            push_msb(0, 5, &mut push_bit, &mut out);
            rem -= 258;
        }
        for _ in 0..rem {
            push_lit(0, &mut push_bit, &mut out);
        }
    }
    push_msb(0, 7, &mut push_bit, &mut out);
    if nbits > 0 {
        out.push(cur);
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in prefix {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    for _ in 0..zero_count {
        s2 = (s2 + s1) % 65_521;
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}
