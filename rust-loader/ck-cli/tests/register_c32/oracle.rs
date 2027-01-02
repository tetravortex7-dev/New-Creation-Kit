const Z: &str = "Z32.esm";
const A: &str = "A32.esm";
const X: &str = "X32.esm";
const C: &str = "NckC32.esp";
const FIRST: [&str; 4] = [Z, X, A, C];
const SECOND: [&str; 4] = [X, Z, A, C];
const ZID: u32 = 0x0000_0800;
const AID: u32 = 0x0100_0800;
const OWN_GLOB: u32 = 0x0200_0800;
const OWN_KYWD: u32 = 0x0200_0801;
const OWN_FLST: u32 = 0x0200_0802;
const OWN_FLST2: u32 = 0x0200_0803;

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c32-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn master_glob(name: &str) -> Vec<u8> {
    let mut b =
        b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0"
            .to_vec();
    b.extend(b"GRUP\x48\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x18\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x08\0");
    b.extend(match name {
        Z => b"NckC32Z\0FLTV\x04\0\0\0\x80\x3f",
        A => b"NckC32A\0FLTV\x04\0\0\0\0\x40",
        X => b"NckC32X\0FLTV\x04\0\0\0\x40\x40",
        _ => panic!(),
    });
    assert_eq!(b.len(), 114);
    b
}

fn flst_record(raw_id: u32, slots: &[u32]) -> Vec<u8> {
    let data_size = (slots.len() * 10) as u32;
    let mut r = Vec::with_capacity(24 + slots.len() * 10);
    r.extend_from_slice(b"FLST");
    r.extend_from_slice(&data_size.to_le_bytes());
    r.extend_from_slice(&0u32.to_le_bytes());
    r.extend_from_slice(&raw_id.to_le_bytes());
    r.extend_from_slice(&[0, 0, 0, 0, 131, 0, 0, 0]);
    for &raw in slots {
        r.extend_from_slice(b"LNAM\x04\0");
        r.extend_from_slice(&raw.to_le_bytes());
    }
    r
}

fn flst_group(lists: &[(u32, &[u32])]) -> Vec<u8> {
    let mut body = Vec::new();
    for &(id, slots) in lists {
        body.extend_from_slice(&flst_record(id, slots));
    }
    let size = (24 + body.len()) as u32;
    let mut g = Vec::with_capacity(size as usize);
    g.extend_from_slice(b"GRUP");
    g.extend_from_slice(&size.to_le_bytes());
    g.extend_from_slice(b"FLST");
    g.extend_from_slice(&[0; 12]);
    g.extend_from_slice(&body);
    g
}

fn child_image(lists: &[(u32, &[u32])], flst_before_kywd: bool, tes4_unknown: [u8; 2]) -> Vec<u8> {
    let groups = 2u32 + u32::from(!lists.is_empty());
    let records = 2u32 + lists.len() as u32;
    let num_records = groups + records;
    let next_form_id = 0x802 + lists.len() as u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"TES4\x4a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0");
    b.extend_from_slice(&tes4_unknown);
    b.extend_from_slice(b"HEDR\x0c\0\0\0\x80\x3f");
    b.extend_from_slice(&num_records.to_le_bytes());
    b.extend_from_slice(&next_form_id.to_le_bytes());
    b.extend_from_slice(
        b"MAST\x08\0Z32.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x08\0A32.esm\0DATA\x08\0\0\0\0\0\0\0\0\0",
    );
    b.extend_from_slice(b"GRUP\x48\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x18\0\0\0\0\0\0\0\0\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x08\0NckC32C\0FLTV\x04\0\0\0\x80\x40");
    let kywd = b"GRUP\x48\0\0\0KYWD\0\0\0\0\0\0\0\0\0\0\0\0KYWD\x18\0\0\0\0\0\0\0\x01\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x08\0NckC32K\0TNAM\x04\0\x01\0\0\0";
    if flst_before_kywd && !lists.is_empty() {
        b.extend_from_slice(&flst_group(lists));
        b.extend_from_slice(kywd);
    } else {
        b.extend_from_slice(kywd);
        if !lists.is_empty() {
            b.extend_from_slice(&flst_group(lists));
        }
    }
    b
}

