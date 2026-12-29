use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_regression_tests::zlib_fixed_deflate_prefix_and_zeros;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, RECORD_FLAG_COMPRESSED};
use std::mem::size_of;

fn sample_bytes<const N: usize>(seed: u8) -> [u8; N] {
    std::array::from_fn(|i| seed.wrapping_add((i as u8).wrapping_mul(5)))
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        sub(b"XXXX", &(data.len() as u32).to_le_bytes()),
        tag.to_vec(),
        0u16.to_le_bytes().to_vec(),
        data.to_vec(),
    ]
    .concat()
}

pub(crate) fn zlib_deflate_payload(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 16);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01]);
    let (mut cur, mut nbits) = (0u8, 0u8);
    let mut put = |code: u16, width: u8, msb: bool, buf: &mut Vec<u8>| {
        for s in 0..width {
            let bit = if msb {
                (code >> (width - 1 - s)) & 1
            } else {
                (code >> s) & 1
            };
            cur |= (bit as u8) << nbits;
            nbits += 1;
            if nbits == 8 {
                buf.push(cur);
                cur = 0;
                nbits = 0;
            }
        }
    };
    let lit = |b: u8, put: &mut dyn FnMut(u16, u8, bool, &mut Vec<u8>), buf: &mut Vec<u8>| {
        if b <= 143 {
            put(48 + u16::from(b), 8, true, buf)
        } else {
            put(400 + u16::from(b - 144), 9, true, buf)
        }
    };
    put(0b011, 3, false, &mut out);
    let mut i = 0;
    while i < body.len() {
        let b = body[i];
        let mut run = 1;
        while i + run < body.len() && body[i + run] == b {
            run += 1;
        }
        lit(b, &mut put, &mut out);
        let mut rem = run - 1;
        while rem >= 258 {
            put(197, 8, true, &mut out);
            put(0, 5, true, &mut out);
            rem -= 258;
        }
        while rem >= 3 {
            let take = rem.min(10);
            put((take - 2) as u16, 7, true, &mut out);
            put(0, 5, true, &mut out);
            rem -= take;
        }
        for _ in 0..rem {
            lit(b, &mut put, &mut out);
        }
        i += run;
    }
    put(0, 7, true, &mut out);
    if nbits > 0 {
        out.push(cur);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in body {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    out
}

fn npc_body(edid: &[u8], seed: u8, extra_opaque: usize) -> Vec<u8> {
    let mut body = [
        sub(b"EDID", edid),
        sub(b"OBND", &sample_bytes::<NPC_OBND_BYTES>(seed)),
        sub(
            b"ACBS",
            &sample_bytes::<NPC_ACBS_BYTES>(seed.wrapping_add(1)),
        ),
        sub(b"SNAM", &[0u8; 8]),
        sub(b"RNAM", &[0u8; 4]),
        sub(
            b"AIDT",
            &sample_bytes::<NPC_AIDT_BYTES>(seed.wrapping_add(2)),
        ),
    ]
    .concat();
    for _ in 0..extra_opaque {
        body.extend(sub(b"FULL", &[0u8; 16]));
    }
    body.extend(sub(b"DATA", &[]));
    body.extend(sub(
        b"DNAM",
        &sample_bytes::<NPC_DNAM_BYTES>(seed.wrapping_add(3)),
    ));
    body.extend(sub(b"CNAM", &[0u8; 4]));
    body
}

#[test]
fn npc_same_key_compressed_override_diff_uncompressed_and_shared_budget() {
    let base_800 = npc_body(b"WorkshopNPC\0", 1, 8);
    let patch_800 = npc_body(b"WorkshopNPC", 2, 10);
    let (base_800_comp, patch_800_comp) = (
        zlib_deflate_payload(&base_800),
        zlib_deflate_payload(&patch_800),
    );
    assert!(base_800_comp.len() < base_800.len() && patch_800_comp.len() < patch_800.len());
    let (same_base, same_patch) = (
        npc_body(b"WorkshopTurretLaser\0", 5, 6),
        npc_body(b"WorkshopTurretLaser\0", 5, 9),
    );
    assert_ne!(same_base.len(), same_patch.len());
    let plain_802 = npc_body(b"PlainNpc\0", 7, 2);

    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [
                tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 3, &[]),
                group(
                    b"NPC_",
                    &[
                        record(b"NPC_", 0x800, RECORD_FLAG_COMPRESSED, &base_800_comp),
                        record(
                            b"NPC_",
                            0x801,
                            RECORD_FLAG_COMPRESSED,
                            &zlib_deflate_payload(&same_base),
                        ),
                        record(b"NPC_", 0x802, 0, &plain_802),
                    ],
                ),
            ]
            .concat(),
            false,
        ),
        PluginInput::from_memory(
            "Patch.esp",
            [
                tes4(0, 2, &[b"Base.esm\0"]),
                group(
                    b"NPC_",
                    &[
                        record(b"NPC_", 0x800, RECORD_FLAG_COMPRESSED, &patch_800_comp),
                        record(
                            b"NPC_",
                            0x801,
                            RECORD_FLAG_COMPRESSED,
                            &zlib_deflate_payload(&same_patch),
                        ),
                    ],
                ),
            ]
            .concat(),
            true,
        ),
    ]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x800)
        .unwrap();
    let winner = doc.inspect_typed_selection(&rev, &sel).unwrap();
    assert!(
        winner.read_only
            && winner.winner_internal_version == Some(131)
            && winner.winner_is_compressed == Some(true)
    );
    assert_eq!(
        winner.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    let TypedInspectionPayload::NpcV131 {
        decoded_body_bytes,
        fields,
        opaque_fields,
        total_opaque_fields,
        opaque_fields_truncated,
        ..
    } = winner.payload
    else {
        panic!()
    };
    assert_eq!(
        (
            decoded_body_bytes,
            total_opaque_fields,
            opaque_fields_truncated
        ),
        (patch_800.len() as u64, 13, false)
    );
    assert_eq!(fields.edid().raw_bytes(), b"WorkshopNPC");
    assert_eq!(
        fields.edid().framing.offset,
        TypedFieldOffset::DecodedBody(6)
    );
    assert_eq!(
        fields.obnd().raw_bytes(),
        &sample_bytes::<NPC_OBND_BYTES>(2)
    );
    assert_eq!(
        fields.acbs().raw_bytes(),
        &sample_bytes::<NPC_ACBS_BYTES>(3)
    );
    assert_eq!(
        fields.aidt().raw_bytes(),
        &sample_bytes::<NPC_AIDT_BYTES>(4)
    );
    assert!(fields.data().is_empty());
    assert_eq!(
        fields.dnam().raw_bytes(),
        &sample_bytes::<NPC_DNAM_BYTES>(5)
    );

    let base = doc
        .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
        .unwrap();
    assert!(
        base.version.provenance.plugin_localized
            && !base.version.provenance.is_winner
            && base.version.provenance.is_compressed
    );
    let TypedVersionPayload::NpcV131 {
        fields: base_fields,
        opaque_fields: base_opaque,
        ..
    } = &base.version.payload
    else {
        panic!()
    };
    let pair = [
        VersionSelector::Handle(base.version.provenance.handle),
        VersionSelector::Index(1),
    ];
    let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
    assert!(!cmp.full_record_equality_claimed);
    use TypedFieldDifference::*;
    let TypedVersionCompareOutcome::NpcV131 {
        fields: df,
        any_known_field_different: true,
        left_opaque_fields: 11,
        right_opaque_fields: 13,
        opaque_fields_compared: false,
    } = cmp.outcome
    else {
        panic!()
    };
    assert_eq!(
        df,
        NpcV131FieldDiffs {
            edid: DifferentValue,
            obnd: DifferentValue,
            acbs: DifferentValue,
            aidt: DifferentValue,
            data: Same,
            dnam: DifferentValue
        }
    );
    let exact = size_of::<TypedVersionComparison>()
        + base_fields.allocated_bytes()
        + fields.allocated_bytes()
        + (base_opaque.capacity() + opaque_fields.capacity()) * size_of::<TypedOpaqueField>();
    assert_eq!(cmp.result_bytes, exact);
    doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
        .unwrap();
    assert!(
        matches!(doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact - 1), Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact)
    );

    let sel_same = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let cmp_same = doc
        .compare_typed_versions(
            &rev,
            &sel_same,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(!cmp_same.full_record_equality_claimed);
    let TypedVersionCompareOutcome::NpcV131 {
        fields: sf,
        any_known_field_different: false,
        left_opaque_fields: 9,
        right_opaque_fields: 12,
        opaque_fields_compared: false,
    } = cmp_same.outcome
    else {
        panic!()
    };
    assert_eq!(
        sf,
        NpcV131FieldDiffs {
            edid: Same,
            obnd: Same,
            acbs: Same,
            aidt: Same,
            data: Same,
            dnam: Same
        }
    );
    let (
        TypedVersionPayload::NpcV131 {
            decoded_body_bytes: ld,
            ..
        },
        TypedVersionPayload::NpcV131 {
            decoded_body_bytes: rd,
            ..
        },
    ) = (&cmp_same.sides[0].payload, &cmp_same.sides[1].payload)
    else {
        panic!()
    };
    assert_ne!(ld, rd);

    let plain = doc.inspect_typed_by_key(&rev, "Base.esm", 0x802).unwrap();
    assert_eq!(plain.winner_is_compressed, Some(false));
    let TypedInspectionPayload::NpcV131 { fields: pf, .. } = plain.payload else {
        panic!()
    };
    assert!(matches!(
        pf.edid().framing.offset,
        TypedFieldOffset::SourceFile(_)
    ));
    assert!(!doc.is_dirty() && doc.current_selection().unwrap().is_none());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn npc_legacy_versions_malformed_incompatible_and_body_cap() {
    let (obnd, acbs, aidt, dnam) = (
        sample_bytes::<12>(1),
        sample_bytes::<20>(2),
        sample_bytes::<24>(3),
        sample_bytes::<8>(4),
    );
    let valid_comp = zlib_deflate_payload(&npc_body(b"NpcOk\0", 1, 2));
    let legacy_bad = zlib_deflate_payload(&sub(b"OBND", &[0; 3]));
    let over_1m_hdr = [
        sub(b"XXXX", &((MAX_TYPED_BODY_BYTES as u32) - 15).to_le_bytes()),
        b"FULL".to_vec(),
        0u16.to_le_bytes().to_vec(),
    ]
    .concat();
    let over_1m_comp =
        zlib_fixed_deflate_prefix_and_zeros(&over_1m_hdr, MAX_TYPED_BODY_BYTES as usize - 15);
    assert!((over_1m_comp.len() as u64) < MAX_TYPED_BODY_BYTES);
    let comp = |id: u32, body: &[u8]| {
        record(
            b"NPC_",
            id,
            RECORD_FLAG_COMPRESSED,
            &zlib_deflate_payload(body),
        )
    };

    let base_bytes = [
        tes4(FILE_FLAG_ESM, 14, &[]),
        group(
            b"NPC_",
            &[
                record_ver(b"NPC_", 0x800, RECORD_FLAG_COMPRESSED, 127, &legacy_bad),
                record_ver(b"NPC_", 0x801, RECORD_FLAG_COMPRESSED, 129, &legacy_bad),
                record_ver(b"NPC_", 0x802, RECORD_FLAG_COMPRESSED, 130, &legacy_bad),
                comp(0x803, b"EDI"),
                comp(
                    0x804,
                    &[sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat(),
                ),
                comp(
                    0x805,
                    &[sub(b"EDID", b"A\0"), sub(b"OBND", &[0; 11])].concat(),
                ),
                comp(0x806, &[sub(b"EDID", b"A\0"), sub(b"DATA", &[1])].concat()),
                comp(
                    0x807,
                    &[sub(b"EDID", b"A\0"), xxxx_sub(b"OBND", &obnd)].concat(),
                ),
                comp(
                    0x808,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"OBND", &obnd),
                        sub(b"ACBS", &acbs),
                        sub(b"AIDT", &aidt),
                        sub(b"DATA", &[]),
                    ]
                    .concat(),
                ),
                comp(
                    0x809,
                    &[
                        sub(b"EDID", b"A\0"),
                        sub(b"ACBS", &acbs),
                        sub(b"OBND", &obnd),
                        sub(b"AIDT", &aidt),
                        sub(b"DATA", &[]),
                        sub(b"DNAM", &dnam),
                    ]
                    .concat(),
                ),
                comp(
                    0x80A,
                    &[
                        sub(b"FULL", &[1; 4]),
                        sub(b"EDID", b"A\0"),
                        sub(b"OBND", &obnd),
                        sub(b"ACBS", &acbs),
                        sub(b"AIDT", &aidt),
                        sub(b"DATA", &[]),
                        sub(b"DNAM", &dnam),
                    ]
                    .concat(),
                ),
                record(b"NPC_", 0x80B, RECORD_FLAG_COMPRESSED, &over_1m_comp),
                record(b"NPC_", 0x80C, RECORD_FLAG_COMPRESSED, &valid_comp),
                comp(0x80D, &npc_body(b"Trunc\0", 3, 260)),
            ],
        ),
    ]
    .concat();
    let patch_bytes = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(
            b"NPC_",
            &[record(b"NPC_", 0x801, RECORD_FLAG_COMPRESSED, &valid_comp)],
        ),
        group(
            b"FACT",
            &[record(
                b"FACT",
                0x80C,
                0,
                &[sub(b"EDID", b"F\0"), sub(b"DATA", &[0; 4])].concat(),
            )],
        ),
    ]
    .concat();
    let mut doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base_bytes, false),
        PluginInput::from_memory("Patch.esp", patch_bytes, true),
    ]);
    let rev = doc.revision();

    for (id, ver) in [(0x800u32, 127u16), (0x802, 130)] {
        let info = doc.inspect_typed_by_key(&rev, "Base.esm", id).unwrap();
        assert!(
            matches!(info.payload, TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion { record_type, internal_version, supported_version: 131, .. }) if record_type.0 == *b"NPC_" && internal_version == ver)
        );
    }
    let sel_129 = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let v0 = doc
        .inspect_typed_version(&rev, &sel_129, VersionSelector::Index(0))
        .unwrap();
    assert!(
        matches!(v0.version.payload, TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion { record_type, internal_version: 129, supported_version: 131, .. }) if record_type.0 == *b"NPC_")
    );
    let cmp_129 = doc
        .compare_typed_versions(
            &rev,
            &sel_129,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(matches!(
        cmp_129.outcome,
        TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::SideUnavailable {
            left_available: false,
            right_available: true,
            ..
        })
    ));

    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "Base.esm", 0x803),
        Err(Error::MalformedRecord(TypedRecordError {
            kind: TypedRecordErrorKind::MalformedSubrecordFraming { .. },
            ..
        }))
    ));
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x804), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::DuplicateField { tag, subrecord_index: 1, .. }, .. })) if tag.0 == *b"EDID")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x805), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected: 12, actual: 11, .. }, .. })) if tag.0 == *b"OBND")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x806), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::WrongFieldWidth { tag, expected: 0, actual: 1, .. }, .. })) if tag.0 == *b"DATA")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x807), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedNpcLayout { tag, subrecord_index: Some(1), offset: Some(_), reason: "extended_size_not_supported" }, .. })) if tag.0 == *b"OBND")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x808), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedNpcLayout { tag, subrecord_index: None, offset: None, reason: "missing_required_field" }, .. })) if tag.0 == *b"DNAM")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x809), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedNpcLayout { tag, subrecord_index: Some(1), offset: Some(_), reason: "unexpected_subrecord_order" }, .. })) if tag.0 == *b"ACBS")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x80A), Err(Error::MalformedRecord(TypedRecordError { kind: TypedRecordErrorKind::UnsupportedNpcLayout { tag, subrecord_index: Some(1), offset: Some(_), reason: "unexpected_subrecord_order" }, .. })) if tag.0 == *b"EDID")
    );
    assert!(
        matches!(doc.inspect_typed_by_key(&rev, "Base.esm", 0x80B), Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes }) if requested_bytes as u64 == MAX_TYPED_BODY_BYTES + 1 && budget_bytes as u64 == MAX_TYPED_BODY_BYTES)
    );

    let cross_sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x80C)
        .unwrap();
    let cross_cmp = doc
        .compare_typed_versions(
            &rev,
            &cross_sel,
            [VersionSelector::Index(0), VersionSelector::Index(1)],
        )
        .unwrap();
    assert!(
        matches!(cross_cmp.outcome, TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::IncompatibleRecordTypes { left_type, right_type, .. }) if left_type.0 == *b"NPC_" && right_type.0 == *b"FACT")
    );

    let trunc = doc.inspect_typed_by_key(&rev, "Base.esm", 0x80D).unwrap();
    let TypedInspectionPayload::NpcV131 {
        opaque_fields,
        total_opaque_fields: 263,
        opaque_fields_truncated: true,
        ..
    } = trunc.payload
    else {
        panic!()
    };
    assert_eq!(opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);

    let handle = doc.find_form("Base.esm", 0x80C).unwrap();
    assert!(matches!(
        doc.set_fact_data(&rev, handle, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with 8 installed ESMs (Fallout4, 6 DLCs, SimSettlements)"]
fn installed_npc_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let names = [
        "Fallout4.esm",
        "DLCRobot.esm",
        "DLCworkshop01.esm",
        "DLCCoast.esm",
        "DLCworkshop02.esm",
        "DLCworkshop03.esm",
        "DLCNukaWorld.esm",
        "SimSettlements.esm",
    ];
    let plugins = names
        .into_iter()
        .map(|n| PluginInput::from_file(root.join(n), false).unwrap())
        .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let query = CatalogQuery {
        record_type: Some(FourCc(*b"NPC_")),
        ..Default::default()
    };
    let (mut cursor, mut v131_total, mut per_plugin) = (None, 0usize, [0usize; 8]);
    let (mut legacy, mut saw_24a381, mut saw_19a7f2, mut saw_legacy) =
        ([0usize; 4], false, false, [false; 3]);
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
            assert!(winner.read_only && winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            for idx in 0..row.version_count {
                let side = doc
                    .inspect_typed_version(&rev, &sel, VersionSelector::Index(idx))
                    .unwrap()
                    .version;
                let ver = side.provenance.internal_version;
                if ver == 131 {
                    assert!(
                        side.provenance.is_compressed
                            && (210..=2_481).contains(&side.provenance.payload_len)
                    );
                    let TypedVersionPayload::NpcV131 {
                        decoded_body_bytes,
                        total_subrecords,
                        fields,
                        opaque_fields,
                        ..
                    } = side.payload
                    else {
                        panic!("{row:?} idx={idx}")
                    };
                    assert!(
                        (285..=7_467).contains(&decoded_body_bytes)
                            && (16..=189).contains(&total_subrecords)
                    );
                    assert!(opaque_fields.len() <= MAX_TYPED_OPAQUE_FIELDS);
                    assert!(
                        fields.edid().framing.subrecord_index == 0
                            && !fields.edid().framing.extended_size
                    );
                    assert!(
                        (4..=63).contains(&fields.edid().raw_bytes().len())
                            && fields.edid().nul_terminated()
                            && !fields.edid().has_interior_nul()
                    );
                    let idxs = [
                        fields.edid().framing.subrecord_index,
                        fields.obnd().framing.subrecord_index,
                        fields.acbs().framing.subrecord_index,
                        fields.aidt().framing.subrecord_index,
                        fields.data().framing.subrecord_index,
                        fields.dnam().framing.subrecord_index,
                    ];
                    assert!(idxs.windows(2).all(|w| w[0] < w[1]));
                    assert_eq!(
                        (
                            fields.obnd().framing.data_len,
                            fields.acbs().framing.data_len,
                            fields.aidt().framing.data_len,
                            fields.data().framing.data_len,
                            fields.dnam().framing.data_len
                        ),
                        (12, 20, 24, 0, 8)
                    );
                    let p_idx = match side.provenance.plugin_name.as_str() {
                        "fallout4.esm" => 0,
                        "dlcrobot.esm" => 1,
                        "dlcworkshop01.esm" => 2,
                        "dlccoast.esm" => 3,
                        "dlcworkshop02.esm" => 4,
                        "dlcworkshop03.esm" => 5,
                        "dlcnukaworld.esm" => 6,
                        "simsettlements.esm" => 7,
                        other => panic!("unexpected plugin {other}"),
                    };
                    per_plugin[p_idx] += 1;
                    if row.namespace.as_str() == "fallout4.esm" && row.local_id == 0x0024_A381 {
                        assert_eq!(
                            (
                                fields.edid().text_utf8(),
                                decoded_body_bytes,
                                side.provenance.payload_len
                            ),
                            (Some("VRWorkshopShared_WorkshopNPC"), 1_009, 583)
                        );
                        saw_24a381 = true;
                    }
                    if side.provenance.is_winner {
                        let TypedInspectionPayload::NpcV131 { fields: wf, .. } = &winner.payload
                        else {
                            panic!("{row:?}")
                        };
                        assert_eq!(wf, &fields);
                    }
                    v131_total += 1;
                } else {
                    assert!(
                        matches!(side.payload, TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion { record_type, internal_version, supported_version: 131, .. }) if record_type.0 == *b"NPC_" && internal_version == ver)
                    );
                    if side.provenance.is_winner {
                        assert!(
                            matches!(winner.payload, TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion { record_type, internal_version, supported_version: 131, .. }) if record_type.0 == *b"NPC_" && internal_version == ver)
                        );
                    }
                    assert_eq!(side.provenance.plugin_name.as_str(), "fallout4.esm");
                    legacy[match ver {
                        127 => 0,
                        129 => 1,
                        130 => 2,
                        _ => 3,
                    }] += 1;
                    if row.namespace.as_str() == "fallout4.esm" {
                        if row.local_id == 0x0002_FB86 && ver == 127 {
                            saw_legacy[0] = true;
                        }
                        if row.local_id == 0x0023_9FB0 && ver == 129 {
                            saw_legacy[1] = true;
                        }
                        if row.local_id == 0x0024_0108 && ver == 130 {
                            saw_legacy[2] = true;
                        }
                    }
                }
            }
            if row.version_count > 1 {
                let cmp = doc
                    .compare_typed_versions(
                        &rev,
                        &sel,
                        [
                            VersionSelector::Index(0),
                            VersionSelector::Index(row.version_count - 1),
                        ],
                    )
                    .unwrap();
                assert!(
                    cmp.result_bytes <= MAX_RESULT_ALLOCATION_BYTES
                        && !cmp.full_record_equality_claimed
                );
                if row.namespace.as_str() == "fallout4.esm" && row.local_id == 0x0019_A7F2 {
                    assert_eq!(
                        (
                            cmp.sides[0].provenance.plugin_name.as_str(),
                            cmp.sides[1].provenance.plugin_name.as_str()
                        ),
                        ("fallout4.esm", "simsettlements.esm")
                    );
                    use TypedFieldDifference::Same;
                    let TypedVersionCompareOutcome::NpcV131 {
                        fields: df,
                        any_known_field_different: false,
                        opaque_fields_compared: false,
                        ..
                    } = cmp.outcome
                    else {
                        panic!()
                    };
                    assert_eq!(
                        df,
                        NpcV131FieldDiffs {
                            edid: Same,
                            obnd: Same,
                            acbs: Same,
                            aidt: Same,
                            data: Same,
                            dnam: Same
                        }
                    );
                    let (
                        TypedVersionPayload::NpcV131 {
                            decoded_body_bytes: 808,
                            fields: lf,
                            ..
                        },
                        TypedVersionPayload::NpcV131 {
                            decoded_body_bytes: 843,
                            ..
                        },
                    ) = (&cmp.sides[0].payload, &cmp.sides[1].payload)
                    else {
                        panic!()
                    };
                    assert_eq!(lf.edid().text_utf8(), Some("WorkshopTurretLaser"));
                    saw_19a7f2 = true;
                }
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(
        (v131_total, per_plugin, legacy),
        (
            3_547,
            [2_023, 235, 38, 378, 2, 10, 691, 170],
            [1, 929, 62, 0]
        )
    );
    assert!(saw_24a381 && saw_19a7f2 && saw_legacy == [true, true, true] && !doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}
