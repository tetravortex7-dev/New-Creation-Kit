use super::*;
use ck_document::SlotCopies;

#[test]
fn batch_cli_snapshot_failures_and_verified_save_reopen() {
    let dir = ScratchDir::new("batch");
    let base = dir.path().join("Base.esm");
    let light = dir.path().join("Light.esl");
    let plugin = dir.path().join("Mod.esp");
    let fixture = mod_esp();
    fs::write(&base, base_esm()).unwrap();
    fs::write(&light, light_esl()).unwrap();
    fs::write(&plugin, &fixture.bytes).unwrap();
    let script = dir.path().join("batch.script");
    let open = format!(
        r#"open "{}" "{}" "{}""#,
        base.display(),
        light.display(),
        plugin.display()
    );
    fs::write(
        &script,
        format!(
            r#"{open}
expect_err batch-copy-slots 1:0 mod.esp:801 0:0
{open} active=Mod.esp
expect_err batch-copy-slots 2:0 mod.esp:801
expect_err batch-copy-slots 2:0 mod.esp:801 {}
expect_err batch-copy-slots 2:0 mod.esp:801 0:0 0:1
expect_err batch-copy-slots 2:0 mod.esp:801 0:
expect_err batch-copy-slots 2:0 mod.esp:801 0:1 2:4
expect_err batch-copy-slots 2:0 base.esm:820 0:0
replace 2:0 mod.esp:801 0 2
expect_err batch-copy-slots 2:0 mod.esp:801 0:0
batch-copy-slots 2:1 mod.esp:801 0:1 1:0 3:0
undo 2:2
batch-copy-slots 2:3 mod.esp:801 0:2
redo 2:3
save_as_reopen 2:4 "{}" reopened
slots mod.esp:801
"#,
            "0:0 ".repeat(257),
            dir.path().display()
        ),
    )
    .unwrap();
    let out = run_doc_script(&script);
    for reason in [
        "NoActiveFile",
        "InvalidBatchCount { requested: 0, maximum: 256 }",
        "InvalidBatchCount { requested: 257, maximum: 256 }",
        "DuplicateDestination { index: 0 }",
        "error=InvalidSelection",
        "reason=NoSlot",
        "NotActiveOwnDefinition",
        "error=StaleRevision",
    ] {
        assert!(out.contains(reason), "{out}");
    }
    assert!(out.contains(
        "edit_sequence=2 changed_destinations=3 dirty=true changes=3 undo_depth=2 redo_depth=0"
    ));
    assert!(out.contains(
        "edit_sequence=3 changed_destinations=0 dirty=true changes=1 undo_depth=1 redo_depth=1"
    ));
    assert!(out.contains("changed_slots=3 generation=3 edit_sequence=0 dirty=false"));
    assert!(out.contains("count=4 raw=[01000801,00000810,00000810,00000810]"));
    assert_eq!(fs::read(&plugin).unwrap(), fixture.bytes);
    let mut expected = fixture.bytes;
    for (i, raw) in [(0, 0x01000801u32), (1, 0x810), (3, 0x810)] {
        let pos = fixture.flst_a_slot_offsets[i];
        expected[pos..pos + 4].copy_from_slice(&raw.to_le_bytes());
    }
    assert_eq!(
        fs::read(dir.path().join("reopened/Mod.esp")).unwrap(),
        expected
    );
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_batch_refuses_master_and_copies_builtin_and_physical_snapshot() {
    let base = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let before = fs::metadata(&base).unwrap();
    let body = [0x310u32, 0x2d5, 0x80d]
        .map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .concat();
    let plugin = [
        tes4(0, 1, &[b"Fallout4.esm\0"]),
        group(b"FLST", &[record(b"FLST", 0x01000801, 0, &body)]),
    ]
    .concat();
    let mut doc = Document::new(
        DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246)
            .with_max_generations(1)
            .unwrap(),
    );
    let r = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(base.clone(), false).unwrap(),
                PluginInput::from_memory("Batch.esp", plugin, true),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    let master = doc.find_form("fallout4.esm", 0x876).unwrap();
    assert!(matches!(
        doc.batch_copy_list_slots(&r, master, SlotCopies::new(&[(0, 1)]).unwrap()),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    let form = doc.find_form("batch.esp", 0x801).unwrap();
    let s = doc.projected_slots(form).unwrap();
    assert!(s[0].target.physical().is_none() && s[1].target.physical().is_some());
    doc.batch_copy_list_slots(
        &r,
        form,
        SlotCopies::new(&[(2, 0), (0, 1), (1, 0)]).unwrap(),
    )
    .unwrap();
    assert_eq!(doc.projected_slots(form).unwrap(), [s[1], s[0], s[0]]);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));
    let after = fs::metadata(base).unwrap();
    assert_eq!(before.len(), after.len());
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
}
