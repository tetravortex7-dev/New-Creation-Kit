use ck_document::{
    CancelControl, Document, DocumentConfig, Error, FormTypeSummary, FourCc, IncomingQuery,
    IncomingReference, IncomingReferenceCoverage, IncomingReferencesPage, IncomingScanStatus,
    InspectorProjection, LoadProfile, OpenRequest, PluginInput, ProvenEditorIdStatus, Scope,
    SlotRange, SlotTargetOrigin, UsageEvidenceStatus, MAX_RESULT_ALLOCATION_BYTES,
};
use std::fs;
use std::mem::size_of;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static DIR_SEQ: AtomicU64 = AtomicU64::new(1);

fn q(path: &std::path::Path) -> String {
    format!("\"{}\"", path.display())
}

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn rec(tag: &[u8; 4], id: u32, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &[0; 4],
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn builtin_check_esp_bytes() -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        1u32.to_le_bytes(),
        0x802u32.to_le_bytes(),
    ]
    .concat();
    let header = rec(
        b"TES4",
        0,
        &[
            sub(b"HEDR", &hedr),
            sub(b"MAST", b"Fallout4.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    let list = rec(
        b"FLST",
        0x01000801,
        &[
            sub(b"LNAM", &0x00000310u32.to_le_bytes()),
            sub(b"LNAM", &0x000002D5u32.to_le_bytes()),
            sub(b"LNAM", &0x0000080Du32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        header.as_slice(),
        b"GRUP",
        &((24 + list.len()) as u32).to_le_bytes(),
        b"FLST",
        &[0; 12],
        list.as_slice(),
    ]
    .concat()
}

fn synthetic_benchmark_plugin(kywd_count: u32, flst_slots: usize) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        (kywd_count + 1).to_le_bytes(),
        (0x00000801 + kywd_count + 1).to_le_bytes(),
    ]
    .concat();
    let tes4 = rec(b"TES4", 0, &sub(b"HEDR", &hedr));
    let mut kywd_body = Vec::with_capacity((kywd_count as usize) * 24);
    for i in 0..kywd_count {
        kywd_body.extend(rec(b"KYWD", 0x00000801 + i, &[]));
    }
    let kywd_grup = [
        b"GRUP".as_slice(),
        &((24 + kywd_body.len()) as u32).to_le_bytes(),
        b"KYWD",
        &[0; 12],
        kywd_body.as_slice(),
    ]
    .concat();
    let mut flst_body = Vec::with_capacity(flst_slots * 10);
    for idx in 0..flst_slots {
        let target = if idx % 1024 == 0 {
            0x00000801u32
        } else {
            0x00000802u32
        };
        flst_body.extend(sub(b"LNAM", &target.to_le_bytes()));
    }
    let flst = rec(b"FLST", 0x00000801 + kywd_count, &flst_body);
    let flst_grup = [
        b"GRUP".as_slice(),
        &((24 + flst.len()) as u32).to_le_bytes(),
        b"FLST",
        &[0; 12],
        flst.as_slice(),
    ]
    .concat();
    [tes4, kywd_grup, flst_grup].concat()
}

fn page_heap_bytes(page: &IncomingReferencesPage) -> usize {
    let mut bytes = page.references.capacity() * size_of::<IncomingReference>();
    if let ProvenEditorIdStatus::Proven(s) = &page.target.editor_id {
        bytes += s.capacity();
    }
    if let FormTypeSummary::Conflicting { distinct_types, .. } = &page.target.form_type {
        bytes += distinct_types.capacity() * size_of::<FourCc>();
    }
    for r in &page.references {
        if let ProvenEditorIdStatus::Proven(s) = &r.source_editor_id {
            bytes += s.capacity();
        }
    }
    bytes
}

fn percentile(sorted: &[Duration], pct: usize) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let idx = ((sorted.len() - 1) * pct) / 100;
    sorted[idx]
}

