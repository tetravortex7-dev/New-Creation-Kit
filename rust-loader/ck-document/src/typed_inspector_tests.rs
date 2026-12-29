use crate::catalog_tests::{group, record, sub, tes4};
use crate::{
    AmbiguityReason, CancelControl, CatalogQuery, Command, CommandOutput, Document, DocumentConfig,
    Error, FourCc, InspectorProjection, OpenRequest, PluginInput, ProvenEditorIdStatus,
    SemanticActionStatus, SemanticUnsupportedReason, SlotRange, TypedInspectionCoverage,
    TypedInspectionPayload, TypedInspectionUnavailable, WinnerOutcome, MAX_RESULT_ALLOCATION_BYTES,
};
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED};
use ck_store::{RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED};

pub(crate) fn record_ver(tag: &[u8; 4], id: u32, flags: u32, version: u16, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &version.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

pub(crate) fn open_doc(plugins: Vec<PluginInput>) -> Document {
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    doc
}

#[test]
fn glob_kywd_exact_values_override_winner_and_read_only_invariants() {
    let g_ref = record(
        b"GLOB",
        0x0024A3C7,
        0,
        &[
            sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
            sub(b"FLTV", &[0x00, 0x00, 0x00, 0x00]),
        ]
        .concat(),
    );
    let g_nan = record(
        b"GLOB",
        0x00000810,
        0,
        &[
            sub(b"EDID", b"BaseGlob\0"),
            sub(b"FLTV", &0x7FC0_1234u32.to_le_bytes()),
        ]
        .concat(),
    );
    let g_neg_zero = record(
        b"GLOB",
        0x00000811,
        0,
        &[
            sub(b"EDID", b"NegZero\0"),
            sub(b"FLTV", &0x8000_0000u32.to_le_bytes()),
        ]
        .concat(),
    );
    let k_ref = record(
        b"KYWD",
        0x0024A4C2,
        0,
        &[
            sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
            sub(b"CNAM", &[0xFF, 0xFF, 0xFF, 0x00]),
            sub(b"TNAM", &[0x00, 0x00, 0x00, 0x00]),
        ]
        .concat(),
    );
    let base = [
        tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 4, &[]),
        group(b"GLOB", &[g_ref, g_nan, g_neg_zero]),
        group(b"KYWD", &[k_ref]),
    ]
    .concat();

    let g_ovr = record(
        b"GLOB",
        0x00000810,
        0,
        &[
            sub(b"EDID", b"PatchGlob\0"),
            sub(b"FLTV", &2.5f32.to_bits().to_le_bytes()),
        ]
        .concat(),
    );
    let flst = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x0024A3C7u32.to_le_bytes()),
            sub(b"LNAM", &0x0024A4C2u32.to_le_bytes()),
        ]
        .concat(),
    );
    let patch = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(b"GLOB", &[g_ovr]),
        group(b"FLST", &[flst]),
    ]
    .concat();

    let mut doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ]);
    let rev0 = doc.revision();
    let flst_handle = doc.find_form("patch.esp", 0x00000801).unwrap();
    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0,
            form: flst_handle,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edited");
    };
    let CommandOutput::Edited { revision: rev2, .. } =
        doc.execute(Command::Undo { revision: rev1 }).unwrap()
    else {
        panic!("expected undo");
    };
    let status_before = doc.status();
    let cursor = doc
        .catalog_page(&rev2, &CatalogQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let sel_glob = doc.select_form(&rev2, "base.esm", 0x0024A3C7).unwrap();

    let g_info = doc.inspect_typed_selected(&rev2).unwrap();
    assert!(g_info.read_only);
    assert_eq!(
        g_info.coverage,
        TypedInspectionCoverage::PartialObservedFraming
    );
    assert_eq!(g_info.winner_source_plugin.as_deref(), Some("base.esm"));
    assert_eq!(g_info.winner_plugin_localized, Some(true));
    assert_eq!(g_info.winner_record_type, Some(FourCc(*b"GLOB")));
    assert_eq!(g_info.winner_internal_version, Some(131));
    assert!(g_info.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    let TypedInspectionPayload::GlobV131 {
        fields,
        opaque_fields,
        total_opaque_fields,
        ..
    } = g_info.payload
    else {
        panic!("expected GlobV131");
    };
    assert_eq!(total_opaque_fields, 0);
    assert!(opaque_fields.is_empty());
    let edid = fields.edid.unwrap();
    assert_eq!(edid.raw_bytes(), b"VRWorkshopShared_IsInstalled\0");
    assert_eq!(edid.text_utf8(), Some("VRWorkshopShared_IsInstalled"));
    assert!(edid.nul_terminated());
    assert!(!edid.has_interior_nul());
    let fltv = fields.fltv.unwrap();
    assert_eq!(fltv.raw_bits(), 0x0000_0000);
    assert_eq!(fltv.as_f32().to_bits(), 0x0000_0000);

    let k_info = doc
        .inspect_typed_by_key(&rev2, "base.esm", 0x0024A4C2)
        .unwrap();
    assert!(k_info.read_only);
    let TypedInspectionPayload::KywdV131 {
        fields: k_fields,
        total_opaque_fields: k_opaque,
        ..
    } = k_info.payload
    else {
        panic!("expected KywdV131");
    };
    assert_eq!(k_opaque, 0);
    assert_eq!(
        k_fields.edid.as_ref().unwrap().raw_bytes(),
        b"BypassDestroyedExplosionTest\0"
    );
    assert_eq!(k_fields.cnam.unwrap().raw_u32(), 0x00FF_FFFF);
    assert_eq!(k_fields.cnam.unwrap().raw_bytes(), [0xFF, 0xFF, 0xFF, 0x00]);
    assert_eq!(k_fields.tnam.unwrap().raw_u32(), 0x0000_0000);

    let ovr_info = doc
        .inspect_typed_by_key(&rev2, "base.esm", 0x00000810)
        .unwrap();
    assert_eq!(ovr_info.defining_plugin.as_deref(), Some("base.esm"));
    assert_eq!(ovr_info.winner_source_plugin.as_deref(), Some("patch.esp"));
    assert_eq!(ovr_info.winner_plugin_localized, Some(false));
    assert_eq!(ovr_info.total_versions, 2);
    let TypedInspectionPayload::GlobV131 { fields: ovr_f, .. } = ovr_info.payload else {
        panic!("expected GlobV131");
    };
    assert_eq!(ovr_f.edid.as_ref().unwrap().text_utf8(), Some("PatchGlob"));
    assert_eq!(ovr_f.fltv.unwrap().raw_bits(), 2.5f32.to_bits());

    let neg_info = doc
        .inspect_typed_by_key(&rev2, "base.esm", 0x00000811)
        .unwrap();
    let TypedInspectionPayload::GlobV131 { fields: neg_f, .. } = neg_info.payload else {
        panic!("expected GlobV131");
    };
    assert_eq!(neg_f.fltv.unwrap().raw_bits(), 0x8000_0000);

    let legacy = doc
        .inspect_selection(&rev2, &sel_glob, SlotRange::default())
        .unwrap();
    assert!(matches!(
        legacy.projection,
        InspectorProjection::NativeOnlyOpaque { .. }
    ));
    assert_eq!(
        legacy.editor_id,
        ProvenEditorIdStatus::UnavailableOpaqueRecord
    );
    assert_eq!(
        legacy.capabilities.replace_list_slot,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NativeOnlyOpaqueRecord)
    );

    assert_eq!(doc.status(), status_before);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        sel_glob.handle()
    );
    assert!(doc
        .catalog_page(&rev2, &CatalogQuery::new().with_page_size(1), Some(&cursor))
        .is_ok());
}

