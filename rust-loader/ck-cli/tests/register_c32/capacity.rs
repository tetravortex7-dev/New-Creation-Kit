fn many_records_child(extra_kywds: u32, slots: &[u32]) -> Vec<u8> {
    let total_records = extra_kywds + 1;
    let num_records = total_records + 2;
    let next_form_id = 0x800 + total_records;
    let kywd_group_size = 24 + extra_kywds * 24;
    let flst_raw = 0x0200_0000 | (0x800 + extra_kywds);
    let flst_grp = flst_group(&[(flst_raw, slots)]);
    let mut b = Vec::with_capacity(98 + kywd_group_size as usize + flst_grp.len());
    b.extend_from_slice(b"TES4\x4a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f");
    b.extend_from_slice(&num_records.to_le_bytes());
    b.extend_from_slice(&next_form_id.to_le_bytes());
    b.extend_from_slice(
        b"MAST\x08\0Z32.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x08\0A32.esm\0DATA\x08\0\0\0\0\0\0\0\0\0",
    );
    b.extend_from_slice(b"GRUP");
    b.extend_from_slice(&kywd_group_size.to_le_bytes());
    b.extend_from_slice(b"KYWD");
    b.extend_from_slice(&[0; 12]);
    for i in 0..extra_kywds {
        b.extend_from_slice(b"KYWD\0\0\0\0\0\0\0\0");
        b.extend_from_slice(&(0x0200_0000 | (0x800 + i)).to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0, 131, 0, 0, 0]);
    }
    b.extend_from_slice(&flst_grp);
    b
}