fn independent_physical_incoming(
    doc: &Document,
    target: ck_document::FormHandle,
) -> Vec<(ck_document::FormHandle, usize, u32)> {
    let view = doc.view().unwrap();
    let reg = view.registry();
    let mut out = Vec::new();
    for (row, form) in view.forms().iter().enumerate() {
        for (slot_idx, slot) in view.slots_at(row).unwrap().iter().enumerate() {
            let Some(vh) = slot.target.physical() else {
                continue;
            };
            if reg.version(vh).unwrap().form_handle == target {
                out.push((form.handle, slot_idx, slot.raw));
            }
        }
    }
    out
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_incoming_hc_rules_and_builtin_vs_physical() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");

    let cfg = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246)
        .with_max_generations(1)
        .unwrap();
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_file(base.clone(), false).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(opened.form_count, 1_549_276);
    let rev = opened.revision;
    let hc_handle = doc.find_form("fallout4.esm", 0x00000876).unwrap();

    let expected_hc: Vec<(usize, u32)> = include_str!("ck-1.11.246.tsv")
        .lines()
        .skip(1)
        .map(|l| l.split_ascii_whitespace().collect::<Vec<_>>())
        .filter(|cols| cols.first().copied() == Some("HC_Rules"))
        .map(|cols| {
            (
                cols[1].parse::<usize>().unwrap(),
                u32::from_str_radix(cols[3], 16).unwrap(),
            )
        })
        .collect();
    assert_eq!(expected_hc.len(), 9);

    for (expected_slot, local) in expected_hc {
        let target = doc.find_form("fallout4.esm", local).unwrap();
        let oracle = independent_physical_incoming(&doc, target);
        let q = IncomingQuery::default();
        let mut cursor = None;
        let mut all = Vec::new();
        let mut page1_has_hc = false;
        let mut pages = 0usize;
        loop {
            let page = doc
                .incoming_references_by_key(&rev, "fallout4.esm", local, &q, cursor.as_ref())
                .unwrap();
            pages += 1;
            assert_eq!(
                page.coverage,
                IncomingReferenceCoverage::PartialPhysicalFlst
            );
            assert_eq!(
                page.target.scope,
                Scope::NativeOnly {
                    kind: FourCc(*b"GLOB"),
                    version: 131
                }
            );
            assert_eq!(page.target.usage, UsageEvidenceStatus::NotSupplied);
            assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
            if pages == 1 {
                page1_has_hc = page.references.iter().any(|r| {
                    r.source_handle == hc_handle
                        && r.slot_index == expected_slot
                        && r.effective_raw == (0x0100_0000 | local)
                        && !r.is_modified
                });
            }
            all.extend(
                page.references
                    .iter()
                    .map(|r| (r.source_handle, r.slot_index, r.effective_raw)),
            );
            if page.exhausted {
                assert_eq!(page.scan_status, IncomingScanStatus::Complete);
                break;
            }
            assert_eq!(page.scan_status, IncomingScanStatus::Incomplete);
            cursor = page.next_cursor;
        }
        assert!(
            page1_has_hc,
            "HC_Rules slot {expected_slot} missing on page 1 for {local:06X}"
        );
        assert_eq!(all, oracle, "canonical mismatch for {local:06X}");
    }

    doc.close(false).unwrap();

    let opened_with_esp = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(base, false).unwrap(),
                PluginInput::from_memory("BuiltinCheck.esp", builtin_check_esp_bytes(), false),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev2 = opened_with_esp.revision;
    let check_sel = doc
        .select_form(&rev2, "builtincheck.esp", 0x00000801)
        .unwrap();
    let check_info = doc
        .inspect_selection(&rev2, &check_sel, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(flst) = check_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(flst.total_slots, 3);
    assert_eq!(flst.slots[0].target_origin, SlotTargetOrigin::Builtin);
    assert_eq!(flst.slots[1].target_origin, SlotTargetOrigin::Physical);
    assert_eq!(flst.slots[2].target_origin, SlotTargetOrigin::Physical);

    assert!(matches!(
        doc.select_form(&rev2, "fallout4.esm", 0x00000310),
        Err(Error::FormNotFound)
    ));
    assert!(matches!(
        doc.incoming_references_by_key(
            &rev2,
            "fallout4.esm",
            0x00000310,
            &IncomingQuery::default(),
            None
        ),
        Err(Error::FormNotFound)
    ));

    let av_page = doc
        .incoming_references_by_key(
            &rev2,
            "fallout4.esm",
            0x000002D5,
            &IncomingQuery::new().with_source_namespace("builtincheck.esp"),
            None,
        )
        .unwrap();
    assert!(av_page.exhausted);
    assert_eq!(av_page.references.len(), 1);
    assert_eq!(av_page.references[0].source_namespace, "builtincheck.esp");
    assert_eq!(av_page.references[0].slot_index, 1);
    assert_eq!(av_page.references[0].effective_raw, 0x000002D5);

    let glob_page1 = doc
        .incoming_references_by_key(
            &rev2,
            "fallout4.esm",
            0x0000080D,
            &IncomingQuery::default(),
            None,
        )
        .unwrap();
    assert_eq!(glob_page1.scan_status, IncomingScanStatus::Incomplete);
    assert!(glob_page1.references.len() >= 2);
    assert_eq!(
        (
            glob_page1.references[0].source_namespace.as_str(),
            glob_page1.references[0].source_local_id,
            glob_page1.references[0].slot_index,
        ),
        ("builtincheck.esp", 0x00000801, 2)
    );
    assert!(glob_page1.references.iter().any(|r| {
        r.source_namespace == "fallout4.esm"
            && r.source_local_id == 0x00000876
            && r.slot_index == 0
            && r.effective_raw == 0x0100080D
    }));
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_cli_incoming_hc_rules_script() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("incoming-installed-{}-{seq}", std::process::id()));
    fs::create_dir_all(&scratch).unwrap();
    let script = scratch.join("installed-incoming.txt");
    let lines = vec![
        format!("open {}", q(&base)),
        "select fallout4.esm:00080D".into(),
        "incoming limit=100 forms=8192 slots=8192".into(),
        "incoming-next limit=100 forms=8192 slots=8192".into(),
        "expect_err incoming fallout4.esm:000310".into(),
        "status".into(),
        "close".into(),
        "expect_err incoming".into(),
    ];
    fs::write(&script, lines.join("\n")).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .args(["--profile", "full-ck-1.11.246", "--document-script"])
        .arg(&script)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&scratch);

    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        output.status.success(),
        "stdout tail:\n{}\nstderr:\n{stderr}",
        stdout
            .lines()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(stdout.contains(
        "cmd=incoming status=ok coverage=partial_physical_flst scan_status=incomplete generation=1 edit_sequence=0 target=fallout4.esm:00080D"
    ));
    assert!(stdout.contains("target_scope=NativeOnly(GLOB:v131)"));
    assert!(stdout.contains("target_usage=not_supplied"));
    assert!(stdout.contains("source=fallout4.esm:000876"));
    assert!(stdout.contains("slot=0 raw=0100080D original_raw=0100080D modified=false"));
    assert!(stdout.contains("cmd=incoming-next status=ok coverage=partial_physical_flst"));
    assert!(stdout.contains("error=FormNotFound"));
    assert!(stdout.contains(
        "cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=None plugins=[\"fallout4.esm\"] forms=1549276"
    ));
    assert!(stdout.contains("expect_err=ok error=NoDocument"));
}