#[test]
fn missing_fields_and_localized_and_unknown_fields_remain_opaque() {
    let g_edid_only = record(b"GLOB", 0x00000801, 0, &sub(b"EDID", b"ABC\0"));
    let g_fltv_fnam = record(
        b"GLOB",
        0x00000802,
        0,
        &[
            sub(b"FNAM", b"f"),
            sub(b"FLTV", &1.0f32.to_bits().to_le_bytes()),
        ]
        .concat(),
    );
    let k_loc_full = record(
        b"KYWD",
        0x00000803,
        0,
        &[
            sub(b"EDID", b"WithFull\0"),
            sub(b"CNAM", &[1, 2, 3, 4]),
            sub(b"TNAM", &[5, 6, 7, 8]),
            sub(b"FULL", &[0x11, 0x22, 0x33, 0x44]),
            sub(b"DNAM", b"opaque_dnam\0"),
        ]
        .concat(),
    );
    let k_empty = record(b"KYWD", 0x00000804, 0, &[]);
    let loc_master = [
        tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 4, &[]),
        group(b"GLOB", &[g_edid_only, g_fltv_fnam]),
        group(b"KYWD", &[k_loc_full, k_empty]),
    ]
    .concat();

    let k_inline_full = record(
        b"KYWD",
        0x01000805,
        0,
        &[
            sub(b"EDID", &[0x80, 0xFF, 0x00]),
            sub(b"FULL", b"Display Name\0"),
        ]
        .concat(),
    );
    let g_weird_edid = record(b"GLOB", 0x01000806, 0, &sub(b"EDID", b"A\0B"));
    let nonloc_esp = [
        tes4(0, 2, &[b"Loc.esm\0"]),
        group(b"KYWD", &[k_inline_full]),
        group(b"GLOB", &[g_weird_edid]),
    ]
    .concat();

    let doc = open_doc(vec![
        PluginInput::from_memory("Loc.esm", loc_master, false),
        PluginInput::from_memory("NonLoc.esp", nonloc_esp, false),
    ]);
    let rev = doc.revision();

    let r1 = doc.inspect_typed_by_key(&rev, "loc.esm", 0x801).unwrap();
    let TypedInspectionPayload::GlobV131 { fields, .. } = r1.payload else {
        panic!();
    };
    assert_eq!(fields.edid.as_ref().unwrap().text_utf8(), Some("ABC"));
    assert!(fields.fltv.is_none());

    let r2 = doc.inspect_typed_by_key(&rev, "loc.esm", 0x802).unwrap();
    let TypedInspectionPayload::GlobV131 {
        fields,
        opaque_fields,
        ..
    } = r2.payload
    else {
        panic!();
    };
    assert!(fields.edid.is_none());
    assert_eq!(fields.fltv.unwrap().raw_bits(), 1.0f32.to_bits());
    assert_eq!(opaque_fields.len(), 1);
    assert_eq!(opaque_fields[0].framing.tag, FourCc(*b"FNAM"));

    let r3 = doc.inspect_typed_by_key(&rev, "loc.esm", 0x803).unwrap();
    let TypedInspectionPayload::KywdV131 {
        fields,
        opaque_fields,
        total_opaque_fields,
        ..
    } = r3.payload
    else {
        panic!();
    };
    assert_eq!(fields.cnam.unwrap().raw_u32(), 0x0403_0201);
    assert_eq!(fields.tnam.unwrap().raw_u32(), 0x0807_0605);
    assert_eq!(total_opaque_fields, 2);
    assert_eq!(opaque_fields[0].framing.tag, FourCc(*b"FULL"));
    assert_eq!(opaque_fields[0].framing.data_len, 4);
    assert_eq!(opaque_fields[1].framing.tag, FourCc(*b"DNAM"));

    let r4 = doc.inspect_typed_by_key(&rev, "loc.esm", 0x804).unwrap();
    let TypedInspectionPayload::KywdV131 {
        fields,
        opaque_fields,
        ..
    } = r4.payload
    else {
        panic!();
    };
    assert!(fields.edid.is_none() && fields.cnam.is_none() && fields.tnam.is_none());
    assert!(opaque_fields.is_empty());

    let r5 = doc.inspect_typed_by_key(&rev, "nonloc.esp", 0x805).unwrap();
    let TypedInspectionPayload::KywdV131 {
        fields,
        opaque_fields,
        ..
    } = r5.payload
    else {
        panic!();
    };
    let non_utf8 = fields.edid.unwrap();
    assert_eq!(non_utf8.raw_bytes(), &[0x80, 0xFF, 0x00]);
    assert!(!non_utf8.is_utf8_valid());
    assert!(non_utf8.text_utf8().is_none());
    assert_eq!(opaque_fields[0].framing.tag, FourCc(*b"FULL"));
    assert_eq!(opaque_fields[0].framing.data_len, 13);

    let r6 = doc.inspect_typed_by_key(&rev, "nonloc.esp", 0x806).unwrap();
    let TypedInspectionPayload::GlobV131 { fields, .. } = r6.payload else {
        panic!();
    };
    let weird = fields.edid.unwrap();
    assert!(!weird.nul_terminated());
    assert!(weird.has_interior_nul());
    assert_eq!(weird.raw_bytes(), b"A\0B");
}