#[test]
fn record_count_limit_65536_accepted_and_65537_refused_without_mutation() {
    let open_full = |child: Vec<u8>| {
        let mut d = Document::new(DocumentConfig::from_profile(LoadProfile::FullStandalone));
        d.open(
            OpenRequest::new(vec![
                PluginInput::from_memory(Z, master_glob(Z), false),
                PluginInput::from_memory(A, master_glob(A), false),
                PluginInput::from_memory(C, child, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
        d
    };

    let mut d_exact = open_full(many_records_child(65535, &[ZID, AID]));
    let flst_exact_local = 0x800 + 65535;
    let r = d_exact.revision();
    let flst = d_exact
        .select_form(&r, C, flst_exact_local)
        .unwrap()
        .handle();
    let own = handle(&d_exact, C, 0x800);
    let z = handle(&d_exact, Z, 0x800);
    let before = d_exact.status();
    assert!(matches!(
        d_exact.create_flst(&r, &[z], CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert_eq!(d_exact.status(), before);
    assert_eq!(d_exact.current_selection().unwrap().unwrap().handle(), flst);

    let set_res = d_exact
        .set_flst_slot(&r, flst, 1, own, CancelControl::none())
        .unwrap();
    assert!(set_res.changed);
    assert_eq!(set_res.slot_count, 2);
    d_exact.undo_steps(&d_exact.revision(), 1).unwrap();

    let r_ins = d_exact.revision();
    let ins_res = d_exact
        .insert_flst_slot(
            &r_ins,
            handle(&d_exact, C, flst_exact_local),
            2,
            handle(&d_exact, C, 0x800),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(ins_res.slot_count, 3);
    d_exact.undo_steps(&d_exact.revision(), 1).unwrap();

    let r_rm = d_exact.revision();
    let rm_res = d_exact
        .remove_flst_slot(
            &r_rm,
            handle(&d_exact, C, flst_exact_local),
            1,
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(rm_res.slot_count, 1);
    d_exact.undo_steps(&d_exact.revision(), 1).unwrap();

    let mut d_over = open_full(many_records_child(65536, &[ZID, AID]));
    let flst_over_local = 0x800 + 65536;
    let r_over = d_over.revision();
    let flst_over = d_over
        .select_form(&r_over, C, flst_over_local)
        .unwrap()
        .handle();
    let own_over = handle(&d_over, C, 0x800);
    let z_over = handle(&d_over, Z, 0x800);
    let q = OutgoingQuery {
        page_size: 1,
        ..Default::default()
    };
    let cursor = d_over
        .outgoing_references(&r_over, OutgoingSource::Handle(flst_over), &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let before_over = d_over.status();
    assert!(matches!(
        d_over.set_flst_slot(&r_over, flst_over, 1, own_over, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert!(matches!(
        d_over.remove_flst_slot(&r_over, flst_over, 0, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert!(matches!(
        d_over.insert_flst_slot(&r_over, flst_over, 0, own_over, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert!(matches!(
        d_over.create_flst(&r_over, &[z_over], CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert_eq!(d_over.status(), before_over);
    assert!(!d_over.is_dirty());
    assert_eq!((d_over.undo_depth(), d_over.redo_depth()), (0, 0));
    d_over.check_revision(&r_over).unwrap();
    assert_eq!(
        d_over.current_selection().unwrap().unwrap().handle(),
        flst_over
    );
    d_over
        .outgoing_references(
            &r_over,
            OutgoingSource::Handle(flst_over),
            &q,
            Some(&cursor),
        )
        .unwrap();
}

#[test]
fn capacity_256_slots_cursor_overflow_collision_budget_and_history_limits() {
    let mut master = Vec::new();
    master.extend_from_slice(
        b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f",
    );
    let count = 257u32;
    master.extend_from_slice(&(1 + count).to_le_bytes());
    master.extend_from_slice(&(0x800 + count).to_le_bytes());
    let mut recs = Vec::new();
    for i in 0..count {
        let edid = format!("G{i:03}");
        let mut r = Vec::new();
        r.extend_from_slice(b"GLOB\x15\0\0\0\0\0\0\0");
        r.extend_from_slice(&(0x800 + i).to_le_bytes());
        r.extend_from_slice(&[0, 0, 0, 0, 131, 0, 0, 0]);
        r.extend_from_slice(b"EDID\x05\0");
        r.extend_from_slice(edid.as_bytes());
        r.push(0);
        r.extend_from_slice(b"FLTV\x04\0\0\0\x80\x3f");
        recs.extend_from_slice(&r);
    }
    master.extend_from_slice(b"GRUP");
    master.extend_from_slice(&((24 + recs.len()) as u32).to_le_bytes());
    master.extend_from_slice(b"GLOB");
    master.extend_from_slice(&[0; 12]);
    master.extend_from_slice(&recs);

    let mut esp = Vec::new();
    esp.extend_from_slice(b"TES4\x30\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0MAST\x0a\0Big32.esm\0DATA\x08\0\0\0\0\0\0\0\0\0");
    let make_doc = |child: Vec<u8>, config: DocumentConfig| {
        let mut d = Document::new(config);
        d.open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Big32.esm", master.clone(), false),
                PluginInput::from_memory("Cap32.esp", child, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
        d
    };

    let mut d = make_doc(esp.clone(), Default::default());
    let all_handles: Vec<FormHandle> = (0..count)
        .map(|i| handle(&d, "Big32.esm", 0x800 + i))
        .collect();
    let r = d.revision();
    let before = d.status();
    assert!(matches!(
        d.create_flst(&r, &all_handles, CancelControl::none()),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert_eq!(d.status(), before);

    let created = d
        .create_flst(&r, &all_handles[..MAX_FLST_SLOTS], CancelControl::none())
        .unwrap();
    assert_eq!(created.slot_count, MAX_FLST_SLOTS);
    let sel = d
        .resolve_selection_by_handle(&d.revision(), created.form)
        .unwrap();
    let ProjectionValidation::CheckedLnam(rows) =
        d.validate_projection(&d.revision(), &sel).unwrap().current
    else {
        panic!();
    };
    assert_eq!(rows.len(), MAX_FLST_SLOTS);

    let mut esp_255 = esp.clone();
    esp_255[34..38].copy_from_slice(&2u32.to_le_bytes());
    esp_255[38..42].copy_from_slice(&0x801u32.to_le_bytes());
    let slots_255: Vec<u32> = (0..255u32).map(|i| 0x800 + i).collect();
    esp_255.extend_from_slice(&flst_group(&[(0x0100_0800, &slots_255)]));
    let mut d255 = make_doc(esp_255, Default::default());
    let r255 = d255.revision();
    let res256 = d255
        .insert_flst_slot(
            &r255,
            handle(&d255, "Cap32.esp", 0x800),
            255,
            handle(&d255, "Big32.esm", 0x800 + 255),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(res256.slot_count, MAX_FLST_SLOTS);

    let mut esp_256 = esp.clone();
    esp_256[34..38].copy_from_slice(&2u32.to_le_bytes());
    esp_256[38..42].copy_from_slice(&0x801u32.to_le_bytes());
    let slots_256: Vec<u32> = (0..256u32).map(|i| 0x800 + i).collect();
    esp_256.extend_from_slice(&flst_group(&[(0x0100_0800, &slots_256)]));
    let mut d256 = make_doc(esp_256, Default::default());
    let r256 = d256.revision();
    let before256 = d256.status();
    assert!(matches!(
        d256.insert_flst_slot(
            &r256,
            handle(&d256, "Cap32.esp", 0x800),
            0,
            handle(&d256, "Big32.esm", 0x800 + 256),
            CancelControl::none()
        ),
        Err(Error::FlstEdit(FlstEditError::Limit))
    ));
    assert_eq!(d256.status(), before256);

    let mut max_ok = esp.clone();
    max_ok[38..42].copy_from_slice(&0x00ff_fffeu32.to_le_bytes());
    let mut d_max_ok = make_doc(max_ok, Default::default());
    let res_ok = d_max_ok
        .create_flst(
            &d_max_ok.revision(),
            &[handle(&d_max_ok, "Big32.esm", 0x800)],
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(res_ok.raw_form_id, 0x01ff_fffe);

    let mut max_ovf = esp.clone();
    max_ovf[38..42].copy_from_slice(&0x00ff_ffffu32.to_le_bytes());
    let mut d_ovf = make_doc(max_ovf, Default::default());
    assert!(matches!(
        d_ovf.create_flst(
            &d_ovf.revision(),
            &[handle(&d_ovf, "Big32.esm", 0x800)],
            CancelControl::none()
        ),
        Err(Error::FlstEdit(FlstEditError::Exhausted))
    ));

    let mut stale_cursor = child_image(&[], false, [0, 0]);
    stale_cursor[38..42].copy_from_slice(&0x800u32.to_le_bytes());
    let mut d_col = open(inputs(FIRST, stale_cursor));
    assert!(matches!(
        d_col.create_flst(
            &d_col.revision(),
            &[handle(&d_col, Z, 0x800)],
            CancelControl::none()
        ),
        Err(Error::FlstEdit(FlstEditError::FormIdCollision))
    ));

    let seed = child_image(&[], false, [0, 0]);
    let expected = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0, 0]);
    let pins_total = (114 * 3 + seed.len()) as u64;
    let exact_budget = pins_total + expected.len() as u64;
    for budget in [exact_budget - 1, exact_budget] {
        let mut d_b = Document::new(DocumentConfig {
            source_budget: budget,
            ..Default::default()
        });
        d_b.open(
            OpenRequest::new(inputs(FIRST, seed.clone())),
            CancelControl::none(),
        )
        .unwrap();
        let res = d_b.create_flst(
            &d_b.revision(),
            &[handle(&d_b, Z, 0x800), handle(&d_b, A, 0x800)],
            CancelControl::none(),
        );
        if budget < exact_budget {
            assert!(matches!(res, Err(Error::SourceBudgetExceeded { .. })));
        } else {
            assert!(res.is_ok());
        }
    }

    let mut d_h0 = Document::new(DocumentConfig {
        history_limit: 0,
        ..Default::default()
    });
    d_h0.open(OpenRequest::new(inputs(FIRST, seed)), CancelControl::none())
        .unwrap();
    assert!(matches!(
        d_h0.create_flst(
            &d_h0.revision(),
            &[handle(&d_h0, Z, 0x800)],
            CancelControl::none()
        ),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
}

#[test]
fn direct_helper_rejects_wrong_source_identity_revision_and_budget() {
    let seed = child_image(&[], false, [0, 0]);
    let src_z = MemorySource::from_vec(master_glob(Z), SourceGeneration::new(1));
    let src_a = MemorySource::from_vec(master_glob(A), SourceGeneration::new(2));
    let src_c = MemorySource::from_vec(seed.clone(), SourceGeneration::new(3));
    let other_c = MemorySource::from_vec(seed, SourceGeneration::new(3));
    let plugins = [
        Plugin {
            name: Z.as_bytes(),
            revision: Some(SourceRevision(1)),
            active: false,
            source: &src_z,
        },
        Plugin {
            name: A.as_bytes(),
            revision: Some(SourceRevision(2)),
            active: false,
            source: &src_a,
        },
        Plugin {
            name: C.as_bytes(),
            revision: Some(SourceRevision(3)),
            active: true,
            source: &src_c,
        },
    ];
    let mut session = Session::new(1, 32 << 20);
    let view = session.load(&plugins).unwrap();
    let z = view
        .registry()
        .forms_in_encounter_order()
        .iter()
        .copied()
        .find(|&h| {
            let f = view.registry().form(h).unwrap();
            f.stable_key.namespace().raw_name() == Z && f.stable_key.local().raw() == 0x800
        })
        .unwrap();
    assert!(matches!(
        ck_edit::build_flst_create(
            &view,
            &[
                (&src_z, SourceRevision(1)),
                (&src_a, SourceRevision(2)),
                (&other_c, SourceRevision(3))
            ],
            &[z],
            1024
        ),
        Err(FlstEditError::SourceMismatch)
    ));
    assert!(matches!(
        ck_edit::build_flst_create(
            &view,
            &[
                (&src_z, SourceRevision(1)),
                (&src_a, SourceRevision(2)),
                (&src_c, SourceRevision(4))
            ],
            &[z],
            1024
        ),
        Err(FlstEditError::SourceMismatch)
    ));
    assert!(matches!(
        ck_edit::build_flst_create(
            &view,
            &[
                (&src_z, SourceRevision(1)),
                (&src_a, SourceRevision(2)),
                (&src_c, SourceRevision(3))
            ],
            &[z],
            299
        ),
        Err(FlstEditError::Budget {
            required: 300,
            limit: 299
        })
    ));
}
