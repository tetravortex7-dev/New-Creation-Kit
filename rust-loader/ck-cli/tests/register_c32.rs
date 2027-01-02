use ck_document::{
    AllPendingChangesQuery, CancelControl, Document, DocumentConfig, Error, FlstEditError,
    FormHandle, IncomingReferenceCoverage, LoadProfile, OpenRequest, OutgoingQuery, OutgoingSource,
    OwnFormError, PendingChange, PendingScope, Phase, PluginInput, ProjectionValidation,
    SaveAsRequest, Scope, MAX_FLST_SLOTS,
};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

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

fn run_cli(root: &Path, script: &str, code: i32) -> String {
    fs::write(root.join("commands.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(root)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    );
    assert_eq!(output.status.code(), Some(code), "{text}");
    assert_eq!(text.contains("status=complete coverage=partial"), code == 0);
    text
}

#[test]
fn cli_memory_create_and_refusals() {
    let root = Scratch::new("cli-mem");
    let script = concat!(
        "new-esp Probe.esp Seed 3F800000\n",
        "expect_err create-flst 1:0\n",
        "expect_err create-flst 1:0 Probe.esp:800 Probe.esp:800\n",
        "expect_err create-flst 1:0 Probe.esp:800 cancel=Publish\n",
        "expect_err create-flst 1:0 Probe.esp:800 cancel=Validate\n",
        "expect_err create-flst 1:1 Probe.esp:800\n",
        "expect_err create-flst 1:0 Probe.esp:999\n",
        "expect_err insert-flst-slot 1:0 Probe.esp:800 0 Probe.esp:800\n",
        "create-flst 1:0 Probe.esp:800\n",
        "expect_err create-flst 2:1 Probe.esp:800\n",
        "validate 2:1 Probe.esp:801\n",
        "slots Probe.esp:801\n",
        "changes-all 2:1 scope=flst\n",
        "undo 2:1\n",
        "status\n",
        "redo 3:2\n",
        "validate 4:3 Probe.esp:801\n",
        "status"
    );
    let text = run_cli(&root.0, script, 0);
    for token in [
        "error=FlstEdit reason=EmptyList",
        "error=FlstEdit reason=DuplicateTarget",
        "error=Cancelled phase=Publish",
        "error=InvalidSelection",
        "error=StaleRevision",
        "error=FormNotFound",
        "error=FlstEdit reason=UnsupportedLayout",
        "cmd=create-flst status=ok generation=2 edit_sequence=1 form=probe.esp:000801 raw=00000801 published=00000801 slots=1 dirty=true changes=1",
        "error=FlstEdit reason=DraftNotClean",
        "current=checked_lnam slots=1",
        "cmd=slots form=Probe.esp:801 count=1 raw=[00000800]",
        "kind=FLST.CREATE source_row=",
        "dirty=false changes=0 undo_depth=0",
        "dirty=true changes=1 undo_depth=1",
    ] {
        assert!(text.contains(token), "missing {token} in:\n{text}");
    }
}

fn write_files(root: &Path, child: &[u8]) {
    for name in FIRST {
        let bytes = if name == C {
            child.to_vec()
        } else {
            master_glob(name)
        };
        fs::write(root.join(name), bytes).unwrap();
    }
}

fn check_originals(root: &Path, child: &[u8]) {
    for name in FIRST {
        let expected = if name == C {
            child.to_vec()
        } else {
            master_glob(name)
        };
        assert_eq!(fs::read(root.join(name)).unwrap(), expected);
    }
}

#[test]
#[cfg(not(windows))]
fn linux_strict_source_refusal() {
    let root = Scratch::new("linux-strict");
    let seed = child_image(&[], false, [0, 0]);
    write_files(&root.0, &seed);
    let text = run_cli(
        &root.0,
        &format!(
            "open active={C} {Z} {X} {A} {C}\ncreate-flst 1:0 {Z}:800 {A}:800\nsave_as 2:1 . out"
        ),
        1,
    );
    assert!(text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage"));
    check_originals(&root.0, &seed);
    assert!(!root.0.join("out").exists());
}

fn file_workflow(root: &Path) {
    let seed = child_image(&[], false, [0x5a, 0xa5]);
    let after_create = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0x5a, 0xa5]);
    let after_insert_end = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], false, [0x5a, 0xa5]);
    let after_insert_start = child_image(
        &[(OWN_FLST, &[OWN_KYWD, ZID, AID, OWN_GLOB])],
        false,
        [0x5a, 0xa5],
    );
    let after_remove_mid = child_image(
        &[(OWN_FLST, &[OWN_KYWD, AID, OWN_GLOB])],
        false,
        [0x5a, 0xa5],
    );
    let after_set = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], false, [0x5a, 0xa5]);

    write_files(root, &seed);

    let s1 = format!(
        "open active={C} {Z} {X} {A} {C}\n\
expect_err create-flst 1:0 {Z}:800 {X}:800\n\
create-flst 1:0 {Z}:800 {A}:800\n\
validate 2:1 {C}:802\n\
undo 2:1\n\
redo 3:2\n\
changes-all 4:3 scope=flst\n\
save_as 4:3 . step1"
    );
    let out1 = run_cli(root, &s1, 0);
    assert!(out1.contains("kind=FLST.CREATE"));
    assert!(out1.contains("changed_slots=1"));
    assert_eq!(fs::read(root.join("step1").join(C)).unwrap(), after_create);

    let s2 = format!(
        "open active={C} {X} {Z} {A} step1/{C}\n\
insert-flst-slot 1:0 {C}:802 2 {C}:800\n\
validate 2:1 {C}:802\n\
save_as 2:1 . step2"
    );
    run_cli(root, &s2, 0);
    assert_eq!(
        fs::read(root.join("step2").join(C)).unwrap(),
        after_insert_end
    );

    let s3 = format!(
        "open active={C} {Z} {X} {A} step2/{C}\n\
insert-flst-slot 1:0 {C}:802 0 {C}:801\n\
save_as_reopen 2:1 . step3\n\
slots {C}:802\n\
remove-flst-slot 3:0 {C}:802 1\n\
save_as 4:1 . step4"
    );
    let out3 = run_cli(root, &s3, 0);
    assert!(out3.contains("raw=[02000801,00000800,01000800,02000800]"));
    assert_eq!(
        fs::read(root.join("step3").join(C)).unwrap(),
        after_insert_start
    );
    assert_eq!(
        fs::read(root.join("step4").join(C)).unwrap(),
        after_remove_mid
    );

    let s4 = format!(
        "open active={C} {X} {Z} {A} step4/{C}\n\
set-flst-slot 1:0 {C}:802 0 {C}:801\n\
set-flst-slot 1:0 {C}:802 0 {Z}:800\n\
validate 2:1 {C}:802\n\
save_as 2:1 . final"
    );
    let out4 = run_cli(root, &s4, 0);
    assert!(out4.contains("changed=false"));
    assert!(out4.contains("changed=true"));
    assert_eq!(fs::read(root.join("final").join(C)).unwrap(), after_set);

    let verify = run_cli(
        root,
        &format!(
            "open active={C} {Z} {X} {A} final/{C}\n\
validate 1:0 {C}:802\n\
slots {C}:802\n\
outgoing {C}:802\n\
incoming {C}:800"
        ),
        0,
    );
    for token in [
        "current=checked_lnam slots=3",
        "raw=[00000800,01000800,02000800]",
        "target=z32.esm:000800",
        "target=a32.esm:000800",
        "target=nckc32.esp:000800",
    ] {
        assert!(verify.contains(token), "{verify}");
    }
    check_originals(root, &seed);
    fs::remove_file(root.join("commands.txt")).unwrap();
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows CLI")]
fn windows_fresh_process_save_and_reopen() {
    file_workflow(&Scratch::new("win-e2e").0);
}