#[test]
fn wrong_version_unsupported_type_inactive_and_stale_errors() {
    let g_v130 = record_ver(b"GLOB", 0x801, 0, 130, &sub(b"EDID", b"OldGlob\0"));
    let k_v132 = record_ver(b"KYWD", 0x802, 0, 132, &sub(b"EDID", b"NewKywd\0"));
    let k_del = record(b"KYWD", 0x803, 0, &sub(b"EDID", b"WillDelete\0"));
    let k_ign = record(b"KYWD", 0x804, RECORD_FLAG_IGNORED, &sub(b"EDID", b"Ign\0"));
    let k_conf = record(b"KYWD", 0x805, 0, &sub(b"EDID", b"Conf\0"));
    let flst = record(b"FLST", 0x806, 0, &[]);
    let base = [
        tes4(FILE_FLAG_ESM, 6, &[]),
        group(b"GLOB", &[g_v130]),
        group(b"KYWD", &[k_v132, k_del, k_ign, k_conf]),
        group(b"FLST", &[flst]),
    ]
    .concat();
    let patch = [
        tes4(0, 4, &[b"Base.esm\0"]),
        group(
            b"KYWD",
            &[
                record(b"KYWD", 0x803, RECORD_FLAG_DELETED, &[]),
                record(b"KYWD", 0x01000807, 0, &[]),
                record(b"KYWD", 0x01000807, 0, &[]),
            ],
        ),
        group(b"GLOB", &[record(b"GLOB", 0x805, 0, &[])]),
    ]
    .concat();

    let closed = Document::new(DocumentConfig::default());
    assert!(matches!(
        closed.inspect_typed_by_key(&closed.revision(), "base.esm", 0x801),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        closed.inspect_typed_selected(&closed.revision()),
        Err(Error::NoDocument)
    ));

    let mut doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", base.clone(), false),
        PluginInput::from_memory("Patch.esp", patch.clone(), false),
    ]);
    let rev = doc.revision();

    let r130 = doc.inspect_typed_by_key(&rev, "base.esm", 0x801).unwrap();
    assert_eq!(r130.coverage, TypedInspectionCoverage::Unavailable);
    assert!(matches!(
        r130.payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                internal_version: 130,
                supported_version: 131,
                ..
            }
        )
    ));

    let r132 = doc.inspect_typed_by_key(&rev, "base.esm", 0x802).unwrap();
    assert!(matches!(
        r132.payload,
        TypedInspectionPayload::Unavailable(
            TypedInspectionUnavailable::UnsupportedInternalVersion {
                internal_version: 132,
                supported_version: 131,
                ..
            }
        )
    ));

    let rflst = doc.inspect_typed_by_key(&rev, "base.esm", 0x806).unwrap();
    assert!(matches!(
        rflst.payload,
        TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedRecordType {
            reason: "typed_inspection_supports_only_glob_kywd_gmst_dobj_avif_and_fact_v131",
            record_type,
            ..
        }) if record_type == FourCc(*b"FLST")
    ));

    for (ns, id, check) in [
        (
            "base.esm",
            0x803,
            Box::new(|w: WinnerOutcome| matches!(w, WinnerOutcome::Deleted { .. }))
                as Box<dyn Fn(WinnerOutcome) -> bool>,
        ),
        (
            "base.esm",
            0x804,
            Box::new(|w: WinnerOutcome| matches!(w, WinnerOutcome::AllVersionsIgnored { .. })),
        ),
        (
            "base.esm",
            0x805,
            Box::new(|w: WinnerOutcome| {
                matches!(
                    w,
                    WinnerOutcome::Ambiguous {
                        reason: AmbiguityReason::ConflictingRecordTypes,
                        ..
                    }
                )
            }),
        ),
        (
            "patch.esp",
            0x807,
            Box::new(|w: WinnerOutcome| {
                matches!(
                    w,
                    WinnerOutcome::Ambiguous {
                        reason: AmbiguityReason::DuplicateInSamePlugin,
                        ..
                    }
                )
            }),
        ),
    ] {
        let info = doc.inspect_typed_by_key(&rev, ns, id).unwrap();
        assert_eq!(info.coverage, TypedInspectionCoverage::Unavailable);
        let TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive {
            winner,
            ..
        }) = info.payload
        else {
            panic!("expected Inactive for {ns}:{id:06X}");
        };
        assert!(check(winner));
    }

    assert!(matches!(
        doc.inspect_typed_selected(&rev),
        Err(Error::NoSelection)
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "", 0x801),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "base.esm", 0),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "base.esm", 0x0100_0000),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "base.esm", 0x9999),
        Err(Error::FormNotFound)
    ));

    let other = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, false),
    ]);
    let foreign_sel = other
        .resolve_selection_by_key(&other.revision(), "base.esm", 0x801)
        .unwrap();
    assert!(matches!(
        doc.inspect_typed_by_key(&other.revision(), "base.esm", 0x801),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.inspect_typed_form(&rev, foreign_sel.handle()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_typed_selection(&rev, &foreign_sel),
        Err(Error::StaleHandle)
    ));

    doc.close(false).unwrap();
    assert!(matches!(
        doc.inspect_typed_by_key(&rev, "base.esm", 0x801),
        Err(Error::NoDocument)
    ));
}
