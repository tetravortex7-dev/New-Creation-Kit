mod support;
use ck_edit::Editor;
use ck_save::{save_copy, Error};
use ck_session::Session;
use std::fs;
use support::*;
const B: u64 = 32 << 20;

#[test]
fn byte_exact_noop_opaque_fields_and_group_metadata() {
    let mut raw = env(
        &[],
        &[(
            b"KYWD",
            vec![rec(b"KYWD", 0x810, &sub(b"ZZZZ", &[0xff, 1, 2, 0, 0x81]))],
        )],
    );
    raw[16..20].copy_from_slice(&[1, 2, 3, 4]);
    let data = src(raw.clone());
    let inputs = [input(b"Draft.esp", &data, true)];
    let mut s = Session::new(1, B);
    s.load(&[inputs[0].plugin()]).unwrap();
    let e = Editor::new(&mut s, 5).unwrap();
    let t = Temp::new();
    let rep = save_copy(&e, &inputs, &t.0, "export", 8192, B).unwrap();
    assert_eq!(rep.changed_slots, 0);
    assert_eq!(rep.bytes, raw.len());
    assert_eq!(fs::read(rep.output).unwrap(), raw);
}
#[test]
fn three_changes_across_two_lists_diff_only_and_undo() {
    let original = sample();
    let a = src(original.clone());
    let ins = [input(b"Draft.esp", &a, true)];
    let mut s = Session::new(1, B);
    let v = s.load(&[ins[0].plugin()]).unwrap();
    let mut e = Editor::new(&mut s, 8).unwrap();
    let t = Temp::new();
    let f = find(&v, 0x812);
    let g = find(&v, 0x813);
    edit(&mut e, f, 0, 2).unwrap();
    edit(&mut e, f, 1, 2).unwrap();
    edit(&mut e, g, 0, 1).unwrap();
    let report = save_copy(&e, &ins, &t.0, "three", 8192, B).unwrap();
    assert_eq!((report.changed_slots, report.edit_sequence), (3, 3));
    let result = fs::read(report.output).unwrap();
    let deltas: Vec<_> = original
        .iter()
        .zip(&result)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .collect();
    assert_eq!(deltas.len(), 3);
    for (i, _) in deltas {
        assert_eq!(&result[i - 6..i], b"LNAM\x04\0");
        assert_eq!(result[i], 0x11);
    }
    assert_eq!(original, a.as_slice());
    for _ in 0..3 {
        e.undo(&e.revision()).unwrap();
    }
    assert_eq!(
        fs::read(save_copy(&e, &ins, &t.0, "undo", 8192, B).unwrap().output).unwrap(),
        original
    );
}
#[test]
fn binding_checks_and_reload_failure_never_publish() {
    let a = src(sample());
    let b = src(sample());
    let mut s = Session::new(1, B);
    let initial = input(b"Draft.esp", &a, true);
    s.load(&[initial.plugin()]).unwrap();
    let e = Editor::new(&mut s, 1).unwrap();
    let t = Temp::new();
    for bad in [
        input(b"Other.esp", &a, true),
        input(b"Draft.esp", &b, true),
        input(b"Draft.esp", &a, false),
        ck_save::Input {
            revision: ck_masters::SourceRevision(11),
            ..input(b"Draft.esp", &a, true)
        },
    ] {
        assert!(matches!(
            save_copy(&e, &[bad], &t.0, "out", 8192, B),
            Err(Error::Binding)
        ));
    }
    let ins = [initial];
    assert!(matches!(
        save_copy(&e, &ins, &t.0, "out", 10, B),
        Err(Error::Budget)
    ));
    assert!(matches!(
        save_copy(&e, &ins, &t.0, "out", 8192, 1),
        Err(Error::Reload(_))
    ));
    assert!(fs::read_dir(&t.0).unwrap().next().is_none());
}
#[test]
fn existing_export_and_unsafe_paths_refused() {
    let a = src(sample());
    let ins = [input(b"Draft.esp", &a, true)];
    let mut s = Session::new(1, B);
    s.load(&[ins[0].plugin()]).unwrap();
    let e = Editor::new(&mut s, 1).unwrap();
    let t = Temp::new();
    let dir = t.0.join("existing");
    fs::create_dir(&dir).unwrap();
    let sent = dir.join("Draft.esp");
    fs::write(&sent, b"original").unwrap();
    assert!(save_copy(&e, &ins, &t.0, "existing", 8192, B).is_err());
    assert_eq!(fs::read(sent).unwrap(), b"original");
    for n in ["", "..", "../escape", "CON", "COM1.exe", "file:ads", "a\\b"] {
        assert!(matches!(
            save_copy(&e, &ins, &t.0, n, 8192, B),
            Err(Error::Output)
        ));
    }
}
#[test]
fn master_local_reference_is_not_the_winners_wire_id() {
    let as_master = |mut bytes: Vec<u8>| {
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        src(bytes)
    };
    let dummy = as_master(env(&[], &[]));
    let base = as_master(env(
        &[],
        &[(
            b"KYWD",
            vec![rec(b"KYWD", 0x810, &[]), rec(b"KYWD", 0x811, &[])],
        )],
    ));
    let over = src(env(
        &[b"Dummy.esm", b"Base.esm"],
        &[(b"KYWD", vec![rec(b"KYWD", 0x01000811, &[])])],
    ));
    let active = src(env(
        &[b"Base.esm"],
        &[(b"FLST", vec![list(0x01000812, &[0x810, 0x811])])],
    ));
    let ins = [
        input(b"Dummy.esm", &dummy, false),
        input(b"Base.esm", &base, false),
        input(b"Override.esp", &over, false),
        input(b"Draft.esp", &active, true),
    ];
    let mut s = Session::new(1, B);
    let plugins: Vec<_> = ins.iter().map(|p| p.plugin()).collect();
    let v = s.load(&plugins).unwrap();
    let owner = find(&v, 0x01000812);
    let mut e = Editor::new(&mut s, 5).unwrap();
    edit(&mut e, owner, 0, 1).unwrap();
    let c = e.changes().next().unwrap();
    assert_eq!(c.after.raw, 0x811);
    assert_eq!(
        v.registry()
            .version(c.after.target.physical().unwrap())
            .unwrap()
            .raw_form_id(),
        0x01000811
    );
    let t = Temp::new();
    let raw = fs::read(
        save_copy(&e, &ins, &t.0, "with-masters", 8192, B)
            .unwrap()
            .output,
    )
    .unwrap();
    let offset = c.file_offset as usize;
    assert_eq!(&raw[offset..offset + 4], &0x811u32.to_le_bytes());
}
#[test]
fn unsupported_lists_never_become_a_save_patch() {
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;
    for which in 0..3 {
        let mut row = list(0x812, &[0x810, 0x811]);
        match which {
            0 => row[8..12].copy_from_slice(&0x400u32.to_le_bytes()),
            1 => row[20..22].copy_from_slice(&130u16.to_le_bytes()),
            _ => {
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                encoder.write_all(&row[24..]).unwrap();
                let body = [
                    &(row.len() as u32 - 24).to_le_bytes()[..],
                    &encoder.finish().unwrap(),
                ]
                .concat();
                row = rec(b"FLST", 0x812, &body);
                row[8..12].copy_from_slice(&(1u32 << 18).to_le_bytes());
            }
        }
        let original = env(
            &[],
            &[
                (
                    b"KYWD",
                    vec![rec(b"KYWD", 0x810, &[]), rec(b"KYWD", 0x811, &[])],
                ),
                (b"FLST", vec![row]),
            ],
        );
        let a = src(original.clone());
        let ins = [input(b"Draft.esp", &a, true)];
        let mut s = Session::new(1, B);
        let v = s.load(&[ins[0].plugin()]).unwrap();
        let mut e = Editor::new(&mut s, 4).unwrap();
        assert!(edit(&mut e, find(&v, 0x812), 0, 1).is_err());
        assert_eq!(e.changes().len(), 0);
        let t = Temp::new();
        assert_eq!(
            fs::read(
                save_copy(&e, &ins, &t.0, "unchanged", 8192, B)
                    .unwrap()
                    .output
            )
            .unwrap(),
            original
        );
    }
}

