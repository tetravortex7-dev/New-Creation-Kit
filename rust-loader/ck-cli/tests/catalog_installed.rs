use ck_document::{
    CancelControl, CatalogPage, CatalogQuery, Document, DocumentConfig, FormInspector, FourCc,
    InspectorProjection, LoadProfile, OpenRequest, PluginInput, SlotRange,
    MAX_RESULT_ALLOCATION_BYTES,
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

fn page_heap_bytes(page: &CatalogPage) -> usize {
    let mut bytes = page.rows.capacity() * size_of::<ck_document::CatalogRow>();
    for row in &page.rows {
        if let ck_document::ProvenEditorIdStatus::Proven(s) = &row.editor_id {
            bytes += s.capacity();
        }
        if let ck_document::FormTypeSummary::Conflicting { distinct_types, .. } = &row.form_type {
            bytes += distinct_types.capacity() * size_of::<FourCc>();
        }
    }
    bytes
}

fn inspector_heap_bytes(info: &FormInspector) -> usize {
    let mut bytes = info.versions.capacity() * size_of::<ck_document::VersionInspection>();
    if let ck_document::ProvenEditorIdStatus::Proven(s) = &info.editor_id {
        bytes += s.capacity();
    }
    if let ck_document::FormTypeSummary::Conflicting { distinct_types, .. } = &info.form_type {
        bytes += distinct_types.capacity() * size_of::<FourCc>();
    }
    for ver in &info.versions {
        if let ck_document::ProvenEditorIdStatus::Proven(s) = &ver.editor_id {
            bytes += s.capacity();
        }
    }
    if let InspectorProjection::PartialFormList(flst) = &info.projection {
        bytes += flst.slots.capacity() * size_of::<ck_document::ProjectedListSlot>();
        for slot in &flst.slots {
            if let ck_document::ProvenEditorIdStatus::Proven(s) = &slot.target_editor_id {
                bytes += s.capacity();
            }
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

fn synthetic_large_plugin(kywd_count: u32) -> Vec<u8> {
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
    let hedr = [
        0.95f32.to_le_bytes(),
        (kywd_count + 1).to_le_bytes(),
        (0x00000801 + kywd_count + 1).to_le_bytes(),
    ]
    .concat();
    let tes4 = rec(b"TES4", 0, &sub(b"HEDR", &hedr));
    let mut body = Vec::with_capacity((kywd_count as usize) * 24);
    for i in 0..kywd_count {
        body.extend(rec(b"KYWD", 0x00000801 + i, &[]));
    }
    let kywd_grup = [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        b"KYWD",
        &[0; 12],
        body.as_slice(),
    ]
    .concat();
    let flst = rec(
        b"FLST",
        0x00000801 + kywd_count,
        &sub(b"LNAM", &0x00000801u32.to_le_bytes()),
    );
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

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_cli_catalog_select_and_inspect_hc_rules() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("catalog-installed-{}-{seq}", std::process::id()));
    fs::create_dir_all(&scratch).unwrap();
    let script = scratch.join("installed-catalog.txt");
    let lines = vec![
        format!("open {}", q(&base)),
        "catalog limit=100".into(),
        "next limit=100".into(),
        "catalog type=FLST scope=partial_flst limit=256 candidates=8192".into(),
        "catalog edid=HC_Rules".into(),
        "select fallout4.esm:000876".into(),
        "inspect".into(),
        "select fallout4.esm:00080D".into(),
        "inspect".into(),
        "status".into(),
        "close".into(),
        "expect_err inspect".into(),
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
    assert!(stdout.contains("cmd=open status=ok generation=1 edit_sequence=0 active=None plugins=[\"fallout4.esm\"] forms=1549276 partial_flst=274"));
    assert!(stdout.contains("cmd=catalog status=ok generation=1 edit_sequence=0 total_forms=1549276 start=0 next=100 scanned=100 returned=100 cumulative=100 has_more=true edid_availability=unavailable_no_proven_edids"));
    assert!(stdout.contains("cmd=next status=ok generation=1 edit_sequence=0 total_forms=1549276 start=100 next=200 scanned=100 returned=100 cumulative=200 has_more=true edid_availability=unavailable_no_proven_edids"));
    assert!(stdout.contains("cmd=catalog status=ok generation=1 edit_sequence=0 total_forms=1549276 start=1549276 next=1549276 scanned=0 returned=0 cumulative=0 has_more=false edid_availability=unavailable_no_proven_edids"));
    assert!(stdout.contains("cmd=select status=ok generation=1 edit_sequence=0"));
    assert!(stdout.contains("form=fallout4.esm:000876 class=regular"));
    assert!(
        stdout.contains("cmd=inspect_slots total=9 offset=0 returned=9 has_more=false modified=0")
    );

    let expected_hc: Vec<Vec<&str>> = include_str!("ck-1.11.246.tsv")
        .lines()
        .skip(1)
        .map(|l| l.split_ascii_whitespace().collect::<Vec<_>>())
        .filter(|cols| cols.first().copied() == Some("HC_Rules"))
        .collect();
    assert_eq!(expected_hc.len(), 9);
    for row in expected_hc {
        let index: usize = row[1].parse().unwrap();
        let kind = row[2];
        let local = u32::from_str_radix(row[3], 16).unwrap();
        let raw = 0x0100_0000 | local;
        let expected_slot = format!(
            "cmd=inspect_slot index={index} raw={raw:08X} original_raw={raw:08X} modified=false target=fallout4.esm:{local:06X} type={kind} origin=physical edid=unavailable(opaque_record)"
        );
        assert!(
            stdout.contains(&expected_slot),
            "missing expected slot line: {expected_slot}"
        );
    }

    assert!(stdout.contains("form=fallout4.esm:00080D class=regular"));
    assert!(stdout.contains(
        "cmd=inspect_projection status=unsupported kind=native_only_opaque type=GLOB version=131"
    ));
    assert!(stdout.contains("cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=None plugins=[\"fallout4.esm\"] forms=1549276"));
    assert!(stdout.contains("expect_err=ok error=NoDocument"));
}

#[test]
#[ignore = "opt-in allocation and latency measurement"]
fn opt_in_synthetic_catalog_allocation_and_latency_measurement() {
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Bench.esm",
                synthetic_large_plugin(20_000),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let mut samples = Vec::with_capacity(200);
    let mut max_page_bytes = 0usize;
    let mut cursor = None;
    let query = CatalogQuery::new();
    for _ in 0..200 {
        let start = Instant::now();
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        samples.push(start.elapsed());
        assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
        max_page_bytes = max_page_bytes.max(page_heap_bytes(&page));
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    samples.sort_unstable();
    let p50 = percentile(&samples, 50);
    let p95 = percentile(&samples, 95);
    let sel_start = Instant::now();
    let sel = doc
        .select_form(&rev, "bench.esm", 0x00000801 + 20_000)
        .unwrap();
    let sel_elapsed = sel_start.elapsed();
    let insp_start = Instant::now();
    let info = doc
        .inspect_selection(&rev, &sel, SlotRange::default())
        .unwrap();
    let insp_elapsed = insp_start.elapsed();
    let insp_bytes = inspector_heap_bytes(&info);
    assert!(info.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    println!(
        "synthetic_catalog pages={} p50_us={} p95_us={} max_page_bytes={} select_us={} inspect_us={} inspect_bytes={}",
        samples.len(),
        p50.as_micros(),
        p95.as_micros(),
        max_page_bytes,
        sel_elapsed.as_micros(),
        insp_elapsed.as_micros(),
        insp_bytes
    );
    assert!(max_page_bytes <= (1 << 20));
    assert!(insp_bytes <= (1 << 20));
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn opt_in_installed_fallout4_catalog_allocation_and_latency_measurement() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let cfg = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246);
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_file(base, false).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(opened.form_count, 1_549_276);
    let rev = opened.revision;
    let mut samples = Vec::with_capacity(200);
    let mut max_page_bytes = 0usize;
    let mut cursor = None;
    let query = CatalogQuery::new();
    for _ in 0..200 {
        let start = Instant::now();
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        samples.push(start.elapsed());
        assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
        max_page_bytes = max_page_bytes.max(page_heap_bytes(&page));
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    samples.sort_unstable();
    let p50 = percentile(&samples, 50);
    let p95 = percentile(&samples, 95);
    let max_lat = *samples.last().unwrap_or(&Duration::ZERO);
    let sel_start = Instant::now();
    let sel = doc.select_form(&rev, "fallout4.esm", 0x00000876).unwrap();
    let sel_elapsed = sel_start.elapsed();
    let insp_start = Instant::now();
    let info = doc
        .inspect_selection(&rev, &sel, SlotRange::default())
        .unwrap();
    let insp_elapsed = insp_start.elapsed();
    let insp_bytes = inspector_heap_bytes(&info);
    assert!(info.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    println!(
        "installed_fallout4_catalog forms={} pages={} p50_us={} p95_us={} max_us={} max_page_bytes={} select_us={} inspect_us={} inspect_bytes={}",
        opened.form_count,
        samples.len(),
        p50.as_micros(),
        p95.as_micros(),
        max_lat.as_micros(),
        max_page_bytes,
        sel_elapsed.as_micros(),
        insp_elapsed.as_micros(),
        insp_bytes
    );
    assert!(max_page_bytes <= (1 << 20));
    assert!(insp_bytes <= (1 << 20));
    assert!(p95 <= Duration::from_millis(10));
}
