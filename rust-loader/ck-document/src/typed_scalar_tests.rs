use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::*;

const FILE: &str = "Typed.esp";

fn scalar_plugin() -> Vec<u8> {
    let gmsts = vec![
        record(
            b"GMST",
            0x801,
            0,
            &[sub(b"EDID", b"fVal\0"), sub(b"DATA", &0u32.to_le_bytes())].concat(),
        ),
        record(
            b"GMST",
            0x802,
            0,
            &[
                sub(b"EDID", b"iVal\0"),
                sub(b"DATA", &(-1i32).to_le_bytes()),
            ]
            .concat(),
        ),
        record(
            b"GMST",
            0x803,
            0,
            &[sub(b"EDID", b"uVal\0"), sub(b"DATA", &0u32.to_le_bytes())].concat(),
        ),
        record(
            b"GMST",
            0x804,
            0,
            &[sub(b"EDID", b"sVal\0"), sub(b"DATA", b"abc\0")].concat(),
        ),
        record(
            b"GMST",
            0x805,
            0,
            &[sub(b"EDID", b"xVal\0"), sub(b"DATA", &1u32.to_le_bytes())].concat(),
        ),
    ];
    let kywds = vec![
        record(
            b"KYWD",
            0x806,
            0,
            &[
                sub(b"EDID", b"Both\0"),
                sub(b"CNAM", &0xA5112233u32.to_le_bytes()),
                sub(b"TNAM", &1u32.to_le_bytes()),
            ]
            .concat(),
        ),
        record(
            b"KYWD",
            0x807,
            0,
            &[
                sub(b"EDID", b"OnlyC\0"),
                sub(b"CNAM", &0x00010203u32.to_le_bytes()),
            ]
            .concat(),
        ),
        record(
            b"KYWD",
            0x808,
            0,
            &[sub(b"EDID", b"OnlyT\0"), sub(b"TNAM", &7u32.to_le_bytes())].concat(),
        ),
    ];
    let globs = vec![
        record(
            b"GLOB",
            0x800,
            0,
            &[sub(b"EDID", b"G0\0"), sub(b"FLTV", &0u32.to_le_bytes())].concat(),
        ),
        record(
            b"GLOB",
            0x809,
            1,
            &[sub(b"EDID", b"GFlag\0"), sub(b"FLTV", &0u32.to_le_bytes())].concat(),
        ),
    ];
    [
        tes4(0, 13, &[]),
        group(b"GMST", &gmsts),
        group(b"KYWD", &kywds),
        group(b"GLOB", &globs),
    ]
    .concat()
}

fn open_scalar() -> Document {
    open_doc(vec![PluginInput::from_memory(FILE, scalar_plugin(), true)])
}