#[test]
fn original_selection_and_resolved_master_order_export_same_projection() {
    let mut bytes = env(
        &[],
        &[(
            b"KYWD",
            vec![rec(b"KYWD", 0x810, &[]), rec(b"KYWD", 0x811, &[])],
        )],
    );
    bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    let base = src(bytes);
    let original = env(
        &[b"Base.esm"],
        &[(b"FLST", vec![list(0x01000812, &[0x810, 0x811])])],
    );
    let draft = src(original.clone());
    let source_order = [
        input(b"Draft.esp", &draft, true),
        input(b"Base.esm", &base, false),
    ];
    let resolved_order = [
        input(b"Base.esm", &base, false),
        input(b"Draft.esp", &draft, true),
    ];
    let mut session = Session::new(1, B);
    let view = session
        .load(&source_order.iter().map(|i| i.plugin()).collect::<Vec<_>>())
        .unwrap();
    assert_eq!(view.registry().plugins()[0].key.raw_name(), "Base.esm");
    assert_eq!(view.registry().plugins()[1].key.raw_name(), "Draft.esp");
    let owner = find(&view, 0x01000812);
    let mut editor = Editor::new(&mut session, 3).unwrap();
    let t = Temp::new();
    for (i, inputs) in [&source_order, &resolved_order].into_iter().enumerate() {
        let saved = save_copy(&editor, inputs, &t.0, &format!("noop-{i}"), 8192, B).unwrap();
        assert_eq!(fs::read(saved.output).unwrap(), original);
    }
    edit(&mut editor, owner, 0, 1).unwrap();
    let change = editor.changes().next().unwrap();
    let offset = change.file_offset as usize;
    let mut expected = original.clone();
    expected[offset..offset + 4].copy_from_slice(&0x811u32.to_le_bytes());
    for (i, inputs) in [&source_order, &resolved_order].into_iter().enumerate() {
        let saved = save_copy(&editor, inputs, &t.0, &format!("edit-{i}"), 8192, B).unwrap();
        let written = fs::read(saved.output).unwrap();
        assert_eq!(written, expected);
        let copy = src(written);
        let mut reload = Session::new(1, B);
        let result = reload
            .load(&[
                input(b"Base.esm", &base, false).plugin(),
                input(b"Draft.esp", &copy, true).plugin(),
            ])
            .unwrap();
        let new_owner = find(&result, 0x01000812);
        let row = result
            .forms()
            .iter()
            .position(|f| f.handle == new_owner)
            .unwrap();
        for slot in result.slots_at(row).unwrap() {
            let winner = result
                .registry()
                .version(slot.target.physical().unwrap())
                .unwrap();
            assert_eq!(slot.raw, 0x811);
            assert_eq!(winner.raw_form_id(), 0x811);
            assert_eq!(
                result
                    .registry()
                    .plugin(winner.plugin_idx)
                    .unwrap()
                    .key
                    .raw_name(),
                "Base.esm"
            );
        }
    }
}

