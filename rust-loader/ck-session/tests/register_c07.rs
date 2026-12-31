mod support;

use ck_format::FourCc;
use ck_io::{ByteSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Error, Phase, Plugin, Session, View};
use support::{plugin, record, source, sub};

const LIMIT: u64 = 8 << 20;

fn master(id: u32) -> MemorySource {
    source(vec![(FourCc(*b"KYWD"), vec![record(*b"KYWD", id, 0, &[])])])
}

fn base(source: &MemorySource) -> Plugin<'_> {
    Plugin {
        name: b"Base.esm",
        ..plugin(source)
    }
}
fn other(source: &MemorySource) -> Plugin<'_> {
    Plugin {
        name: b"Other.esm",
        ..plugin(source)
    }
}
fn active(source: &MemorySource) -> Plugin<'_> {
    Plugin {
        name: b"Draft.esp",
        active: true,
        ..plugin(source)
    }
}

fn list(target: u32, generation: u64) -> MemorySource {
    let mut fields = sub(*b"HEDR", b"\x00\x00\x80\x3f\x02\0\0\0\x11\x08\0\0");
    for name in [b"Base.esm\0".as_slice(), b"Other.esm\0"] {
        fields.extend(sub(*b"MAST", name));
        fields.extend(sub(*b"DATA", &[0; 8]));
    }
    let mut bytes = record(*b"TES4", 0, 0, &fields);
    let body = [
        sub(*b"LNAM", &target.to_le_bytes()),
        sub(*b"LNAM", &0x01000802u32.to_le_bytes()),
    ]
    .concat();
    let child = record(*b"FLST", 0x02000810, 0, &body);
    bytes.extend(b"GRUP");
    bytes.extend((24 + child.len() as u32).to_le_bytes());
    bytes.extend(b"FLST");
    bytes.extend([0; 12]);
    bytes.extend(child);
    MemorySource::from_vec(bytes, SourceGeneration::new(generation))
}

fn names(view: &View) -> Vec<&str> {
    view.registry()
        .plugins()
        .iter()
        .map(|p| p.key.raw_name())
        .collect()
}

fn check_links(view: &View) {
    let registry = view.registry();
    let slots = (0..view.forms().len())
        .filter_map(|i| view.slots_at(i))
        .find(|s| !s.is_empty())
        .unwrap();
    assert_eq!(slots.len(), 2);
    for (slot, (raw, name)) in slots
        .iter()
        .zip([(0x801, "Base.esm"), (0x01000802, "Other.esm")])
    {
        assert_eq!(slot.raw, raw);
        let v = registry.version(slot.target.physical().unwrap()).unwrap();
        assert_eq!(registry.plugin(v.plugin_idx).unwrap().key.raw_name(), name);
        assert_eq!(v.raw_form_id(), raw & 0x00ffffff);
    }
}

