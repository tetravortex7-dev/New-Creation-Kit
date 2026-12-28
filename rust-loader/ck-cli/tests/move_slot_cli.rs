use ck_document::{
    CancelControl, Command as DocCommand, CommandOutput, Document, DocumentConfig, Error, FourCc,
    IncomingQuery, InspectorProjection, LoadProfile, OpenRequest, PendingChangesQuery, PluginInput,
    ProvenEditorIdStatus, SaveAsRequest, SlotRange, SlotTargetOrigin,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static CLI_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = CLI_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "move-slot-cli-{label}-{}-{seq}",
                std::process::id()
            ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn record(tag: &[u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        tag.as_slice(),
        &[0; 12],
        body.as_slice(),
    ]
    .concat()
}

fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x2000u32.to_le_bytes(),
    ]
    .concat();
    let mut body = sub(b"HEDR", &hedr);
    for m in masters {
        body.extend(sub(b"MAST", m));
        body.extend(sub(b"DATA", &[0; 8]));
    }
    record(b"TES4", 0, flags, &body)
}

fn base_esm() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let g1 = record(b"GLOB", 0x00000810, 0, &sub(b"EDID", b"GlobOne\0"));
    let f1 = record(
        b"FLST",
        0x00000820,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0x1, 4, &[]),
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

fn light_esl() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"LightAlpha\0"));
    [tes4(0x201, 1, &[]), group(b"KYWD", &[k1])].concat()
}

struct ModFixture {
    bytes: Vec<u8>,
    flst_a_slot_offsets: [usize; 4],
}