#[test]
fn changed_resolved_order_with_same_inputs_is_refused() {
    let x = src(env(&[], &[(b"KYWD", vec![rec(b"KYWD", 0x810, &[])])]));
    let y = src(env(&[], &[(b"KYWD", vec![rec(b"KYWD", 0x811, &[])])]));
    let draft = src(sample());
    let mut s = Session::new(1, B);
    let selected = [
        input(b"First.esp", &x, false),
        input(b"Second.esp", &y, false),
        input(b"Draft.esp", &draft, true),
    ];
    s.load(&selected.iter().map(|i| i.plugin()).collect::<Vec<_>>())
        .unwrap();
    let e = Editor::new(&mut s, 1).unwrap();
    let reversed = [
        input(b"Second.esp", &y, false),
        input(b"First.esp", &x, false),
        input(b"Draft.esp", &draft, true),
    ];
    let t = Temp::new();
    assert!(matches!(
        save_copy(&e, &reversed, &t.0, "invalid", 8192, B),
        Err(Error::Mismatch)
    ));
    assert!(std::fs::read_dir(&t.0).unwrap().next().is_none());
}

#[test]
fn usage_scope_empty_projection_and_present_per_form_evidence() {
    use ck_usage::{Event, Identity};
    let empty = src(env(&[], &[]));
    let inputs = [input(b"Draft.esp", &empty, true)];
    let mut s = Session::new(1, B);
    let mut called = false;
    let view = s
        .load_with(
            &[inputs[0].plugin()],
            None,
            Some(&mut |_, _| {
                called = true;
                Ok(())
            }),
            |_| true,
        )
        .unwrap();
    assert!(called);
    assert!(view.forms().is_empty());
    let e = Editor::new(&mut s, 1).unwrap();
    let t = Temp::new();
    let saved = save_copy(&e, &inputs, &t.0, "empty-copy", 8192, B).unwrap();
    assert_eq!(saved.changed_slots, 0);
    assert_eq!(std::fs::read(saved.output).unwrap(), empty.as_slice());

    let data = src(sample());
    let inputs = [input(b"Draft.esp", &data, true)];
    let mut s = Session::new(1, B);
    let view = s
        .load_with(
            &[inputs[0].plugin()],
            None,
            Some(&mut |r, u| {
                u.apply(
                    Identity::from_form(r.forms_in_canonical_key_order()[0]).unwrap(),
                    Event::ConstructEmpty,
                )
                .map_err(|e| format!("{e:?}"))
            }),
            |_| true,
        )
        .unwrap();
    assert!(view
        .forms()
        .iter()
        .any(|f| f.usage != ck_validate::UsageEvidence::NotSupplied));
    let e = Editor::new(&mut s, 1).unwrap();
    assert!(matches!(
        save_copy(&e, &inputs, &t.0, "present", 8192, B),
        Err(Error::Unsupported)
    ));
    assert!(!t.0.join("present").exists());
}