fn inputs(order: [&str; 4], child: Vec<u8>) -> Vec<PluginInput> {
    order
        .into_iter()
        .map(|name| {
            let bytes = if name == C {
                child.clone()
            } else {
                master_glob(name)
            };
            PluginInput::from_memory(name, bytes, name == C)
        })
        .collect()
}

fn open(plugins: Vec<PluginInput>) -> Document {
    let mut d = Document::new(Default::default());
    d.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    d
}

fn handle(d: &Document, ns: &str, local: u32) -> FormHandle {
    d.resolve_selection_by_key(&d.revision(), ns, local)
        .unwrap()
        .handle()
}

fn check_projection(d: &mut Document, flst_local: u32, expected: &[(&str, u32, u32)]) {
    let rev = d.revision();
    let sel = d.resolve_selection_by_key(&rev, C, flst_local).unwrap();
    let form = sel.handle();
    let slots = d.projected_slots(form).unwrap();
    let expected_raw: Vec<u32> = expected.iter().map(|&(_, _, raw)| raw).collect();
    assert_eq!(
        slots.iter().map(|s| s.raw).collect::<Vec<_>>(),
        expected_raw
    );
    let val = d.validate_projection(&rev, &sel).unwrap();
    assert_eq!(val.loaded_scope, Scope::PartialFormList);
    let ProjectionValidation::CheckedLnam(rows) = val.current else {
        panic!("expected CheckedLnam, got {:?}", val.current);
    };
    assert_eq!(rows.len(), expected.len());
    for (row, &(ns, local, raw)) in rows.iter().zip(expected) {
        assert_eq!(row.current.raw, raw);
        assert_eq!(row.current.owner.as_str(), ns.to_ascii_lowercase());
        assert_eq!(row.current.local_id, local);
        assert!(row.current.physical.is_some());
    }
    let out = d
        .outgoing_references(
            &rev,
            OutgoingSource::Handle(form),
            &OutgoingQuery::default(),
            None,
        )
        .unwrap();
    assert_eq!(out.total_projected_slots, Some(expected.len()));
    assert_eq!(out.references.len(), expected.len());
    for (i, (r, &(ns, local, raw))) in out.references.iter().zip(expected).enumerate() {
        assert_eq!(r.slot_index, i);
        assert_eq!(r.target.raw, raw);
        assert_eq!(r.target.local_id, local);
        assert_eq!(r.target.namespace.as_str(), ns.to_ascii_lowercase());
        let incoming = d
            .incoming_references(&rev, handle(d, ns, local), &Default::default(), None)
            .unwrap();
        assert_eq!(
            incoming.coverage,
            IncomingReferenceCoverage::PartialPhysicalFlst
        );
        assert!(incoming
            .references
            .iter()
            .any(|inc| inc.source_handle == form
                && inc.slot_index == i
                && inc.effective_raw == raw));
    }
}

fn direct_bytes(
    order: [&str; 4],
    child: Vec<u8>,
    build: impl FnOnce(&ck_session::View, &[(&MemorySource, SourceRevision)]) -> Vec<u8>,
) -> Vec<u8> {
    let sources: Vec<(String, MemorySource, SourceRevision, bool)> = order
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let bytes = if name == C {
                child.clone()
            } else {
                master_glob(name)
            };
            (
                name.to_owned(),
                MemorySource::from_vec(bytes, SourceGeneration::new(i as u64 + 1)),
                SourceRevision(i as u64 + 1),
                name == C,
            )
        })
        .collect();
    let plugins: Vec<Plugin<'_>> = sources
        .iter()
        .map(|(name, source, rev, active)| Plugin {
            name: name.as_bytes(),
            revision: Some(*rev),
            active: *active,
            source,
        })
        .collect();
    let mut session = Session::new(1, 32 << 20);
    let view = session.load(&plugins).unwrap();
    let mut ordered_refs = Vec::new();
    for p in view.registry().plugins() {
        let (_, s, r, _) = sources
            .iter()
            .find(|(n, _, _, _)| n == p.key.raw_name())
            .unwrap();
        ordered_refs.push((s, *r));
    }
    build(&view, &ordered_refs)
}