#[test]
#[ignore = "opt-in synthetic incoming bounded page scan benchmark"]
fn opt_in_synthetic_incoming_bounded_page_benchmark() {
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    cfg.stage_limits.structural_bytes = 64 << 20;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Bench.esm",
                synthetic_benchmark_plugin(20_000, 16_384),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let target = doc.find_form("bench.esm", 0x00000801).unwrap();
    let q = IncomingQuery::default();
    let mut cursor = None;
    let mut samples = Vec::new();
    let mut max_result_bytes = 0usize;
    let mut max_heap_bytes = 0usize;
    let mut total_forms_scanned = 0usize;
    let mut total_slots_scanned = 0usize;
    let mut total_matches = 0usize;
    loop {
        let start = Instant::now();
        let page = doc
            .incoming_references(&rev, target, &q, cursor.as_ref())
            .unwrap();
        samples.push(start.elapsed());
        assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
        max_result_bytes = max_result_bytes.max(page.result_bytes);
        max_heap_bytes = max_heap_bytes.max(page_heap_bytes(&page));
        total_forms_scanned += page.forms_scanned;
        total_slots_scanned += page.slots_scanned;
        total_matches += page.references.len();
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    samples.sort_unstable();
    println!(
        "synthetic_incoming_bounded coverage=partial_physical_flst pages={} forms_scanned={} slots_scanned={} matches={} p50_us={} p95_us={} max_us={} max_result_bytes={} max_heap_bytes={}",
        samples.len(),
        total_forms_scanned,
        total_slots_scanned,
        total_matches,
        percentile(&samples, 50).as_micros(),
        percentile(&samples, 95).as_micros(),
        samples.last().copied().unwrap_or(Duration::ZERO).as_micros(),
        max_result_bytes,
        max_heap_bytes
    );
    assert_eq!(total_matches, 16);
    assert_eq!(total_slots_scanned, 16_384);
    assert!(max_heap_bytes <= MAX_RESULT_ALLOCATION_BYTES);
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn opt_in_installed_fallout4_incoming_bounded_page_benchmark() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let cfg = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246)
        .with_max_generations(1)
        .unwrap();
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_file(base, false).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(opened.form_count, 1_549_276);
    let rev = opened.revision;
    let target = doc.find_form("fallout4.esm", 0x0000080D).unwrap();
    let q = IncomingQuery::default();
    let mut cursor = None;
    let mut samples = Vec::with_capacity(200);
    let mut max_result_bytes = 0usize;
    let mut max_heap_bytes = 0usize;
    let mut total_forms_scanned = 0usize;
    let mut total_slots_scanned = 0usize;
    let mut total_matches = 0usize;
    for _ in 0..200 {
        let start = Instant::now();
        let page = doc
            .incoming_references(&rev, target, &q, cursor.as_ref())
            .unwrap();
        samples.push(start.elapsed());
        assert_eq!(
            page.coverage,
            IncomingReferenceCoverage::PartialPhysicalFlst
        );
        assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
        assert!(page.forms_scanned <= q.max_form_candidates);
        assert!(page.slots_scanned <= q.max_slots_scanned);
        max_result_bytes = max_result_bytes.max(page.result_bytes);
        max_heap_bytes = max_heap_bytes.max(page_heap_bytes(&page));
        total_forms_scanned += page.forms_scanned;
        total_slots_scanned += page.slots_scanned;
        total_matches += page.references.len();
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    samples.sort_unstable();
    println!(
        "installed_fallout4_incoming_bounded coverage=partial_physical_flst pages={} forms_scanned={} slots_scanned={} matches={} p50_us={} p95_us={} max_us={} max_result_bytes={} max_heap_bytes={}",
        samples.len(),
        total_forms_scanned,
        total_slots_scanned,
        total_matches,
        percentile(&samples, 50).as_micros(),
        percentile(&samples, 95).as_micros(),
        samples.last().copied().unwrap_or(Duration::ZERO).as_micros(),
        max_result_bytes,
        max_heap_bytes
    );
    assert!(total_matches >= 1);
    assert!(max_heap_bytes <= MAX_RESULT_ALLOCATION_BYTES);
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_outgoing_cli_hc_rules_and_mixed_origins() {
    let base = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!(
            "outgoing-installed-{}-{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(&scratch).unwrap();
    let plugin = scratch.join("BuiltinCheck.esp");
    fs::write(&plugin, builtin_check_esp_bytes()).unwrap();
    let script = scratch.join("outgoing.txt");
    fs::write(
        &script,
        [
            format!("open {} {}", q(&base), q(&plugin)),
            "outgoing fallout4.esm:876 limit=2".into(),
            "outgoing-next limit=7".into(),
            "outgoing builtincheck.esp:801".into(),
            "outgoing builtincheck.esp:801 origin=builtin".into(),
            "outgoing builtincheck.esp:801 origin=physical type=AVIF".into(),
            "outgoing fallout4.esm:80D".into(),
            "status".into(),
            "close".into(),
        ]
        .join("\n"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .args(["--profile", "full-ck-1.11.246", "--document-script"])
        .arg(&script)
        .output()
        .unwrap();
    fs::remove_dir_all(&scratch).unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let refs = |n: usize| {
        stdout
            .lines()
            .filter(|s| s.starts_with(&format!("line={n} cmd=outgoing_ref ")))
            .collect::<Vec<_>>()
    };
    assert_eq!(refs(2).len(), 2);
    assert_eq!(refs(3).len(), 7);
    let rows: Vec<_> = refs(2).into_iter().chain(refs(3)).collect();
    let expected: Vec<_> = include_str!("ck-1.11.246.tsv")
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|r| r[0] == "HC_Rules")
        .collect();
    assert_eq!(expected.len(), 9);
    assert_eq!(rows.len(), expected.len());
    for (row, oracle) in rows.iter().zip(expected) {
        let id = u32::from_str_radix(oracle[3], 16).unwrap();
        assert!(row
            .split_whitespace()
            .any(|token| token == format!("slot={}", oracle[1])));
        assert!(row.contains(&format!(
            "raw={:08X} modified=false origin=physical target=fallout4.esm:{id:06X}",
            0x0100_0000 | id
        )));
        assert!(row.contains("target_type=GLOB"));
        assert!(!row.contains("target_version_slot=-"));
    }
    let mixed = refs(4);
    assert_eq!(mixed.len(), 3);
    assert!(mixed[0].contains("origin=builtin target=fallout4.esm:000310"));
    assert!(mixed[0].contains("target_type=AVIF target_row=- target_version_slot=-"));
    assert!(mixed[1].contains("origin=physical target=fallout4.esm:0002D5"));
    assert!(!mixed[1].contains("target_version_slot=-"));
    assert!(mixed[2].contains("origin=physical target=fallout4.esm:00080D"));
    assert_eq!(refs(5).len(), 1);
    assert_eq!(refs(6).len(), 1);
    assert!(refs(5)[0].split_whitespace().any(|token| token == "slot=0"));
    assert!(refs(6)[0].split_whitespace().any(|token| token == "slot=1"));
    assert!(stdout.contains(
        "line=7 cmd=outgoing status=ok scan_status=unavailable coverage=NativeOnly(GLOB:v131)"
    ));
    assert!(stdout.contains(
        "line=8 cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0"
    ));
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_version_compare_real_hc_rules_with_synthetic_override() {
    let path = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let mut plugin = builtin_check_esp_bytes();
    let pos = plugin.windows(4).rposition(|s| s == b"FLST").unwrap();
    plugin[pos + 12..pos + 16].copy_from_slice(&0x876u32.to_le_bytes());
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    let rev = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_file(path, false).unwrap(),
                PluginInput::from_memory("Patch.esp", plugin, false),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    let s = doc
        .resolve_selection_by_key(&rev, "fallout4.esm", 0x876)
        .unwrap();
    let p = doc
        .compare_form_versions(
            &rev,
            &s,
            [
                ck_document::VersionSelector::Index(0),
                ck_document::VersionSelector::Index(1),
            ],
            Default::default(),
            None,
        )
        .unwrap();
    assert_eq!(p.total_versions, 2);
    assert_eq!(p.sides[0].metadata.plugin_name, "fallout4.esm");
    assert_eq!(p.sides[1].metadata.plugin_name, "patch.esp");
    let expected: Vec<_> = include_str!("ck-1.11.246.tsv")
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            (f.next() == Some("HC_Rules"))
                .then(|| u32::from_str_radix(f.nth(2).unwrap(), 16).unwrap())
        })
        .collect();
    assert_eq!(expected.len(), 9);
    assert_eq!(p.rows.len(), 9);
    for (i, (r, id)) in p.rows.iter().zip(expected).enumerate() {
        let ck_document::ComparedCell::Present(a) = &r.cells[0] else {
            panic!()
        };
        assert_eq!(r.occurrence, i as u32);
        assert_eq!(a.raw, 0x01000000 | id);
        assert!(a.mapped_key.is_none());
        assert!(a.bound_target.is_none());
        if i < 3 {
            assert_eq!(
                r.mapped_key_difference,
                ck_document::EvidenceDifference::Unknown
            );
        }
        if i >= 3 {
            assert_eq!(r.cells[1], ck_document::ComparedCell::Absent);
        }
    }
    let right = |i: usize| {
        let ck_document::ComparedCell::Present(b) = &p.rows[i].cells[1] else {
            panic!()
        };
        b
    };
    assert!(
        matches!(right(0).bound_target.as_ref().map(|b|b.target),Some(ck_session::Target::Builtin(b)) if b.numeric_id()==0x310)
    );
    assert!(matches!(
        right(1).bound_target.as_ref().map(|b| b.target),
        Some(ck_session::Target::Physical(_))
    ));
    assert_eq!(
        right(0).bound_target.as_ref().unwrap().namespace,
        "fallout4.esm"
    );
    assert_eq!(right(1).bound_target.as_ref().unwrap().local_id, 0x2d5);
    assert_eq!(right(1).mapped_key.as_ref().unwrap().1, 0x2d5);
    assert!(p.next_cursor.is_none() && !doc.is_dirty());
}