fn refused(writer: &mut Session, view: &View, selection: &[Plugin<'_>], phase: Phase) -> Error {
    let before = writer.reader().current().unwrap();
    let error = writer
        .stage_reload(view, selection, |_| true)
        .err()
        .unwrap();
    assert_eq!(error.phase, phase, "{error:?}");
    let now = writer.reader().current().unwrap();
    assert_eq!(now.generation(), before.generation());
    assert_eq!(
        now.registry().session_generation(),
        before.registry().session_generation()
    );
    error
}

#[test]
fn append_then_reorder_rebuilds_physical_targets_at_commit_only() {
    let a = master(0x801);
    let b = master(0x802);
    let c = list(0x801, 1);
    let original = [a.as_slice(), b.as_slice(), c.as_slice()].map(|s| s.to_vec());
    let mut writer = Session::new(3, LIMIT);
    let reader = writer.reader();
    let first = writer.load(&[base(&a)]).unwrap();
    assert!(writer.is_standalone_memory());
    let inputs = [base(&a), other(&b), active(&c)];
    let pending = writer
        .stage_incremental(&first, &inputs, |_| {
            assert_eq!(reader.current().unwrap().generation(), 1);
            true
        })
        .unwrap();
    assert_eq!(pending.generation(), 2);
    assert_eq!(names(&reader.current().unwrap()), ["Base.esm"]);
    let second = pending.commit().unwrap();
    assert!(!writer.is_standalone_memory());
    assert_eq!(names(&second), ["Base.esm", "Other.esm", "Draft.esp"]);
    check_links(&second);
    let old = second.forms()[0].handle;
    let old_key = second.registry().form(old).unwrap().session_key;
    let changed = [other(&b), base(&a), active(&c)];
    let pending = writer.stage_reload(&second, &changed, |_| true).unwrap();
    std::thread::scope(|scope| {
        let during = scope.spawn(|| reader.current().unwrap()).join().unwrap();
        assert_eq!(during.generation(), 2);
        assert_eq!(names(&during), names(&second));
        check_links(&during);
    });
    let third = pending.commit().unwrap();
    assert_eq!(third.generation(), 3);
    assert_eq!(
        names(&reader.current().unwrap()),
        ["Other.esm", "Base.esm", "Draft.esp"]
    );
    assert!(third.registry().form(old).is_err());
    assert!(third
        .registry()
        .form_handle_by_session_key(old_key)
        .is_err());
    assert!(second.registry().form(old).is_ok());
    check_links(&third);
    check_links(&second);
    assert_eq!(original, [a.as_slice(), b.as_slice(), c.as_slice()]);
}

#[test]
fn missing_masters_wrong_order_and_bad_targets_leave_old_generation() {
    let a = master(0x801);
    let b = master(0x802);
    let c = list(0x801, 1);
    let bad = list(0x899, 2);
    let mut writer = Session::new(2, LIMIT);
    let old = writer.load(&[active(&c), base(&a), other(&b)]).unwrap();
    assert_eq!(names(&old), ["Base.esm", "Other.esm", "Draft.esp"]);
    let missing = refused(&mut writer, &old, &[other(&b), active(&c)], Phase::Masters);
    assert!(
        missing.detail.contains("MissingMaster")
            && missing
                .detail
                .contains(&format!("master_raw: {:?}", b"Base.esm\0"))
            && missing.detail.contains("Draft.esp"),
        "{missing:?}"
    );
    let order = refused(
        &mut writer,
        &old,
        &[active(&c), base(&a), other(&b)],
        Phase::Masters,
    );
    assert!(order.detail.contains("order"), "{order:?}");
    refused(&mut writer, &old, &[base(&a), base(&a)], Phase::Masters);
    let invalid = Plugin {
        revision: Some(SourceRevision(8)),
        ..active(&bad)
    };
    let e = refused(
        &mut writer,
        &old,
        &[base(&a), other(&b), invalid],
        Phase::Validate,
    );
    assert!(e.detail.contains("Unbound"), "{e:?}");
    check_links(&writer.reader().current().unwrap());
    let next = writer
        .stage_reload(&old, &[base(&a)], |_| true)
        .unwrap()
        .commit()
        .unwrap();
    assert_eq!(next.generation(), 2);
    assert!(writer.is_standalone_memory());
    check_links(&old);
}

#[test]
fn cancellation_at_each_boundary_explicit_cancel_and_drop_release_the_candidate() {
    use Phase::*;
    let a = master(0x801);
    let b = master(0x802);
    let mut writer = Session::new(2, LIMIT);
    let old = writer.load(&[base(&a)]).unwrap();
    let reader = writer.reader();
    let inputs = [base(&a), other(&b)];
    let phases = [
        Admission,
        Sources,
        Masters,
        Keys,
        PrepareStore,
        Resources,
        Strings,
        Links,
        Usage,
        Init,
        Validate,
        Publish,
    ];
    for (i, phase) in phases.iter().enumerate() {
        let mut seen = vec![];
        let e = writer
            .stage_incremental(&old, &inputs, |event| {
                seen.push(event);
                assert_eq!(names(&reader.current().unwrap()), ["Base.esm"]);
                event != *phase
            })
            .err()
            .unwrap();
        assert_eq!(e.phase, *phase);
        assert!(e.detail.contains("cancelled"));
        assert_eq!(seen, &phases[..=i]);
    }
    writer
        .stage_incremental(&old, &inputs, |_| true)
        .unwrap()
        .cancel();
    drop(writer.stage_reload(&old, &inputs, |_| true).unwrap());
    assert_eq!(reader.current().unwrap().generation(), 1);
    assert!(writer.is_standalone_memory());
    let fresh = writer
        .stage_incremental(&old, &inputs, |_| true)
        .unwrap()
        .commit()
        .unwrap();
    assert_eq!(fresh.generation(), 2);
    assert!(
        fresh.registry().session_generation().raw() > old.registry().session_generation().raw() + 2
    );
}

#[test]
fn stale_foreign_and_unpublished_views_do_not_authorize_reload() {
    let a = master(0x801);
    let inputs = [base(&a)];
    let mut writer = Session::new(3, LIMIT);
    let foreign = Session::new(2, LIMIT).load(&inputs).unwrap();
    assert_eq!(
        writer
            .stage_reload(&foreign, &inputs, |_| true)
            .err()
            .unwrap()
            .phase,
        Phase::Admission
    );
    let first = writer.load(&inputs).unwrap();
    refused(&mut writer, &foreign, &inputs, Phase::Admission);
    let current = writer
        .stage_reload(&first.clone(), &inputs, |_| true)
        .unwrap()
        .commit()
        .unwrap();
    refused(&mut writer, &first, &inputs, Phase::Admission);
    assert!(writer.unpublish());
    assert_eq!(
        writer
            .stage_reload(&current, &inputs, |_| true)
            .err()
            .unwrap()
            .phase,
        Phase::Admission
    );
    assert!(writer.reader().current().is_none());
}

#[test]
fn stale_or_substituted_revisions_refuse_before_replacement() {
    let a = master(0x801);
    let copy = a.try_clone().unwrap();
    let next =
        MemorySource::from_slice(master(0x802).as_slice(), SourceGeneration::new(2)).unwrap();
    let mut writer = Session::new(3, LIMIT);
    let old = writer.load(&[base(&a)]).unwrap();
    for (src, revision) in [
        (&a, None),
        (&a, Some(0)),
        (&a, Some(8)),
        (&copy, Some(7)),
        (&copy, Some(8)),
        (&next, Some(6)),
        (&next, Some(7)),
    ] {
        let input = Plugin {
            name: b"BASE.esm",
            revision: revision.map(SourceRevision),
            ..base(src)
        };
        refused(&mut writer, &old, &[input], Phase::Sources);
    }
    let input = Plugin {
        revision: Some(SourceRevision(8)),
        ..base(&next)
    };
    let current = writer
        .stage_reload(&old, &[input], |_| true)
        .unwrap()
        .commit()
        .unwrap();
    assert_eq!(
        &current.registry().plugins()[0].source_identity,
        next.identity()
    );
    assert_eq!(
        current.registry().plugins()[0].revision,
        Some(SourceRevision(8))
    );
    assert_eq!(
        current
            .registry()
            .form(current.forms()[0].handle)
            .unwrap()
            .stable_key
            .local()
            .raw(),
        0x802
    );
    refused(&mut writer, &current, &[base(&a)], Phase::Sources);
}

#[test]
fn append_requires_unchanged_prefix_and_at_least_one_new_plugin() {
    let a = master(0x801);
    let b = master(0x802);
    let mut writer = Session::new(2, LIMIT);
    let old = writer.load(&[base(&a)]).unwrap();
    for inputs in [
        vec![base(&a)],
        vec![other(&b), base(&a)],
        vec![
            Plugin {
                active: true,
                ..base(&a)
            },
            other(&b),
        ],
        vec![base(&b), other(&b)],
    ] {
        assert!(writer.stage_incremental(&old, &inputs, |_| true).is_err());
        assert_eq!(writer.reader().current().unwrap().generation(), 1);
    }
}

#[test]
fn live_views_and_byte_limit_are_charged_before_staging() {
    let a = master(0x801);
    let inputs = [base(&a)];
    let charge = Session::new(1, LIMIT)
        .load(&inputs)
        .unwrap()
        .retained_charge();
    let mut one = Session::new(1, LIMIT);
    let view = one.load(&inputs).unwrap();
    refused(&mut one, &view, &inputs, Phase::Admission);
    let mut exact = Session::new(3, 2 * charge);
    let first = exact.load(&inputs).unwrap();
    exact
        .stage_reload(&first, &inputs, |_| true)
        .unwrap()
        .cancel();
    let second = exact
        .stage_reload(&first, &inputs, |_| true)
        .unwrap()
        .commit()
        .unwrap();
    refused(&mut exact, &second, &inputs, Phase::Admission);
    drop(first);
    assert_eq!(
        exact
            .stage_reload(&second, &inputs, |_| true)
            .unwrap()
            .commit()
            .unwrap()
            .generation(),
        3
    );
}

#[test]
fn optional_evidence_and_unspecified_base_revision_cannot_be_silently_replaced() {
    let a = master(0x801);
    let mut writer = Session::new(3, LIMIT);
    let old = writer
        .load_with(&[base(&a)], None, Some(&mut |_, _| Ok(())), |_| true)
        .unwrap();
    refused(&mut writer, &old, &[base(&a)], Phase::Admission);
    let unversioned = writer
        .load(&[Plugin {
            revision: None,
            ..base(&a)
        }])
        .unwrap();
    refused(&mut writer, &unversioned, &[base(&a)], Phase::Sources);
}

#[test]
fn source_and_selection_bounds_are_checked_before_parsing() {
    let a = master(0x801);
    let mut writer = Session::new(2, LIMIT);
    let old = writer.load(&[base(&a)]).unwrap();
    refused(&mut writer, &old, &[], Phase::Sources);
    let oversized = [b'A'; 256];
    refused(
        &mut writer,
        &old,
        &[Plugin {
            name: &oversized,
            ..base(&a)
        }],
        Phase::Sources,
    );
    let many = (0..=4096).map(|_| base(&a)).collect::<Vec<_>>();
    assert!(refused(&mut writer, &old, &many, Phase::Sources)
        .detail
        .contains("count"));
    let block = MemorySource::from_vec(vec![0; 1 << 20], SourceGeneration::new(1));
    let over = (0..513).map(|_| other(&block)).collect::<Vec<_>>();
    assert!(refused(&mut writer, &old, &over, Phase::Sources)
        .detail
        .contains("source budget"));
    let malformed = source(vec![(FourCc(*b"KYWD"), vec![vec![1, 2, 3, 4]])]);
    refused(
        &mut writer,
        &old,
        &[base(&a), other(&malformed)],
        Phase::PrepareStore,
    );
}

#[test]
fn poisoned_dependency_cycle_and_case_collision_cannot_publish() {
    fn linked_master(name: &[u8]) -> MemorySource {
        let mut fields = sub(*b"HEDR", b"\0\0\x80\x3f\0\0\0\0\0\x08\0\0");
        fields.extend(sub(*b"MAST", name));
        fields.extend(sub(*b"DATA", &[0; 8]));
        MemorySource::from_vec(
            record(*b"TES4", 0, ck_format::FILE_FLAG_ESM, &fields),
            SourceGeneration::new(1),
        )
    }
    let initial = master(0x801);
    let a = linked_master(b"Other.esm\0");
    let b = linked_master(b"Base.esm\0");
    let mut writer = Session::new(2, LIMIT);
    let old = writer.load(&[plugin(&initial)]).unwrap();
    let err = refused(&mut writer, &old, &[base(&a), other(&b)], Phase::Masters);
    assert!(err.detail.contains("DependencyCycle"), "{err:?}");
    let shadow = Plugin {
        name: b"BASE.ESM",
        ..base(&b)
    };
    let err = refused(&mut writer, &old, &[base(&a), shadow], Phase::Masters);
    assert!(err.detail.contains("CaseCollision"), "{err:?}");
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn file_origin_requires_coherence_and_replacement_cannot_commit() {
    use ck_io::{snapshot_source_within_budget, FileSource};
    use std::fs;
    let dir = std::env::temp_dir().join(format!("nck-c07-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.canonicalize().unwrap().join("Other.esm");
    let a = master(0x801);
    let b = master(0x802);
    fs::write(&path, b.as_slice()).unwrap();
    let file = FileSource::open_autonomous(&path, SourceGeneration::new(1)).unwrap();
    let snap = snapshot_source_within_budget(&file, LIMIT, SourceGeneration::new(1), None).unwrap();
    drop(file);
    let mut writer = Session::new(2, LIMIT);
    let current = writer.load(&[base(&a)]).unwrap();
    let inputs = [base(&a), other(&snap)];
    #[cfg(target_os = "linux")]
    {
        let err = refused(&mut writer, &current, &inputs, Phase::Sources);
        assert!(
            err.detail.contains("ImmutabilityUnproven")
                && err.detail.contains("NonLocalOrUnknownStorage"),
            "{err:?}"
        );
    }
    #[cfg(windows)]
    {
        let staged = writer
            .stage_incremental(&current, &inputs, |_| true)
            .unwrap();
        fs::rename(&path, dir.join("prior.esm")).unwrap();
        fs::write(&path, b.as_slice()).unwrap();
        assert_eq!(staged.commit().err().unwrap().phase, Phase::Publish);
        assert_eq!(fs::read(dir.join("prior.esm")).unwrap(), b.as_slice());
        let replacement = FileSource::open_autonomous(&path, SourceGeneration::new(2)).unwrap();
        let fresh = ck_io::snapshot_coherent_within_budget(
            &replacement,
            LIMIT,
            SourceGeneration::new(2),
            None,
        )
        .unwrap();
        drop(replacement);
        assert_eq!(writer.reader().current().unwrap().generation(), 1);
        let committed = writer
            .stage_incremental(&current, &[base(&a), other(&fresh)], |_| true)
            .unwrap()
            .commit()
            .unwrap();
        assert_eq!(committed.generation(), 2);
    }
    assert_eq!(fs::read(path).unwrap(), b.as_slice());
    assert_eq!(snap.as_slice(), b.as_slice());
    fs::remove_dir_all(dir).unwrap();
}
