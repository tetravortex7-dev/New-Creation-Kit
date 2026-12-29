use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::*;
fn minimal() -> [Vec<u8>; 4] {
    [
        sub(b"EDID", b"FactionAB\0"),
        sub(b"DATA", &[0; 4]),
        sub(b"CRVA", &[0; 20]),
        sub(b"VENV", &[0; 12]),
    ]
}
fn editable_fact(body: &[u8], flags: u32, version: u16) -> Document {
    let bytes = [
        tes4(0, 1, &[]),
        group(
            b"FACT",
            &[crate::typed_inspector_tests::record_ver(
                b"FACT", 0x801, flags, version, body,
            )],
        ),
    ]
    .concat();
    open_doc(vec![PluginInput::from_memory("Faction.esp", bytes, true)])
}

#[test]
fn fact_refuses_unproven_layouts_and_missing_targets() {
    let valid = minimal();
    let mut bad = Vec::new();
    for i in 0..4 {
        let mut parts = valid.to_vec();
        parts.remove(i);
        bad.push(parts.concat());
        let mut parts = valid.to_vec();
        parts.insert(i, valid[i].clone());
        bad.push(parts.concat());
        let mut parts = valid.clone();
        parts.swap(i, (i + 1) % 4);
        bad.push(parts.concat());
    }
    let mut edid_49 = vec![b'A'; 48];
    edid_49.push(0);
    for name in [
        b"".as_slice(),
        b"12345678\0",
        b"FactionABC",
        b"FactionA\0B\0",
        b"FactionAB\0\0",
        b"FactionA\xff\0",
        edid_49.as_slice(),
    ] {
        let mut parts = valid.clone();
        parts[0] = sub(b"EDID", name);
        bad.push(parts.concat());
    }
    for (i, tag, width) in [(1, b"DATA", 4), (2, b"CRVA", 20), (3, b"VENV", 12)] {
        for n in [width - 1, width + 1] {
            let mut parts = valid.clone();
            parts[i] = sub(tag, &vec![0; n]);
            bad.push(parts.concat());
        }
    }
    for (index, extra) in [
        (1, sub(b"XXXX", &4u32.to_le_bytes())),
        (1, sub(b"FULL", &[1; 3])),
        (1, sub(b"FULL", &[1; 37])),
        (1, sub(b"XNAM", &[0; 12]).repeat(43)),
        (1, sub(b"XNAM", &[0; 11])),
        (1, sub(b"XNAM", &[0; 13])),
        (2, sub(b"CRGR", &[0; 3])),
        (2, sub(b"CRGR", &[0; 5])),
        (3, sub(b"VEND", &[0; 3])),
        (3, sub(b"VEND", &[0; 5])),
        (3, sub(b"VENC", &[0; 3])),
        (3, sub(b"VENC", &[0; 5])),
        (3, sub(b"VEND", &[0; 4]).repeat(2)),
        (3, [sub(b"VENC", &[0; 4]), sub(b"VEND", &[0; 4])].concat()),
        (4, sub(b"PLVD", &[0; 15])),
        (4, sub(b"PLVD", &[0; 17])),
        (4, sub(b"RNAM", &[0; 4])),
        (4, vec![0]),
    ] {
        let mut parts = valid.to_vec();
        parts.insert(index, extra);
        bad.push(parts.concat());
    }
    let extended_data = [
        valid[0].clone(),
        [
            sub(b"XXXX", &4u32.to_le_bytes()),
            b"DATA\x00\x00".to_vec(),
            vec![0x11, 0x22, 0x33, 0x44],
        ]
        .concat(),
        valid[2].clone(),
        valid[3].clone(),
    ]
    .concat();
    let mut ext_doc = editable_fact(&extended_data, 0, 131);
    let ext_rev = ext_doc.revision();
    let ext_form = ext_doc.find_form("Faction.esp", 0x801).unwrap();
    let inspected = ext_doc.inspect_typed_form(&ext_rev, ext_form).unwrap();
    let TypedInspectionPayload::FactV131 { fields, .. } = inspected.payload else {
        panic!()
    };
    assert!(fields.data.unwrap().framing.extended_size);
    assert_eq!(fields.data.unwrap().raw_u32(), 0x44332211);
    assert!(matches!(
        ext_doc.projected_fact_data(&ext_rev, ext_form),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(matches!(
        ext_doc.set_fact_data(&ext_rev, ext_form, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    ext_doc.check_revision(&ext_rev).unwrap();
    assert!(!ext_doc.is_dirty());
    let mut edid_48 = vec![b'B'; 47];
    edid_48.push(0);
    for (edid, full_len) in [(b"123456789\0".as_slice(), 4), (edid_48.as_slice(), 36)] {
        let ok_body = [
            sub(b"EDID", edid),
            sub(b"FULL", &vec![b'x'; full_len]),
            sub(b"XNAM", &[0; 12]).repeat(42),
            sub(b"DATA", &[0; 4]),
            sub(b"CRGR", &[0; 4]),
            sub(b"CRVA", &[0; 20]),
            sub(b"VEND", &[0; 4]),
            sub(b"VENC", &[0; 4]),
            sub(b"VENV", &[0; 12]),
            sub(b"PLVD", &[0; 16]),
        ]
        .concat();
        let ok_doc = editable_fact(&ok_body, 0, 131);
        let ok_form = ok_doc.find_form("Faction.esp", 0x801).unwrap();
        assert_eq!(
            ok_doc
                .projected_fact_data(&ok_doc.revision(), ok_form)
                .unwrap(),
            0
        );
    }
    for (body, flags, version) in bad.into_iter().map(|b| (b, 0, 131)).chain([
        (valid.concat(), 0, 130),
        (valid.concat(), 0x400, 131),
        (
            crate::typed_inspector_regression_tests::zlib_stored_payload(&valid.concat()),
            ck_format::RECORD_FLAG_COMPRESSED,
            131,
        ),
    ]) {
        let mut doc = editable_fact(&body, flags, version);
        let form = doc.find_form("Faction.esp", 0x801).unwrap();
        let rev = doc.revision();
        assert!(matches!(
            doc.set_fact_data(&rev, form, 0),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        doc.check_revision(&rev).unwrap();
        assert!(!doc.is_dirty());
    }
}

#[test]
fn fact_history_budgets() {
    let valid = minimal();
    let mut doc = editable_fact(&valid.concat(), 0, 131);
    let form = doc.find_form("Faction.esp", 0x801).unwrap();
    let rev = doc.revision();
    doc.group_history_budget = SCALAR_HISTORY_BYTES - 1;
    assert!(matches!(
        doc.set_fact_data(&rev, form, 1),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    doc.group_history_budget += 1;
    doc.batch_replay_budget = SCALAR_REPLAY_BYTES - 1;
    assert!(matches!(
        doc.set_fact_data(&rev, form, 1),
        Err(Error::BatchReplayBudgetExceeded { .. })
    ));
    doc.batch_replay_budget += 1;
    doc.set_fact_data(&rev, form, 1).unwrap();
    let rev = doc.revision();
    doc.set_fact_data(&rev, form, 1).unwrap();
    doc.check_revision(&rev).unwrap();
    assert_eq!(doc.projected_fact_data(&rev, form).unwrap(), 1);
    let charge = ck_edit::mixed_revert_bytes_with_fact(0, 0, 0, 0, 0, 1).unwrap();
    doc.group_history_budget += charge - 1;
    assert!(matches!(
        doc.execute(Command::RevertAllChanges {
            revision: rev.clone()
        }),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    doc.group_history_budget += 1;
    doc.execute(Command::RevertAllChanges { revision: rev })
        .unwrap();
    assert!(!doc.is_dirty());
}

#[test]
fn fact_ownership_usage_and_restore() {
    let body = minimal().concat();
    let records = group(b"FACT", &[record(b"FACT", 0x801, 0, &body)]);
    for flags in [0x200, ck_format::FILE_FLAG_LOCALIZED] {
        let bytes = [tes4(flags, 1, &[]), records.clone()].concat();
        let mut doc = open_doc(vec![PluginInput::from_memory("Faction.esp", bytes, true)]);
        let form = doc.find_form("Faction.esp", 0x801).unwrap();
        assert!(matches!(
            doc.set_fact_data(&doc.revision(), form, 1),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
    }
    let mut doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(ck_format::FILE_FLAG_ESM, 1, &[]), records.clone()].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Faction.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), records].concat(),
            true,
        ),
    ]);
    let form = doc.find_form("Base.esm", 0x801).unwrap();
    assert!(matches!(
        doc.set_fact_data(&doc.revision(), form, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    let mut doc = editable_fact(&body, 0, 131);
    let form = doc.find_form("Faction.esp", 0x801).unwrap();
    doc.set_has_usage_for_test(true);
    assert!(matches!(
        doc.projected_fact_data(&doc.revision(), form),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    doc.set_has_usage_for_test(false);
    for value in [0x80000000, 0] {
        doc.set_fact_data(&doc.revision(), form, value).unwrap();
        assert_eq!(doc.is_dirty(), value != 0);
    }
    assert_eq!(doc.undo_depth(), 2);
    assert!(doc.fact_changes().is_empty());
}