fn mod_esp() -> ModFixture {
    let header = tes4(0, 5, &[b"Base.esm\0", b"Light.esl\0"]);
    let own_kywd = record(b"KYWD", 0x02000809, 0, &sub(b"EDID", b"OwnKywd\0"));
    let kywd_group = group(b"KYWD", &[own_kywd]);
    let flst_a = record(
        b"FLST",
        0x02000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x01000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x02000809u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        0x02000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_dup = record(
        b"FLST",
        0x02000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let named = record(
        b"FLST",
        0x02000804,
        0,
        &[
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_a_payload_start = header.len() + kywd_group.len() + 24 + 24;
    let flst_a_slot_offsets = [
        flst_a_payload_start + 6,
        flst_a_payload_start + 16,
        flst_a_payload_start + 26,
        flst_a_payload_start + 36,
    ];
    let flst_group = group(b"FLST", &[flst_a, flst_b, flst_dup, named]);
    let bytes = [header, kywd_group, flst_group].concat();
    assert_eq!(
        &bytes[flst_a_slot_offsets[0]..flst_a_slot_offsets[0] + 4],
        &0x00000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_a_slot_offsets[1]..flst_a_slot_offsets[1] + 4],
        &0x01000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_a_slot_offsets[2]..flst_a_slot_offsets[2] + 4],
        &0x00000810u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_a_slot_offsets[3]..flst_a_slot_offsets[3] + 4],
        &0x02000809u32.to_le_bytes()
    );
    ModFixture {
        bytes,
        flst_a_slot_offsets,
    }
}

fn run_doc_script(script_path: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .arg("--document-script")
        .arg(script_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ck-cli failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn cli_move_slot_workflow_save_as_reopen_exact_byte_diff_and_original_unchanged() {
    let dir = ScratchDir::new("e2e");
    let base_path = dir.path().join("Base.esm");
    let light_path = dir.path().join("Light.esl");
    let mod_path = dir.path().join("Mod.esp");
    let fixture = mod_esp();
    fs::write(&base_path, base_esm()).unwrap();
    fs::write(&light_path, light_esl()).unwrap();
    fs::write(&mod_path, &fixture.bytes).unwrap();

    let script_path = dir.path().join("move.script");
    let script = format!(
        "\
open \"{base}\" \"{light}\" \"{modp}\" active=Mod.esp
slots mod.esp:801
replace 1:0 mod.esp:801 0 2
move-slot 1:1 mod.esp:801 0 3
move-slot 1:2 mod.esp:801 2 0
move-slot 1:3 mod.esp:801 1 2
move-slot 1:4 mod.esp:801 2 2
move-slot 1:4 mod.esp:803 0 1
expect_err move-slot 1:4 mod.esp:801 0
expect_err move-slot 1:3 mod.esp:801 0 1
expect_err move-slot 1:4 mod.esp:801 0 9
expect_err move-slot 1:4 mod.esp:804 0 1
expect_err move-slot 1:4 base.esm:820 0 1
expect_err move-slot 1:4 missing.esp:801 0 1
slots mod.esp:801
inspect 1:4 mod.esp:801
changes 1:4
incoming 1:4 light.esl:801
undo 1:4
slots mod.esp:801
redo 1:5
slots mod.esp:801
save_as 1:6 \"{ws}\" copy-only
save_as_reopen 1:6 \"{ws}\" copy-reopen
status
slots mod.esp:801
slots mod.esp:802
inspect 2:0 mod.esp:801
incoming 2:0 light.esl:801
",
        base = base_path.display(),
        light = light_path.display(),
        modp = mod_path.display(),
        ws = dir.path().display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script(&script_path);
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=1 edit_sequence=2 form=mod.esp:000801 from=0 to=3 dirty=true changes=4 undo_depth=2 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=1 edit_sequence=3 form=mod.esp:000801 from=2 to=0 dirty=true changes=2 undo_depth=3 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=1 edit_sequence=4 form=mod.esp:000801 from=1 to=2 dirty=true changes=4 undo_depth=4 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=1 edit_sequence=4 form=mod.esp:000801 from=2 to=2 dirty=true changes=4 undo_depth=4 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=1 edit_sequence=4 form=mod.esp:000803 from=0 to=1 dirty=true changes=4 undo_depth=4 redo_depth=0"
    ));
    assert!(stdout.contains("expect_err=ok error=InvalidSelection"));
    assert!(stdout.contains("expect_err=ok error=StaleRevision"));
    assert!(stdout.contains("expect_err=ok error=Edit reason=NoSlot"));
    assert!(stdout.contains("expect_err=ok error=Edit reason=IncompleteSchema"));
    assert!(stdout.contains("expect_err=ok error=Edit reason=NotActiveOwnDefinition"));
    assert!(stdout.contains("expect_err=ok error=FormNotFound"));
    assert!(stdout
        .contains("cmd=slots form=mod.esp:801 count=4 raw=[02000809,00000810,01000801,00000810]"));
    assert!(stdout
        .contains("cmd=slots form=mod.esp:801 count=4 raw=[02000809,01000801,00000810,00000810]"));
    assert!(stdout.contains("cmd=slots form=mod.esp:802 count=2 raw=[00000820,00000801]"));
    assert!(
        stdout.contains("cmd=incoming_ref source_row=")
            && stdout.contains("source=mod.esp:000801")
            && stdout.contains("slot=2 raw=01000801")
    );
    assert!(stdout.contains("cmd=save_as status=ok") && stdout.contains("changed_slots=4"));
    assert!(
        stdout.contains("cmd=save_as_reopen status=ok")
            && stdout.contains("generation=2 edit_sequence=0 dirty=false")
    );
    assert!(stdout.contains(
        "cmd=status open=true generation=2 edit_sequence=0 dirty=false changes=0 undo_depth=0"
    ));

    assert_eq!(fs::read(&mod_path).unwrap(), fixture.bytes);

    let mut expected_saved = fixture.bytes.clone();
    expected_saved[fixture.flst_a_slot_offsets[0]..fixture.flst_a_slot_offsets[0] + 4]
        .copy_from_slice(&0x02000809u32.to_le_bytes());
    expected_saved[fixture.flst_a_slot_offsets[1]..fixture.flst_a_slot_offsets[1] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_saved[fixture.flst_a_slot_offsets[2]..fixture.flst_a_slot_offsets[2] + 4]
        .copy_from_slice(&0x01000801u32.to_le_bytes());
    expected_saved[fixture.flst_a_slot_offsets[3]..fixture.flst_a_slot_offsets[3] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());

    let copy_only_bytes = fs::read(dir.path().join("copy-only").join("Mod.esp")).unwrap();
    let copy_reopen_bytes = fs::read(dir.path().join("copy-reopen").join("Mod.esp")).unwrap();
    assert_eq!(copy_only_bytes.len(), fixture.bytes.len());
    assert_eq!(copy_only_bytes, expected_saved);
    assert_eq!(copy_reopen_bytes, expected_saved);

    let diff_positions: Vec<usize> = fixture
        .bytes
        .iter()
        .zip(&copy_only_bytes)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    for pos in &diff_positions {
        let in_slot = fixture
            .flst_a_slot_offsets
            .iter()
            .any(|&off| *pos >= off && *pos < off + 4);
        assert!(in_slot);
    }
    assert!(!diff_positions.is_empty());
}

#[test]
fn cli_move_slot_readonly_exact_namespaces_and_swap_revert_interplay() {
    let dir = ScratchDir::new("ro-ns");
    let base_path = dir.path().join("Base.esm");
    let light_path = dir.path().join("Light.esl");
    let mod_path = dir.path().join("Mod.esp");
    let space_mod_path = dir.path().join(" Mod.esp");
    let eq_mod_path = dir.path().join("A=B.esp");
    let fixture = mod_esp();
    fs::write(&base_path, base_esm()).unwrap();
    fs::write(&light_path, light_esl()).unwrap();
    fs::write(&mod_path, &fixture.bytes).unwrap();
    fs::write(&space_mod_path, &fixture.bytes).unwrap();
    fs::write(&eq_mod_path, &fixture.bytes).unwrap();

    let script_path = dir.path().join("ro-ns.script");
    let script = format!(
        "\
expect_err move-slot 0:0 mod.esp:801 0 1
open \"{base}\" \"{light}\" \"{modp}\"
expect_err move-slot 1:0 mod.esp:801 0 1
open \"{base}\" \"{light}\" \"{modp}\" \"{space_modp}\" \"active= Mod.esp\"
expect_err move-slot 2:0 Mod.esp:801 0 2
move-slot 2:0 \" Mod.esp:801\" 0 2
swap-slots 2:1 \" Mod.esp:801\" 2 3
revert-form 2:2 \" Mod.esp:801\"
status
undo 2:3
redo 2:4
open \"{base}\" \"{light}\" \"{eq_modp}\" active=A=B.esp
move-slot 3:0 A=B.esp:801 3 0
slots A=B.esp:801
undo 3:1
slots A=B.esp:801
close
",
        base = base_path.display(),
        light = light_path.display(),
        modp = mod_path.display(),
        space_modp = space_mod_path.display(),
        eq_modp = eq_mod_path.display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script(&script_path);
    assert!(stdout.contains("expect_err=ok error=NoDocument"));
    assert!(stdout.contains("expect_err=ok error=Edit reason=NoActiveFile"));
    assert!(stdout.contains("expect_err=ok error=Edit reason=NotActiveOwnDefinition"));
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=2 edit_sequence=1 form= mod.esp:000801 from=0 to=2 dirty=true changes=3 undo_depth=1 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=swap-slots status=ok generation=2 edit_sequence=2 form= mod.esp:000801 index_a=2 index_b=3 dirty=true changes=4 undo_depth=2 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=revert-form status=ok generation=2 edit_sequence=3 form= mod.esp:000801 reverted_slots=4 dirty=false changes=0 undo_depth=3 redo_depth=0"
    ));
    assert!(stdout.contains(
        "cmd=move-slot status=ok generation=3 edit_sequence=1 form=a=b.esp:000801 from=3 to=0 dirty=true changes=4 undo_depth=1 redo_depth=0"
    ));
    assert!(stdout
        .contains("cmd=slots form=A=B.esp:801 count=4 raw=[02000809,00000801,01000801,00000810]"));
    assert!(stdout
        .contains("cmd=slots form=A=B.esp:801 count=4 raw=[00000801,01000801,00000810,02000809]"));
    assert!(stdout.contains("cmd=close status=ok"));
    assert_eq!(fs::read(&mod_path).unwrap(), fixture.bytes);
    assert_eq!(fs::read(&space_mod_path).unwrap(), fixture.bytes);
    assert_eq!(fs::read(&eq_mod_path).unwrap(), fixture.bytes);
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_readonly_move_mixed_builtin_and_physical_slots() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let base_meta_before = fs::metadata(&base).unwrap();
    let base_len_before = base_meta_before.len();
    let base_mtime_before = base_meta_before.modified().unwrap();

    let synthetic_esp = [
        tes4(0, 2, &[b"Fallout4.esm\0"]),
        group(
            b"FLST",
            &[
                record(
                    b"FLST",
                    0x01000801,
                    0,
                    &[
                        sub(b"LNAM", &0x00000310u32.to_le_bytes()),
                        sub(b"LNAM", &0x000002D5u32.to_le_bytes()),
                        sub(b"LNAM", &0x0000080Du32.to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(
                    b"FLST",
                    0x01000802,
                    0,
                    &[
                        sub(b"LNAM", &0x000002D5u32.to_le_bytes()),
                        sub(b"LNAM", &0x0000080Du32.to_le_bytes()),
                    ]
                    .concat(),
                ),
            ],
        ),
    ]
    .concat();

    let cfg = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246)
        .with_max_generations(1)
        .unwrap();
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(base.clone(), false).unwrap(),
                PluginInput::from_memory("MoveBuiltin.esp", synthetic_esp, true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev0 = opened.revision;
    let flst_a = doc.find_form("movebuiltin.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("movebuiltin.esp", 0x00000802).unwrap();
    let av_phys = doc.find_form("fallout4.esm", 0x000002D5).unwrap();
    let glob_phys = doc.find_form("fallout4.esm", 0x0000080D).unwrap();

    assert!(matches!(
        doc.move_list_slot_by_key(&rev0, "fallout4.esm", 0x00000876, 0, 1)
            .unwrap_err(),
        Error::Edit(ck_edit::Error::NotActiveOwnDefinition)
    ));
    assert!(matches!(
        doc.move_list_slot_by_key(&rev0, "fallout4.esm", 0x00000310, 0, 1)
            .unwrap_err(),
        Error::FormNotFound
    ));

    let CommandOutput::Edited {
        revision: rev1,
        is_dirty: dirty1,
        change_count: cnt1,
    } = doc
        .execute(DocCommand::MoveListSlot {
            revision: rev0,
            form: flst_a,
            from_index: 0,
            to_index: 2,
        })
        .unwrap()
    else {
        panic!("expected move");
    };
    assert!(dirty1 && cnt1 == 3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));

    let insp1 = doc
        .inspect_form(&rev1, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page1) = insp1.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page1.modified_slot_count, 3);
    assert!(page1.slots[0].is_modified);
    assert_eq!(page1.slots[0].original_raw, 0x00000310);
    assert_eq!(page1.slots[0].effective_raw, 0x000002D5);
    assert_eq!(page1.slots[0].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(page1.slots[0].target_handle, Some(av_phys));
    assert!(page1.slots[1].is_modified);
    assert_eq!(page1.slots[1].original_raw, 0x000002D5);
    assert_eq!(page1.slots[1].effective_raw, 0x0000080D);
    assert_eq!(page1.slots[1].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(page1.slots[1].target_handle, Some(glob_phys));
    assert_eq!(page1.slots[1].target_type, FourCc(*b"GLOB"));
    assert!(page1.slots[2].is_modified);
    assert_eq!(page1.slots[2].original_raw, 0x0000080D);
    assert_eq!(page1.slots[2].effective_raw, 0x00000310);
    assert_eq!(page1.slots[2].target_origin, SlotTargetOrigin::Builtin);
    assert_eq!(page1.slots[2].target_handle, None);
    assert_eq!(page1.slots[2].target_namespace, "fallout4.esm");
    assert_eq!(page1.slots[2].target_type, FourCc(*b"AVIF"));
    assert_eq!(
        page1.slots[2].target_editor_id,
        ProvenEditorIdStatus::BuiltinProfile("AbsorbChance")
    );

    let pending1 = doc
        .pending_changes(&rev1, &PendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!(pending1.total_changed_forms, 1);
    assert_eq!(pending1.total_changed_slots, 3);
    assert_eq!(pending1.changes[0].slot_index, 0);
    assert_eq!(pending1.changes[0].before.raw, 0x00000310);
    assert_eq!(pending1.changes[0].before.origin, SlotTargetOrigin::Builtin);
    assert_eq!(pending1.changes[0].before.handle, None);
    assert_eq!(
        pending1.changes[0].before.editor_id,
        ProvenEditorIdStatus::BuiltinProfile("AbsorbChance")
    );
    assert_eq!(pending1.changes[0].after.raw, 0x000002D5);
    assert_eq!(pending1.changes[0].after.origin, SlotTargetOrigin::Physical);
    assert_eq!(pending1.changes[0].after.handle, Some(av_phys));
    assert_eq!(pending1.changes[2].slot_index, 2);
    assert_eq!(pending1.changes[2].before.raw, 0x0000080D);
    assert_eq!(
        pending1.changes[2].before.origin,
        SlotTargetOrigin::Physical
    );
    assert_eq!(pending1.changes[2].after.raw, 0x00000310);
    assert_eq!(pending1.changes[2].after.origin, SlotTargetOrigin::Builtin);
    assert_eq!(pending1.changes[2].after.handle, None);

    let inc_glob = doc
        .incoming_references_by_key(
            &rev1,
            "fallout4.esm",
            0x0000080D,
            &IncomingQuery::new().with_source_namespace("movebuiltin.esp"),
            None,
        )
        .unwrap();
    assert!(inc_glob.exhausted);
    assert_eq!(
        inc_glob
            .references
            .iter()
            .map(|r| (
                r.source_handle,
                r.slot_index,
                r.original_raw,
                r.effective_raw,
                r.is_modified
            ))
            .collect::<Vec<_>>(),
        vec![
            (flst_a, 1, 0x000002D5, 0x0000080D, true),
            (flst_b, 1, 0x0000080D, 0x0000080D, false),
        ]
    );

    let dir = ScratchDir::new("f4-builtin");
    assert!(matches!(
        doc.save_as(
            &rev1,
            &SaveAsRequest::new(dir.path().to_path_buf(), "localized-refused"),
        )
        .unwrap_err(),
        Error::Save(ck_save::Error::Unsupported)
    ));

    let CommandOutput::Edited {
        revision: rev2,
        is_dirty: dirty2,
        change_count: cnt2,
    } = doc
        .execute(DocCommand::MoveListSlot {
            revision: rev1,
            form: flst_a,
            from_index: 2,
            to_index: 1,
        })
        .unwrap()
    else {
        panic!("expected second move");
    };
    assert!(dirty2 && cnt2 == 2);
    let insp2 = doc
        .inspect_form(&rev2, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page2) = insp2.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page2.modified_slot_count, 2);
    assert_eq!(page2.slots[0].effective_raw, 0x000002D5);
    assert_eq!(page2.slots[0].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(page2.slots[1].effective_raw, 0x00000310);
    assert_eq!(page2.slots[1].target_origin, SlotTargetOrigin::Builtin);
    assert_eq!(page2.slots[1].target_handle, None);
    assert!(!page2.slots[2].is_modified);
    assert_eq!(page2.slots[2].effective_raw, 0x0000080D);
    assert_eq!(page2.slots[2].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(page2.slots[2].target_handle, Some(glob_phys));

    let CommandOutput::Edited {
        revision: rev3,
        change_count: cnt3,
        ..
    } = doc.execute(DocCommand::Undo { revision: rev2 }).unwrap()
    else {
        panic!("expected undo 1");
    };
    assert_eq!(cnt3, 3);
    let CommandOutput::Edited {
        revision: rev4,
        is_dirty: dirty4,
        change_count: cnt4,
    } = doc.execute(DocCommand::Undo { revision: rev3 }).unwrap()
    else {
        panic!("expected undo 2");
    };
    assert!(!dirty4 && cnt4 == 0);
    let insp4 = doc
        .inspect_form(&rev4, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page4) = insp4.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page4.modified_slot_count, 0);
    assert_eq!(page4.slots[0].effective_raw, 0x00000310);
    assert_eq!(page4.slots[0].target_origin, SlotTargetOrigin::Builtin);
    assert_eq!(page4.slots[1].effective_raw, 0x000002D5);
    assert_eq!(page4.slots[1].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(page4.slots[2].effective_raw, 0x0000080D);
    assert_eq!(page4.slots[2].target_origin, SlotTargetOrigin::Physical);

    let CommandOutput::Edited {
        revision: rev5,
        change_count: cnt5,
        ..
    } = doc.execute(DocCommand::Redo { revision: rev4 }).unwrap()
    else {
        panic!("expected redo 1");
    };
    assert_eq!(cnt5, 3);
    let CommandOutput::Edited {
        revision: rev6,
        change_count: cnt6,
        ..
    } = doc.execute(DocCommand::Redo { revision: rev5 }).unwrap()
    else {
        panic!("expected redo 2");
    };
    assert_eq!(cnt6, 2);
    let insp6 = doc
        .inspect_form(&rev6, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page6) = insp6.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page6.slots[0].effective_raw, 0x000002D5);
    assert_eq!(page6.slots[0].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(page6.slots[1].effective_raw, 0x00000310);
    assert_eq!(page6.slots[1].target_origin, SlotTargetOrigin::Builtin);
    assert_eq!(page6.slots[2].effective_raw, 0x0000080D);
    assert_eq!(page6.slots[2].target_origin, SlotTargetOrigin::Physical);

    let base_meta_after = fs::metadata(&base).unwrap();
    assert_eq!(base_meta_after.len(), base_len_before);
    assert_eq!(base_meta_after.modified().unwrap(), base_mtime_before);
}

#[path = "move_slot_cli/copy_current_slot.rs"]
mod copy_current_slot;

#[path = "move_slot_cli/batch.rs"]
mod batch;