#[test]
#[ignore = "new absolute Windows NCK_C32_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C32_NATIVE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    file_workflow(&path);
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows identity")]
fn same_bytes_replaced_source() {
    let seed = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0, 0]);
    for name in [A, C] {
        let root = Scratch::new("identity");
        write_files(&root.0, &seed);
        let mut d = open(
            FIRST
                .map(|n| PluginInput::from_file(root.0.join(n), n == C).unwrap())
                .into(),
        );
        let flst = handle(&d, C, 0x802);
        let own = handle(&d, C, 0x800);
        let before = d.status();
        let path = root.0.join(name);
        let stamp = fs::metadata(&path).unwrap().modified().unwrap();
        fs::rename(&path, root.0.join("prior")).unwrap();
        let bytes = if name == C {
            seed.clone()
        } else {
            master_glob(name)
        };
        fs::write(&path, &bytes).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
        assert!(matches!(
            d.insert_flst_slot(&d.revision(), flst, 0, own, CancelControl::none()),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert!(matches!(
            d.create_flst(&d.revision(), &[own], CancelControl::none()),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert_eq!(d.status(), before);
        check_originals(&root.0, &seed);
    }
}

#[test]
fn save_as_preserves_bytes_and_reopen_in_memory_workflow() {
    let root = Scratch::new("save-mem");
    let seed = child_image(&[], false, [0x5a, 0xa5]);
    let expected = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], false, [0x5a, 0xa5]);
    let mut d = open(inputs(FIRST, seed));
    let r = d.revision();
    d.create_flst(
        &r,
        &[
            handle(&d, Z, 0x800),
            handle(&d, A, 0x800),
            handle(&d, C, 0x800),
        ],
        CancelControl::none(),
    )
    .unwrap();
    let report = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "out"))
        .unwrap();
    assert_eq!((report.changed_slots, report.changed_globs), (1, 0));
    assert_eq!(fs::read(report.output).unwrap(), expected);
}
