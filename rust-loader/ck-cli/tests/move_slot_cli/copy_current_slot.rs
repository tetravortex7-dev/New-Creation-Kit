use super::*;

#[test]
fn cli_copy_current_slot_replays_and_saves_only_projected_bytes() {
    let dir = ScratchDir::new("current");
    let base = dir.path().join("Base.esm");
    let light = dir.path().join("Light.esl");
    let plugin = dir.path().join("Mod.esp");
    let fixture = mod_esp();
    fs::write(&base, base_esm()).unwrap();
    fs::write(&light, light_esl()).unwrap();
    fs::write(&plugin, &fixture.bytes).unwrap();
    let script = dir.path().join("copy.script");
    fs::write(
        &script,
        format!(
            r#"
open "{}" "{}" "{}" active=Mod.esp
replace 1:0 mod.esp:801 0 1
copy-current-slot 1:1 mod.esp:801 0 3
undo 1:2
copy-current-slot 1:3 mod.esp:801 1 0
expect_err copy-current-slot 1:3 mod.esp:801 1
expect_err copy-current-slot 1:3 mod.esp:801 -1 2
expect_err copy-current-slot 1:3 mod.esp:801 4 4
expect_err copy-current-slot 1:3 base.esm:820 0 0
redo 1:3
save_as 1:4 "{}" saved
save_as_reopen 1:4 "{}" reopened
slots mod.esp:801
"#,
            base.display(),
            light.display(),
            plugin.display(),
            dir.path().display(),
            dir.path().display()
        ),
    )
    .unwrap();
    let out = run_doc_script(&script);
    assert!(out.contains("cmd=copy-current-slot status=ok generation=1 edit_sequence=2 form=mod.esp:000801 from=0 to=3 dirty=true changes=2 undo_depth=2 redo_depth=0"));
    assert!(out.contains("from=1 to=0 dirty=true changes=1 undo_depth=1 redo_depth=1"));
    assert_eq!(
        out.matches("expect_err=ok error=InvalidSelection").count(),
        2
    );
    assert!(out.contains("error=Edit reason=NoSlot"));
    assert!(out.contains("error=Edit reason=NotActiveOwnDefinition"));
    assert!(out.contains("cmd=save_as_reopen status=ok"));
    assert!(out.contains("count=4 raw=[01000801,01000801,00000810,01000801]"));
    assert_eq!(fs::read(&plugin).unwrap(), fixture.bytes);
    fs::write(
        &script,
        format!(
            r#"open "{}" "{}" "{}"
expect_err copy-current-slot 1:0 mod.esp:801 0 0
status
"#,
            base.display(),
            light.display(),
            plugin.display()
        ),
    )
    .unwrap();
    let readonly = run_doc_script(&script);
    assert!(readonly.contains("error=Edit reason=NoActiveFile"));
    assert!(readonly.contains("edit_sequence=0 dirty=false changes=0 undo_depth=0"));
    let mut expected = fixture.bytes;
    for i in [0, 3] {
        let offset = fixture.flst_a_slot_offsets[i];
        expected[offset..offset + 4].copy_from_slice(&0x01000801u32.to_le_bytes());
    }
    for name in ["saved", "reopened"] {
        assert_eq!(
            fs::read(dir.path().join(name).join("Mod.esp")).unwrap(),
            expected
        );
    }
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_copy_current_slot_refuses_master_and_preserves_mixed_targets() {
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
    let rev = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(base.clone(), false).unwrap(),
                PluginInput::from_memory("Copy.esp", plugin, true),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    assert!(matches!(
        doc.copy_current_list_slot_by_key(&rev, "fallout4.esm", 0x876, 0, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert_eq!(doc.undo_depth(), 0);
    let form = doc.find_form("copy.esp", 0x801).unwrap();
    let slots = doc.projected_slots(form).unwrap();
    assert!(slots[0].target.physical().is_none());
    assert!(slots[1].target.physical().is_some());
    doc.copy_current_list_slot(&rev, form, 0, 2).unwrap();
    doc.copy_current_list_slot(&doc.revision(), form, 1, 0)
        .unwrap();
    doc.copy_current_list_slot(&doc.revision(), form, 2, 1)
        .unwrap();
    assert_eq!(
        doc.projected_slots(form).unwrap(),
        [slots[1], slots[0], slots[0]]
    );
    let after = fs::metadata(base).unwrap();
    assert_eq!(before.len(), after.len());
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
}