#[test]
fn literal_byte_oracle_create_insert_remove_edit_undo_redo_and_reorder() {
    let unknown = [0x5a, 0xa5];
    for order in [FIRST, SECOND] {
        let seed = child_image(&[], false, unknown);
        assert_eq!(seed.len(), 242);
        let expected_created = child_image(&[(OWN_FLST, &[ZID, AID])], false, unknown);
        assert_eq!(expected_created.len(), 310);

        let built_create = direct_bytes(order, seed.clone(), |view, refs| {
            let reg = view.registry();
            let find = |ns: &str, local: u32| {
                reg.forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == ns
                            && f.stable_key.local().raw() == local
                    })
                    .unwrap()
            };
            let z = find(Z, 0x800);
            let a = find(A, 0x800);
            let built = ck_edit::build_flst_create(view, refs, &[z, a], 1024).unwrap();
            assert!(built.new_group);
            assert_eq!(built.raw_form_id, OWN_FLST);
            assert_eq!(built.published_form_id, 0x0300_0802);
            assert_eq!(built.raw_slots, vec![ZID, AID]);
            built.bytes.unwrap()
        });
        assert_eq!(built_create, expected_created);

        let mut d = open(inputs(order, seed.clone()));
        let r0 = d.revision();
        let z = handle(&d, Z, 0x800);
        let a = handle(&d, A, 0x800);
        let created = d.create_flst(&r0, &[z, a], CancelControl::none()).unwrap();
        assert!(created.changed);
        assert_eq!(
            (
                created.raw_form_id,
                created.published_form_id,
                created.slot_count
            ),
            (OWN_FLST, 0x0300_0802, 2)
        );
        assert_eq!(
            (
                d.revision().generation(),
                d.revision().edit_sequence(),
                d.undo_depth(),
                d.redo_depth(),
                d.status().change_count
            ),
            (2, 1, 1, 0, 1)
        );
        check_projection(&mut d, 0x802, &[(Z, 0x800, ZID), (A, 0x800, AID)]);
        for scope in [PendingScope::All, PendingScope::Flst, PendingScope::Glob] {
            let page = d
                .all_pending_changes(
                    &d.revision(),
                    &AllPendingChangesQuery {
                        scope,
                        ..Default::default()
                    },
                    None,
                )
                .unwrap();
            assert_eq!(page.total_changes, 1);
            if scope == PendingScope::Glob {
                assert!(page.changes.is_empty());
            } else {
                assert!(matches!(
                    page.changes.as_slice(),
                    [PendingChange::CreatedFlst {
                        source,
                        slot_count: 2
                    }] if source.handle() == created.form
                ));
            }
        }
        d.undo_steps(&d.revision(), 1).unwrap();
        assert!(!d.is_dirty());
        assert_eq!((d.undo_depth(), d.redo_depth()), (0, 1));
        assert!(d.find_form(C, 0x802).is_none());
        d.redo_steps(&d.revision(), 1).unwrap();
        assert!(d.is_dirty());
        assert_eq!((d.undo_depth(), d.redo_depth()), (1, 0));
        check_projection(&mut d, 0x802, &[(Z, 0x800, ZID), (A, 0x800, AID)]);

        let alt_order = if order == FIRST { SECOND } else { FIRST };
        let step1 = child_image(&[(OWN_FLST, &[ZID, AID])], true, unknown);

        let expected_end = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], true, unknown);
        let built_end = direct_bytes(alt_order, step1.clone(), |view, refs| {
            let reg = view.registry();
            let find = |ns: &str, local: u32| {
                reg.forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == ns
                            && f.stable_key.local().raw() == local
                    })
                    .unwrap()
            };
            ck_edit::build_flst_insert(view, refs, find(C, 0x802), 2, find(C, 0x800), 1024)
                .unwrap()
                .bytes
                .unwrap()
        });
        assert_eq!(built_end, expected_end);

        let expected_start = child_image(&[(OWN_FLST, &[OWN_KYWD, ZID, AID])], true, unknown);
        let built_start = direct_bytes(alt_order, step1.clone(), |view, refs| {
            let reg = view.registry();
            let find = |ns: &str, local: u32| {
                reg.forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == ns
                            && f.stable_key.local().raw() == local
                    })
                    .unwrap()
            };
            ck_edit::build_flst_insert(view, refs, find(C, 0x802), 0, find(C, 0x801), 1024)
                .unwrap()
                .bytes
                .unwrap()
        });
        assert_eq!(built_start, expected_start);

        let expected_mid = child_image(&[(OWN_FLST, &[ZID, OWN_GLOB, AID])], true, unknown);
        let built_mid = direct_bytes(alt_order, step1.clone(), |view, refs| {
            let reg = view.registry();
            let find = |ns: &str, local: u32| {
                reg.forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == ns
                            && f.stable_key.local().raw() == local
                    })
                    .unwrap()
            };
            ck_edit::build_flst_insert(view, refs, find(C, 0x802), 1, find(C, 0x800), 1024)
                .unwrap()
                .bytes
                .unwrap()
        });
        assert_eq!(built_mid, expected_mid);

        let mut d_ins = open(inputs(alt_order, step1.clone()));
        let r = d_ins.revision();
        let res = d_ins
            .insert_flst_slot(
                &r,
                handle(&d_ins, C, 0x802),
                1,
                handle(&d_ins, C, 0x800),
                CancelControl::none(),
            )
            .unwrap();
        assert!(res.changed);
        assert_eq!(res.slot_count, 3);
        check_projection(
            &mut d_ins,
            0x802,
            &[(Z, 0x800, ZID), (C, 0x800, OWN_GLOB), (A, 0x800, AID)],
        );
        let page = d_ins
            .all_pending_changes(
                &d_ins.revision(),
                &AllPendingChangesQuery {
                    scope: PendingScope::Flst,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert!(matches!(
            page.changes.as_slice(),
            [PendingChange::FlstStructure {
                source,
                slot_count: 3
            }] if source.handle() == res.form
        ));
        d_ins.undo_steps(&d_ins.revision(), 1).unwrap();
        check_projection(&mut d_ins, 0x802, &[(Z, 0x800, ZID), (A, 0x800, AID)]);
        d_ins.redo_steps(&d_ins.revision(), 1).unwrap();
        check_projection(
            &mut d_ins,
            0x802,
            &[(Z, 0x800, ZID), (C, 0x800, OWN_GLOB), (A, 0x800, AID)],
        );

        let three = child_image(&[(OWN_FLST, &[ZID, OWN_GLOB, AID])], true, unknown);
        for (idx, expect) in [
            (0, vec![OWN_GLOB, AID]),
            (1, vec![ZID, AID]),
            (2, vec![ZID, OWN_GLOB]),
        ] {
            let expected_rm = child_image(&[(OWN_FLST, &expect)], true, unknown);
            let built_rm = direct_bytes(alt_order, three.clone(), |view, refs| {
                let reg = view.registry();
                let flst = reg
                    .forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == C
                            && f.stable_key.local().raw() == 0x802
                    })
                    .unwrap();
                ck_edit::build_flst_remove(view, refs, flst, idx, 1024)
                    .unwrap()
                    .bytes
                    .unwrap()
            });
            assert_eq!(built_rm, expected_rm, "remove idx={idx}");
            let mut d_rm = open(inputs(alt_order, three.clone()));
            let r = d_rm.revision();
            let rm_res = d_rm
                .remove_flst_slot(&r, handle(&d_rm, C, 0x802), idx, CancelControl::none())
                .unwrap();
            assert_eq!(rm_res.slot_count, 2);
            d_rm.undo_steps(&d_rm.revision(), 1).unwrap();
            assert_eq!(
                d_rm.projected_slots(handle(&d_rm, C, 0x802)).unwrap().len(),
                3
            );
            d_rm.redo_steps(&d_rm.revision(), 1).unwrap();
            assert_eq!(
                d_rm.projected_slots(handle(&d_rm, C, 0x802)).unwrap().len(),
                2
            );
        }

        let expected_set = child_image(&[(OWN_FLST, &[ZID, OWN_GLOB])], true, unknown);
        let built_set = direct_bytes(alt_order, step1.clone(), |view, refs| {
            let reg = view.registry();
            let find = |ns: &str, local: u32| {
                reg.forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == ns
                            && f.stable_key.local().raw() == local
                    })
                    .unwrap()
            };
            ck_edit::build_flst_set(view, refs, find(C, 0x802), 1, find(C, 0x800), 1024)
                .unwrap()
                .bytes
                .unwrap()
        });
        assert_eq!(built_set, expected_set);

        let mut d_set = open(inputs(alt_order, step1.clone()));
        let r = d_set.revision();
        let f_sel = d_set.select_form(&r, C, 0x802).unwrap();
        let before = d_set.status();
        let noop = d_set
            .set_flst_slot(
                &r,
                f_sel.handle(),
                0,
                handle(&d_set, Z, 0x800),
                CancelControl::none(),
            )
            .unwrap();
        assert!(!noop.changed);
        assert_eq!(d_set.status(), before);
        assert_eq!(
            d_set.current_selection().unwrap().unwrap().handle(),
            f_sel.handle()
        );
        let edited = d_set
            .set_flst_slot(
                &r,
                f_sel.handle(),
                1,
                handle(&d_set, C, 0x800),
                CancelControl::none(),
            )
            .unwrap();
        assert!(edited.changed);
        check_projection(&mut d_set, 0x802, &[(Z, 0x800, ZID), (C, 0x800, OWN_GLOB)]);
        d_set.undo_steps(&d_set.revision(), 1).unwrap();
        let after_undo = d_set.status();
        let cur_flst = d_set.select_form(&d_set.revision(), C, 0x802).unwrap();
        assert!(
            !d_set
                .set_flst_slot(
                    &d_set.revision(),
                    cur_flst.handle(),
                    1,
                    handle(&d_set, A, 0x800),
                    CancelControl::none()
                )
                .unwrap()
                .changed
        );
        assert_eq!(d_set.status(), after_undo);
        assert_eq!(d_set.redo_depth(), 1);
        d_set.redo_steps(&d_set.revision(), 1).unwrap();
        check_projection(&mut d_set, 0x802, &[(Z, 0x800, ZID), (C, 0x800, OWN_GLOB)]);

        let expected_second_flst = child_image(
            &[(OWN_FLST, &[ZID, AID]), (OWN_FLST2, &[OWN_GLOB, ZID])],
            true,
            unknown,
        );
        let built_second = direct_bytes(alt_order, step1.clone(), |view, refs| {
            let reg = view.registry();
            let find = |ns: &str, local: u32| {
                reg.forms_in_encounter_order()
                    .iter()
                    .copied()
                    .find(|&h| {
                        let f = reg.form(h).unwrap();
                        f.stable_key.namespace().raw_name() == ns
                            && f.stable_key.local().raw() == local
                    })
                    .unwrap()
            };
            let built =
                ck_edit::build_flst_create(view, refs, &[find(C, 0x800), find(Z, 0x800)], 1024)
                    .unwrap();
            assert!(!built.new_group);
            assert_eq!(built.raw_form_id, OWN_FLST2);
            built.bytes.unwrap()
        });
        assert_eq!(built_second, expected_second_flst);

        let expected_edit_first_of_two = child_image(
            &[
                (OWN_FLST, &[ZID, OWN_KYWD, AID]),
                (OWN_FLST2, &[OWN_GLOB, ZID]),
            ],
            true,
            unknown,
        );
        let built_first_of_two =
            direct_bytes(alt_order, expected_second_flst.clone(), |view, refs| {
                let reg = view.registry();
                let find = |ns: &str, local: u32| {
                    reg.forms_in_encounter_order()
                        .iter()
                        .copied()
                        .find(|&h| {
                            let f = reg.form(h).unwrap();
                            f.stable_key.namespace().raw_name() == ns
                                && f.stable_key.local().raw() == local
                        })
                        .unwrap()
                };
                ck_edit::build_flst_insert(view, refs, find(C, 0x802), 1, find(C, 0x801), 1024)
                    .unwrap()
                    .bytes
                    .unwrap()
            });
        assert_eq!(built_first_of_two, expected_edit_first_of_two);

        let mut d_two = open(inputs(alt_order, expected_second_flst));
        let r = d_two.revision();
        d_two
            .insert_flst_slot(
                &r,
                handle(&d_two, C, 0x802),
                1,
                handle(&d_two, C, 0x801),
                CancelControl::none(),
            )
            .unwrap();
        check_projection(
            &mut d_two,
            0x802,
            &[(Z, 0x800, ZID), (C, 0x801, OWN_KYWD), (A, 0x800, AID)],
        );
        check_projection(&mut d_two, 0x803, &[(C, 0x800, OWN_GLOB), (Z, 0x800, ZID)]);
    }
}