#[test]
fn typed_scalar_budgets_usage_creation_and_cursor_preservation() {
    use ScalarValue::*;
    use TypedScalarField::*;

    let mut d = open_scalar();
    let g = d.find_form(FILE, 0x800).unwrap();
    let f = d.find_form(FILE, 0x801).unwrap();
    let k = d.find_form(FILE, 0x806).unwrap();

    d.set_typed_scalar(&d.revision(), g, GlobFltv, Float(-0.0))
        .unwrap();
    d.set_typed_scalar(&d.revision(), k, KywdCnam, Rgb([10, 20, 30]))
        .unwrap();
    assert_eq!(d.glob_changes().len(), 1);
    assert_eq!(d.kywd_changes().len(), 1);
    assert!(d.current_selection().unwrap().is_none());

    d.undo_steps(&d.revision(), 1).unwrap();
    let rev = d.revision();
    d.select_handle(&rev, g).unwrap();
    let q = AllPendingChangesQuery {
        page_size: 1,
        ..Default::default()
    };
    let page = d.all_pending_changes(&rev, &q, None).unwrap();
    assert_eq!(page.matching_changes, 1);
    assert!(matches!(
        page.changes.as_slice(),
        [PendingChange::GlobFltv { change, .. }] if change.before == 0 && change.after == 0x80000000
    ));

    let before = d.status();
    let foreign_doc = open_scalar();
    let foreign_rev = foreign_doc.revision_for_coordinates(rev.generation(), rev.edit_sequence());
    let foreign_form = foreign_doc.find_form(FILE, 0x800).unwrap();
    assert!(matches!(
        d.projected_typed_scalar(&foreign_rev, g, GlobFltv),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.set_typed_scalar(&foreign_rev, g, GlobFltv, Float(1.0)),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.projected_typed_scalar(&rev, foreign_form, GlobFltv),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    assert!(matches!(
        d.set_typed_scalar(&rev, foreign_form, GlobFltv, Float(1.0)),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));

    d.config.history_limit = 1;
    assert!(matches!(
        d.set_typed_scalar(&rev, f, GmstData, Float(2.0)),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    d.set_typed_scalar(&rev, g, GlobFltv, Float(-0.0)).unwrap();
    assert_eq!(d.status(), before);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), g);
    d.config.history_limit = 64;

    d.group_history_budget = SCALAR_HISTORY_BYTES;
    assert!(matches!(
        d.set_typed_scalar(&rev, f, GmstData, Float(2.0)),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    d.set_typed_scalar(&rev, g, GlobFltv, Float(-0.0)).unwrap();
    assert_eq!(d.status(), before);
    d.group_history_budget = MAX_RESULT_ALLOCATION_BYTES;

    d.batch_replay_budget = SCALAR_REPLAY_BYTES;
    assert!(matches!(
        d.set_typed_scalar(&rev, f, GmstData, Float(2.0)),
        Err(Error::BatchReplayBudgetExceeded { .. })
    ));
    d.set_typed_scalar(&rev, g, GlobFltv, Float(-0.0)).unwrap();
    assert_eq!(d.status(), before);
    d.batch_replay_budget = BATCH_REPLAY_BUDGET_BYTES;

    d.set_has_usage_for_test(true);
    assert!(matches!(
        d.projected_typed_scalar(&rev, g, GlobFltv),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    assert!(matches!(
        d.set_typed_scalar(&rev, g, GlobFltv, Float(1.0)),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    d.set_has_usage_for_test(false);

    d.set_edit_sequence_for_test(u64::MAX);
    let max_rev = d.revision();
    assert!(matches!(
        d.set_typed_scalar(&max_rev, f, GmstData, Float(2.0)),
        Err(Error::RevisionExhausted)
    ));
    d.set_typed_scalar(&max_rev, g, GlobFltv, Float(-0.0))
        .unwrap();
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), g);
    d.set_edit_sequence_for_test(rev.edit_sequence());

    let pending_q = AllPendingChangesQuery {
        page_size: 1,
        ..Default::default()
    };
    d.set_typed_scalar(&rev, f, GmstData, Float(2.0)).unwrap();
    assert!(d.current_selection().unwrap().is_none());
    assert_eq!(d.redo_depth(), 0);
    let next_rev = d.revision();
    let p1 = d.all_pending_changes(&next_rev, &pending_q, None).unwrap();
    let cursor = p1.next_cursor.as_ref().unwrap();
    assert!(matches!(
        d.set_typed_scalar(&next_rev, f, GmstData, Signed(1)),
        Err(Error::InvalidSelection(_))
    ));
    d.set_typed_scalar(&next_rev, f, GmstData, Float(2.0))
        .unwrap();
    let p2 = d
        .all_pending_changes(&next_rev, &pending_q, Some(cursor))
        .unwrap();
    assert_eq!(p2.changes.len(), 1);
    d.set_typed_scalar(&next_rev, k, KywdTnam, Unsigned(9))
        .unwrap();
    assert!(matches!(
        d.all_pending_changes(&d.revision(), &pending_q, Some(cursor)),
        Err(Error::StaleCursor)
    ));
}

#[test]
fn typed_scalar_closed_creation_ownership_and_schema_refusals() {
    use ScalarValue::*;
    use TypedScalarField::*;

    let mut closed = Document::new(DocumentConfig::default());
    let dummy_doc = open_scalar();
    let dummy_form = dummy_doc.find_form(FILE, 0x800).unwrap();
    let closed_rev = closed.revision();
    assert!(matches!(
        closed.projected_typed_scalar(&closed_rev, dummy_form, GlobFltv),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        closed.set_typed_scalar(&closed_rev, dummy_form, GlobFltv, Float(1.0)),
        Err(Error::NoDocument)
    ));

    let readonly = open_doc(vec![PluginInput::from_memory(FILE, scalar_plugin(), false)]);
    let ro_form = readonly.find_form(FILE, 0x800).unwrap();
    assert!(matches!(
        readonly.projected_typed_scalar(&readonly.revision(), ro_form, GlobFltv),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));

    let mut master_bytes = [
        tes4(1, 2, &[]),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x800,
                0,
                &[
                    sub(b"EDID", b"MasterG\0"),
                    sub(b"FLTV", &0u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat();
    let child_bytes = [
        tes4(0, 4, &[b"Base.esm\0"]),
        group(
            b"GLOB",
            &[
                record(
                    b"GLOB",
                    0x00000800,
                    0,
                    &[
                        sub(b"EDID", b"MasterG\0"),
                        sub(b"FLTV", &1f32.to_bits().to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(
                    b"GLOB",
                    0x01000801,
                    0,
                    &[
                        sub(b"EDID", b"OwnG\0"),
                        sub(b"FLTV", &2f32.to_bits().to_le_bytes()),
                    ]
                    .concat(),
                ),
            ],
        ),
    ]
    .concat();
    let mut multi = open_doc(vec![
        PluginInput::from_memory("Base.esm", std::mem::take(&mut master_bytes), false),
        PluginInput::from_memory("Child.esp", child_bytes, true),
    ]);
    let ovr = multi.find_form("Base.esm", 0x800).unwrap();
    let own = multi.find_form("Child.esp", 0x801).unwrap();
    let rev = multi.revision();
    assert!(matches!(
        multi.projected_typed_scalar(&rev, ovr, GlobFltv),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert!(matches!(
        multi.set_typed_scalar(&rev, ovr, GlobFltv, Float(3.0)),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert_eq!(
        multi.projected_typed_scalar(&rev, own, GlobFltv).unwrap(),
        TypedScalar {
            bits: 2f32.to_bits(),
            value: Some(Float(2.0)),
        }
    );

    let mut d = open_scalar();
    let rev = d.revision();
    for (id, field) in [
        (0x804, GmstData),
        (0x805, GmstData),
        (0x807, KywdTnam),
        (0x808, KywdCnam),
        (0x809, GlobFltv),
        (0x800, GmstData),
        (0x801, GlobFltv),
        (0x806, GlobFltv),
    ] {
        let form = d.find_form(FILE, id).unwrap();
        assert!(matches!(
            d.projected_typed_scalar(&rev, form, field),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
    }

    let g = d.find_form(FILE, 0x800).unwrap();
    let f = d.find_form(FILE, 0x801).unwrap();
    d.batch_set_scalars(
        &rev,
        &[
            ScalarEdit {
                target: ScalarTarget::Handle(g),
                field: ScalarField::GlobFltv,
                bits: 0x7FC01234,
            },
            ScalarEdit {
                target: ScalarTarget::Handle(f),
                field: ScalarField::GmstData,
                bits: 0x7F800000,
            },
        ],
    )
    .unwrap();
    let nan_rev = d.revision();
    assert_eq!(
        d.projected_typed_scalar(&nan_rev, g, GlobFltv).unwrap(),
        TypedScalar {
            bits: 0x7FC01234,
            value: None,
        }
    );
    assert_eq!(
        d.projected_typed_scalar(&nan_rev, f, GmstData).unwrap(),
        TypedScalar {
            bits: 0x7F800000,
            value: None,
        }
    );
    assert!(matches!(
        d.set_typed_scalar(&nan_rev, g, GlobFltv, Float(1.0)),
        Err(Error::InvalidSelection(ref msg)) if msg.contains("requires finite")
    ));
    assert!(matches!(
        d.set_typed_scalar(&nan_rev, g, GlobFltv, Signed(1)),
        Err(Error::InvalidSelection(ref msg)) if msg.contains("kind mismatch")
    ));
    assert!(matches!(
        d.set_typed_scalar(&nan_rev, f, GmstData, Unsigned(1)),
        Err(Error::InvalidSelection(ref msg)) if msg.contains("kind mismatch")
    ));

    let old_handle = g;
    d.reload(
        &nan_rev,
        OpenRequest {
            plugins: vec![PluginInput::from_memory(FILE, scalar_plugin(), true)],
            discard_unsaved: true,
        },
        CancelControl::none(),
    )
    .unwrap();
    assert!(matches!(
        d.projected_typed_scalar(&d.revision(), old_handle, GlobFltv),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));

    let empty = ck_masters::empty_esp::EmptyEsp {
        destination: "Fresh.esp",
        internal_version: ck_fields::FALLOUT4_INTERNAL_VERSION,
        version_bits: 1f32.to_bits(),
        next_form_id: 0x800,
        masters: &[],
    }
    .serialize(42)
    .unwrap();
    let mut created = open_doc(vec![PluginInput::from_memory("Fresh.esp", empty, true)]);
    let new_glob = created
        .create_glob(&created.revision(), "CreatedG", 1.5)
        .unwrap();
    assert!(matches!(
        created.projected_typed_scalar(&created.revision(), new_glob, GlobFltv),
        Err(Error::Creation(ck_edit::CreateGlobError::DraftNotClean))
    ));
    assert!(matches!(
        created.set_typed_scalar(&created.revision(), new_glob, GlobFltv, Float(2.5)),
        Err(Error::Creation(ck_edit::CreateGlobError::DraftNotClean))
    ));
}
