#[test]
fn empty_duplicate_self_invalid_index_and_state_preservation() {
    let img = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0, 0]);
    let mut d = open(inputs(FIRST, img.clone()));
    let r = d.revision();
    let flst = d.select_form(&r, C, 0x802).unwrap().handle();
    let z = handle(&d, Z, 0x800);
    let a = handle(&d, A, 0x800);
    let own = handle(&d, C, 0x800);
    let x = handle(&d, X, 0x800);
    let before = d.status();

    assert!(matches!(
        d.create_flst(&r, &[], CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::EmptyList))
    ));
    assert!(matches!(
        d.create_flst(&r, &[z, z], CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::DuplicateTarget))
    ));
    assert!(matches!(
        d.create_flst(&r, &[z, x], CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, z, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::DuplicateTarget))
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 3, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::InvalidIndex {
            index: 3,
            max: 2
        }))
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, flst, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, x, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.remove_flst_slot(&r, flst, 2, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::InvalidIndex {
            index: 2,
            max: 1
        }))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 2, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::InvalidIndex {
            index: 2,
            max: 1
        }))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, a, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::DuplicateTarget))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, flst, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, x, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.create_flst(&r, &[z], CancelControl::at_phase(Phase::Publish)),
        Err(Error::Cancelled {
            phase: Phase::Publish,
            ..
        })
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, own, CancelControl::at_phase(Phase::Publish)),
        Err(Error::Cancelled {
            phase: Phase::Publish,
            ..
        })
    ));
    assert!(matches!(
        d.remove_flst_slot(&r, flst, 0, CancelControl::at_phase(Phase::Publish)),
        Err(Error::Cancelled {
            phase: Phase::Publish,
            ..
        })
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, z, CancelControl::at_phase(Phase::Publish)),
        Err(Error::Cancelled {
            phase: Phase::Publish,
            ..
        })
    ));
    let lease = d.reserve_own_form(&r).unwrap();
    assert!(matches!(
        d.create_flst(&r, &[z], CancelControl::none()),
        Err(Error::OwnForm(OwnFormError::Reserved))
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Reserved))
    ));
    assert!(matches!(
        d.remove_flst_slot(&r, flst, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Reserved))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Reserved))
    ));
    d.cancel_own_form(lease).unwrap();
    assert_eq!(d.status(), before);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), flst);

    let one_slot = child_image(&[(OWN_FLST, &[ZID])], false, [0, 0]);
    let mut d1 = open(inputs(FIRST, one_slot));
    let r1 = d1.revision();
    let flst1 = handle(&d1, C, 0x802);
    let b1 = d1.status();
    assert!(matches!(
        d1.remove_flst_slot(&r1, flst1, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::EmptyList))
    ));
    assert!(matches!(
        d1.remove_flst_slot(&r1, flst1, 1, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::InvalidIndex {
            index: 1,
            max: 0
        }))
    ));
    assert_eq!(d1.status(), b1);

    let zero_slot = child_image(&[(OWN_FLST, &[])], false, [0, 0]);
    let mut d0 = open(inputs(FIRST, zero_slot));
    let r0 = d0.revision();
    let flst0 = handle(&d0, C, 0x802);
    let z0 = handle(&d0, Z, 0x800);
    assert!(matches!(
        d0.insert_flst_slot(&r0, flst0, 0, z0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::EmptyList))
    ));
    assert!(matches!(
        d0.remove_flst_slot(&r0, flst0, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::EmptyList))
    ));
    assert!(matches!(
        d0.set_flst_slot(&r0, flst0, 0, z0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::EmptyList))
    ));

    let dup_existing = child_image(&[(OWN_FLST, &[ZID, ZID])], false, [0, 0]);
    let mut dd = open(inputs(FIRST, dup_existing));
    let rd = dd.revision();
    let flstd = handle(&dd, C, 0x802);
    let zd = handle(&dd, Z, 0x800);
    let ad = handle(&dd, A, 0x800);
    assert!(matches!(
        dd.insert_flst_slot(&rd, flstd, 0, ad, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert!(matches!(
        dd.remove_flst_slot(&rd, flstd, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert!(matches!(
        dd.set_flst_slot(&rd, flstd, 0, zd, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
}

#[test]
fn stale_foreign_handles_deleted_ambiguous_light_and_master_targets() {
    let img = child_image(&[(OWN_FLST, &[ZID])], false, [0, 0]);
    let mut d = open(inputs(FIRST, img.clone()));
    let other = open(inputs(FIRST, img.clone()));
    let r = d.revision();
    let flst = handle(&d, C, 0x802);
    let a = handle(&d, A, 0x800);
    let foreign_flst = handle(&other, C, 0x802);
    let foreign_a = handle(&other, A, 0x800);
    let before = d.status();
    assert!(matches!(
        d.insert_flst_slot(&other.revision(), flst, 0, a, CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, foreign_flst, 0, a, CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, foreign_a, CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        d.create_flst(&r, &[foreign_a], CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        d.remove_flst_slot(&r, foreign_flst, 0, CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert_eq!(d.status(), before);

    for kind in 0..3 {
        let mut plugins = inputs(FIRST, img.clone());
        let mut a_bytes = master_glob(A);
        match kind {
            0 => a_bytes[74] = 0x20,
            1 => {
                a_bytes[34] = 4;
                a_bytes.extend(
                    b"GRUP\x30\0\0\0KYWD\0\0\0\0\0\0\0\0\0\0\0\0KYWD\0\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0",
                );
            }
            _ => a_bytes[9] = 2,
        }
        plugins[2] = PluginInput::from_memory(A, a_bytes, false);
        let mut doc = open(plugins);
        let rev = doc.revision();
        let target = handle(&doc, A, 0x800);
        let f = handle(&doc, C, 0x802);
        let prior = doc.status();
        assert!(matches!(
            doc.create_flst(&rev, &[target], CancelControl::none()),
            Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
        ));
        assert!(matches!(
            doc.insert_flst_slot(&rev, f, 0, target, CancelControl::none()),
            Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
        ));
        assert!(matches!(
            doc.set_flst_slot(&rev, f, 0, target, CancelControl::none()),
            Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
        ));
        assert_eq!(doc.status(), prior);
    }

    let mut master_with_flst = master_glob(Z);
    master_with_flst[34] = 4;
    master_with_flst[38] = 2;
    master_with_flst.extend_from_slice(&flst_group(&[(0x801, &[0x800])]));
    let mut plugins = inputs(FIRST, img);
    plugins[0] = PluginInput::from_memory(Z, master_with_flst, false);
    let mut doc = open(plugins);
    let rev = doc.revision();
    let master_flst = handle(&doc, Z, 0x801);
    let a_h = handle(&doc, A, 0x800);
    assert!(matches!(
        doc.insert_flst_slot(&rev, master_flst, 0, a_h, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::NotActiveOwnDefinition))
    ));
    assert!(matches!(
        doc.remove_flst_slot(&rev, master_flst, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::NotActiveOwnDefinition))
    ));
    assert!(matches!(
        doc.set_flst_slot(&rev, master_flst, 0, a_h, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::NotActiveOwnDefinition))
    ));

    let readonly = open(vec![PluginInput::from_memory(Z, master_glob(Z), false)]);
    let mut ro = readonly;
    let r = ro.revision();
    let z = handle(&ro, Z, 0x800);
    assert!(matches!(
        ro.create_flst(&r, &[z], CancelControl::none()),
        Err(Error::OwnForm(OwnFormError::UnsupportedPlugin))
    ));
    assert!(matches!(
        ro.insert_flst_slot(&r, z, 0, z, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedPlugin))
    ));
}

#[test]
fn unsupported_flags_layouts_edid_compression_and_unresolved_reload() {
    let base = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0, 0]);
    for (offset, value) in [
        (8, 0x80),
        (9, 0x02),
        (20, 130),
        (34, 7),
        (274, 0x01),
        (286, 130),
    ] {
        let mut bad = base.clone();
        bad[offset] = value;
        let mut d = open(inputs(FIRST, bad));
        let r = d.revision();
        let flst = handle(&d, C, 0x802);
        let own = handle(&d, C, 0x800);
        let before = d.status();
        assert!(
            d.insert_flst_slot(&r, flst, 0, own, CancelControl::none())
                .is_err(),
            "offset={offset}"
        );
        assert!(
            d.remove_flst_slot(&r, flst, 0, CancelControl::none())
                .is_err(),
            "offset={offset}"
        );
        assert_eq!(d.status(), before);
    }

    let mut with_edid = child_image(&[], false, [0, 0]);
    with_edid[34] = 6;
    with_edid[38] = 3;
    let mut rec = Vec::new();
    rec.extend_from_slice(b"FLST\x1a\0\0\0\0\0\0\0");
    rec.extend_from_slice(&OWN_FLST.to_le_bytes());
    rec.extend_from_slice(&[0, 0, 0, 0, 131, 0, 0, 0]);
    rec.extend_from_slice(b"EDID\x0a\0ListName1\0");
    rec.extend_from_slice(b"LNAM\x04\0");
    rec.extend_from_slice(&ZID.to_le_bytes());
    let g_size = (24 + rec.len()) as u32;
    with_edid.extend_from_slice(b"GRUP");
    with_edid.extend_from_slice(&g_size.to_le_bytes());
    with_edid.extend_from_slice(b"FLST");
    with_edid.extend_from_slice(&[0; 12]);
    with_edid.extend_from_slice(&rec);
    let mut d = open(inputs(FIRST, with_edid));
    let r = d.revision();
    let flst = handle(&d, C, 0x802);
    let own = handle(&d, C, 0x800);
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, own, 0, flst, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));

    let mut d = open(inputs(FIRST, base));
    let before = d.status();
    let unresolved = child_image(&[(OWN_FLST, &[0x0100_0999])], false, [0, 0]);
    assert!(matches!(
        d.reload(
            &d.revision(),
            OpenRequest::new(inputs(FIRST, unresolved)),
            CancelControl::none()
        ),
        Err(Error::OpenFailed {
            phase: Phase::Validate,
            ..
        })
    ));
    assert_eq!(d.status(), before);

    let mut raw_body = Vec::with_capacity(20);
    raw_body.extend_from_slice(b"LNAM\x04\0");
    raw_body.extend_from_slice(&ZID.to_le_bytes());
    raw_body.extend_from_slice(b"LNAM\x04\0");
    raw_body.extend_from_slice(&AID.to_le_bytes());
    let compressed_payload = zlib_stored_payload(&raw_body);
    let mut comp_rec = Vec::with_capacity(24 + compressed_payload.len());
    comp_rec.extend_from_slice(b"FLST");
    comp_rec.extend_from_slice(&(compressed_payload.len() as u32).to_le_bytes());
    comp_rec.extend_from_slice(&0x0004_0000u32.to_le_bytes());
    comp_rec.extend_from_slice(&OWN_FLST.to_le_bytes());
    comp_rec.extend_from_slice(&[0, 0, 0, 0, 131, 0, 0, 0]);
    comp_rec.extend_from_slice(&compressed_payload);
    let mut with_compressed = child_image(&[], false, [0, 0]);
    with_compressed[34..38].copy_from_slice(&6u32.to_le_bytes());
    with_compressed[38..42].copy_from_slice(&0x803u32.to_le_bytes());
    with_compressed.extend_from_slice(b"GRUP");
    with_compressed.extend_from_slice(&((24 + comp_rec.len()) as u32).to_le_bytes());
    with_compressed.extend_from_slice(b"FLST");
    with_compressed.extend_from_slice(&[0; 12]);
    with_compressed.extend_from_slice(&comp_rec);
    let mut d_comp = open(inputs(FIRST, with_compressed));
    let r_comp = d_comp.revision();
    let flst_comp = d_comp.select_form(&r_comp, C, 0x802).unwrap().handle();
    let own_comp = handle(&d_comp, C, 0x800);
    let z_comp = handle(&d_comp, Z, 0x800);
    assert_eq!(d_comp.projected_slots(flst_comp).unwrap().len(), 2);
    let before_comp = d_comp.status();
    assert!(matches!(
        d_comp.insert_flst_slot(&r_comp, flst_comp, 0, own_comp, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert!(matches!(
        d_comp.remove_flst_slot(&r_comp, flst_comp, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert!(matches!(
        d_comp.set_flst_slot(&r_comp, flst_comp, 0, own_comp, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert!(matches!(
        d_comp.set_flst_slot(&r_comp, flst_comp, 0, z_comp, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedLayout))
    ));
    assert_eq!(d_comp.status(), before_comp);
    assert_eq!(
        d_comp.current_selection().unwrap().unwrap().handle(),
        flst_comp
    );
}

fn zlib_stored_payload(raw: &[u8]) -> Vec<u8> {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in raw {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    let len = u16::try_from(raw.len()).unwrap();
    let mut out = Vec::with_capacity(4 + 2 + 1 + 4 + raw.len() + 4);
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01, 0x01]);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(raw);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn light_existing_flst_doc() -> Document {
    let img = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0, 0]);
    let mut plugins = inputs(FIRST, img);
    let mut a_bytes = master_glob(A);
    a_bytes[9] = 2;
    plugins[2] = PluginInput::from_memory(A, a_bytes, false);
    open(plugins)
}

#[test]
fn existing_light_master_target_refuses_insert_and_preserves_state() {
    let mut d = light_existing_flst_doc();
    let r = d.revision();
    let flst = d.select_form(&r, C, 0x802).unwrap().handle();
    let own = handle(&d, C, 0x800);
    let q = OutgoingQuery {
        page_size: 1,
        ..Default::default()
    };
    let cursor = d
        .outgoing_references(&r, OutgoingSource::Handle(flst), &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let before = d.status();
    assert!(matches!(
        d.insert_flst_slot(&r, flst, 0, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert_eq!(d.status(), before);
    assert!(!d.is_dirty());
    assert_eq!((d.undo_depth(), d.redo_depth()), (0, 0));
    d.check_revision(&r).unwrap();
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), flst);
    d.outgoing_references(&r, OutgoingSource::Handle(flst), &q, Some(&cursor))
        .unwrap();
}

#[test]
fn existing_light_master_target_refuses_remove_and_preserves_state() {
    let mut d = light_existing_flst_doc();
    let r = d.revision();
    let flst = d.select_form(&r, C, 0x802).unwrap().handle();
    let q = OutgoingQuery {
        page_size: 1,
        ..Default::default()
    };
    let cursor = d
        .outgoing_references(&r, OutgoingSource::Handle(flst), &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let before = d.status();
    assert!(matches!(
        d.remove_flst_slot(&r, flst, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.remove_flst_slot(&r, flst, 1, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert_eq!(d.status(), before);
    assert!(!d.is_dirty());
    assert_eq!((d.undo_depth(), d.redo_depth()), (0, 0));
    d.check_revision(&r).unwrap();
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), flst);
    d.outgoing_references(&r, OutgoingSource::Handle(flst), &q, Some(&cursor))
        .unwrap();
}

#[test]
fn existing_light_master_target_refuses_set_and_preserves_state() {
    let mut d = light_existing_flst_doc();
    let r = d.revision();
    let flst = d.select_form(&r, C, 0x802).unwrap().handle();
    let own = handle(&d, C, 0x800);
    let z = handle(&d, Z, 0x800);
    let q = OutgoingQuery {
        page_size: 1,
        ..Default::default()
    };
    let cursor = d
        .outgoing_references(&r, OutgoingSource::Handle(flst), &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let before = d.status();
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 0, z, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert!(matches!(
        d.set_flst_slot(&r, flst, 1, own, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::UnsupportedTarget))
    ));
    assert_eq!(d.status(), before);
    assert!(!d.is_dirty());
    assert_eq!((d.undo_depth(), d.redo_depth()), (0, 0));
    d.check_revision(&r).unwrap();
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), flst);
    d.outgoing_references(&r, OutgoingSource::Handle(flst), &q, Some(&cursor))
        .unwrap();
}
