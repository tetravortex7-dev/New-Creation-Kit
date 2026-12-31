use ck_document::{
    CancelControl, CatalogQuery, Command, CommandOutput, Document, DocumentConfig, Error,
    InspectorProjection, OpenRequest, Phase, PluginInput, SlotRange,
};
use std::{fs, path::PathBuf, process::Command as Process};

const EAST: &str = "East.esm";
const WEST: &str = "West.esm";
const DRAFT: &str = "Draft.esp";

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

fn fixture(name: &str, changed: bool) -> Vec<u8> {
    let child = name == DRAFT;
    let mut header = b"HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x03\x08\0\0".to_vec();
    let (tag, body) = if child {
        header.extend(b"MAST\x09\0East.esm\0DATA\x08\0\0\0\0\0\0\0\0\0");
        let ids = if changed {
            [0x802u32, 0x801]
        } else {
            [0x801, 0x802]
        };
        let mut links = vec![];
        for id in ids {
            links.extend(b"LNAM\x04\0");
            links.extend(id.to_le_bytes());
        }
        (b"FLST", record(b"FLST", 0x01000801, 0, &links))
    } else {
        header[10] = 3;
        (
            b"KYWD",
            [
                record(b"KYWD", 0x801, 0, &[]),
                record(b"KYWD", 0x802, 0, &[]),
            ]
            .concat(),
        )
    };
    let mut bytes = record(b"TES4", 0, u32::from(!child), &header);
    bytes.extend(b"GRUP");
    bytes.extend(((24 + body.len()) as u32).to_le_bytes());
    bytes.extend(tag);
    bytes.extend([0; 12]);
    bytes.extend(body);
    bytes
}

fn request(names: &[&str], changed: bool) -> OpenRequest {
    OpenRequest::new(
        names
            .iter()
            .map(|&n| PluginInput::from_memory(n, fixture(n, changed), n == DRAFT))
            .collect(),
    )
}

fn absent() -> OpenRequest {
    OpenRequest::from_paths(vec![PathBuf::from("absent-c14/not-there.esp")], None, true).unwrap()
}

fn links(doc: &Document, ids: [u32; 2]) {
    let info = doc
        .inspect_selected(&doc.revision(), SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(list) = info.projection else {
        panic!()
    };
    assert_eq!(list.slots.len(), 2);
    for (s, id) in list.slots.iter().zip(ids) {
        assert_eq!(s.target_namespace.as_str(), "east.esm");
        assert_eq!(s.target_local_id, id);
        assert_eq!(s.effective_raw, id);
    }
}

fn change(doc: &mut Document, index: usize) {
    doc.execute(Command::ReplaceListSlot {
        revision: doc.revision(),
        form: doc.find_form(DRAFT, 0x801).unwrap(),
        index,
        original_value_from: 1 - index,
    })
    .unwrap();
}

#[test]
fn direct_ordered_reload_rebinds_once_and_invalidates_old_coordinates() {
    let mut doc = Document::new(DocumentConfig::default());
    let reader = doc.reader();
    assert!(reader.current().is_none());
    assert!(matches!(
        doc.reload(&doc.revision(), absent(), CancelControl::none()),
        Err(Error::NoDocument)
    ));
    let initial = request(&[EAST, WEST, DRAFT], false);
    let open = doc.open(initial.clone(), CancelControl::none()).unwrap();
    assert_eq!(open.generation, 1);
    assert_eq!(
        open.plugins
            .iter()
            .map(|p| p.raw_name.as_str())
            .collect::<Vec<_>>(),
        [EAST, WEST, DRAFT]
    );
    let published = reader.current().unwrap();
    let old = doc.select_form(&open.revision, DRAFT, 0x801).unwrap();
    links(&doc, [0x801, 0x802]);
    let q = CatalogQuery::new().with_page_size(1);
    let cursor = doc
        .catalog_page(&open.revision, &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let mut foreign = Document::new(DocumentConfig::default());
    let alien = foreign
        .open(initial.clone(), CancelControl::none())
        .unwrap();
    assert!(matches!(
        doc.reload(&alien.revision, absent(), CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    let CommandOutput::Reloaded(next) = doc
        .execute(Command::Reload {
            revision: open.revision.clone(),
            request: request(&[WEST, EAST, DRAFT], true),
            cancel: CancelControl::none(),
        })
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        (
            next.generation,
            next.revision.edit_sequence(),
            next.form_count
        ),
        (2, 0, 5)
    );
    assert_eq!(
        next.plugins
            .iter()
            .map(|p| p.raw_name.as_str())
            .collect::<Vec<_>>(),
        [WEST, EAST, DRAFT]
    );
    assert_eq!(next.diagnostics.prepared_forms, Some(5));
    assert_eq!(next.diagnostics.link_edges, Some(2));
    assert_eq!(next.diagnostics.scope_counts.unwrap().partial_flst, 1);
    assert_eq!(
        next.diagnostics.phases_started.last(),
        Some(&Phase::Publish)
    );
    let new = reader.current().unwrap();
    assert_eq!(new.generation(), 2);
    for p in new.registry().plugins() {
        let prior = published.registry().plugin_by_key(&p.key).unwrap();
        assert!(p.revision.unwrap().0 > prior.revision.unwrap().0);
        assert!(p.source_identity.generation() > prior.source_identity.generation());
        assert_ne!(p.source_identity, prior.source_identity);
    }
    assert!(published.registry().form(old.handle()).is_ok());
    assert!(new.registry().form(old.handle()).is_err());
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.inspect_selection(&next.revision, &old, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.catalog_page(&next.revision, &q, Some(&cursor)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.reload(&open.revision, absent(), CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    doc.select_form(&next.revision, DRAFT, 0x801).unwrap();
    links(&doc, [0x802, 0x801]);
    drop(published);
    let closed = doc.close(false).unwrap();
    assert!(reader.current().is_none());
    assert!(matches!(
        doc.reload(&next.revision, absent(), CancelControl::none()),
        Err(Error::NoDocument)
    ));
    let fresh = doc.open(initial.clone(), CancelControl::none()).unwrap();
    assert_eq!(fresh.generation, 3);
    for stale in [closed, next.revision, open.revision] {
        assert!(matches!(
            doc.reload(&stale, absent(), CancelControl::none()),
            Err(Error::StaleRevision)
        ));
    }
    doc.select_form(&fresh.revision, DRAFT, 0x801).unwrap();
    links(&doc, [0x801, 0x802]);
    assert_eq!(initial, request(&[EAST, WEST, DRAFT], false));
}

#[test]
fn dirty_refusals_keep_selection_cursor_reader_and_both_stacks() {
    let mut doc = Document::new(DocumentConfig::default());
    let initial = request(&[EAST, DRAFT], false);
    let first = doc.open(initial.clone(), CancelControl::none()).unwrap();
    change(&mut doc, 0);
    change(&mut doc, 1);
    doc.execute(Command::Undo {
        revision: doc.revision(),
    })
    .unwrap();
    let rev = doc.revision();
    let selection = doc.select_form(&rev, DRAFT, 0x801).unwrap();
    let query = CatalogQuery::new().with_page_size(1);
    let cursor = doc
        .catalog_page(&rev, &query, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let status = doc.status();
    assert_eq!(
        (
            status.generation,
            status.edit_sequence,
            status.undo_depth,
            status.redo_depth
        ),
        (1, 3, 1, 1)
    );
    let order = doc.load_order().to_vec();
    let registry = doc
        .reader()
        .current()
        .unwrap()
        .registry()
        .session_generation();
    let replacement = request(&[WEST, EAST, DRAFT], true).with_discard_unsaved(true);
    for case in 0..8 {
        let err = match case {
            0 => doc
                .reload(&first.revision, absent(), CancelControl::none())
                .unwrap_err(),
            1 => doc
                .reload(
                    &rev,
                    absent().with_discard_unsaved(false),
                    CancelControl::none(),
                )
                .unwrap_err(),
            2 => doc.close(false).unwrap_err(),
            3 => doc
                .reload(
                    &rev,
                    request(&[DRAFT], false).with_discard_unsaved(true),
                    CancelControl::none(),
                )
                .unwrap_err(),
            4 => doc
                .reload(
                    &rev,
                    request(&[DRAFT, EAST], false).with_discard_unsaved(true),
                    CancelControl::none(),
                )
                .unwrap_err(),
            5 => doc
                .reload(
                    &rev,
                    replacement.clone(),
                    CancelControl::at_phase(Phase::Publish),
                )
                .unwrap_err(),
            6 => doc
                .reload(&rev, absent(), CancelControl::none())
                .unwrap_err(),
            _ => doc
                .open(initial.clone(), CancelControl::none())
                .unwrap_err(),
        };
        match (case, err) {
            (0, Error::StaleRevision)
            | (1 | 2 | 7, Error::UnsavedChanges)
            | (6, Error::SourceLoad { .. }) => {}
            (
                3,
                Error::OpenFailed {
                    phase: Phase::Masters,
                    detail,
                    ..
                },
            ) => assert!(
                detail.contains("MissingMaster")
                    && detail.contains(&format!("master_raw: {:?}", b"East.esm\0"))
            ),
            (
                4,
                Error::OpenFailed {
                    phase: Phase::Masters,
                    detail,
                    ..
                },
            ) => assert_eq!(detail, "requested order differs from master plan"),
            (
                5,
                Error::Cancelled {
                    phase: Phase::Publish,
                    diagnostics,
                },
            ) => {
                assert_eq!(diagnostics.cancelled_at, Some(Phase::Publish));
                assert_eq!(diagnostics.prepared_forms, Some(5));
                assert_eq!(diagnostics.scope_counts.unwrap().partial_flst, 1);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(doc.status(), status);
        assert_eq!(doc.load_order(), order);
        assert_eq!(
            doc.reader()
                .current()
                .unwrap()
                .registry()
                .session_generation(),
            registry
        );
        doc.check_revision(&rev).unwrap();
        assert_eq!(
            doc.current_selection().unwrap().unwrap().handle(),
            selection.handle()
        );
        assert_eq!(
            doc.catalog_page(&rev, &query, Some(&cursor))
                .unwrap()
                .rows
                .len(),
            1
        );
        links(&doc, [0x802, 0x802]);
    }
    doc.execute(Command::Redo { revision: rev }).unwrap();
    doc.select_form(&doc.revision(), DRAFT, 0x801).unwrap();
    links(&doc, [0x802, 0x801]);
    let report = doc
        .reload(&doc.revision(), replacement, CancelControl::none())
        .unwrap();
    assert_eq!(report.generation, 2);
    assert_eq!(
        (doc.undo_depth(), doc.redo_depth(), doc.is_dirty()),
        (0, 0, false)
    );
    assert_eq!(doc.status().plugin_count, 3);
    change(&mut doc, 0);
    doc.close(true).unwrap();
    assert!(doc.reader().current().is_none());
    assert_eq!(initial, request(&[EAST, DRAFT], false));
}

#[test]
fn generation_budget_and_invalid_selection_refuse_without_replacing() {
    let mut doc = Document::new(DocumentConfig::default().with_max_generations(1).unwrap());
    let inputs = request(&[EAST, DRAFT], false);
    let opened = doc.open(inputs.clone(), CancelControl::none()).unwrap();
    assert!(matches!(
        doc.reload(
            &opened.revision,
            OpenRequest::new(vec![]),
            CancelControl::none()
        ),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        doc.reload(&opened.revision, inputs, CancelControl::none()),
        Err(Error::OpenFailed {
            phase: Phase::Admission,
            ..
        })
    ));
    assert_eq!(doc.reader().current().unwrap().generation(), 1);
    doc.check_revision(&opened.revision).unwrap();
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c14-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, profile: &str, script: &str, exit: i32) -> String {
        fs::write(self.0.join("steps.txt"), script).unwrap();
        let output = Process::new(env!("CARGO_BIN_EXE_ck-cli"))
            .current_dir(&self.0)
            .args(["--profile", profile, "--document-script", "steps.txt"])
            .output()
            .unwrap();
        let out = String::from_utf8(output.stdout).unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(exit), "{out}\n{err}");
        assert_eq!(out.contains("status=complete coverage=partial"), exit == 0);
        assert_eq!(err.is_empty(), exit == 0);
        println!("{out}{err}");
        format!("{out}{err}")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn line(text: &str, n: usize, parts: &[&str]) {
    let prefix = format!("line={n} ");
    assert!(
        text.lines()
            .any(|l| l.starts_with(&prefix) && parts.iter().all(|p| l.contains(p))),
        "line {n} missing {parts:?}"
    );
}

#[test]
fn cli_revision_precedes_files_and_dirty_discard_is_explicit() {
    let scratch = Scratch::new("tokens");
    let out = scratch.run(
        "strict",
        "expect_err reload 0:0 absent.esp
new-esp Seed.esp Initial 3F800000
expect_err reload
expect_err reload bad absent.esp
expect_err reload 2:0 cancel=bad absent.esp
set-glob-fltv 1:0 seed.esp:800 40000000
expect_err reload 1:0 discard absent.esp
expect_err reload 1:1 absent.esp
expect_err close
expect_err reload 1:1 discard absent.esp
glob-fltv 1:1 seed.esp:800
close discard
reader_status
new-esp Seed.esp Initial 3F800000
expect_err reload 1:1 absent.esp
close",
        0,
    );
    line(&out, 1, &["error=NoDocument"]);
    for n in [3, 4] {
        line(&out, n, &["error=InvalidSelection"]);
    }
    for n in [5, 7, 15] {
        line(&out, n, &["error=StaleRevision"]);
    }
    for n in [8, 9] {
        line(
            &out,
            n,
            &[
                "error=UnsavedChanges",
                "retained_edit_sequence=1 retained_dirty=true retained_changes=1",
                "retained_undo_depth=1",
            ],
        );
    }
    line(&out, 10, &["error=SourceLoad", "retained_dirty=true"]);
    line(
        &out,
        11,
        &["effective_bits=40000000 pending=true dirty=true"],
    );
    line(&out, 13, &["has_view=false"]);
    line(&out, 15, &["retained_generation=2"]);
    line(&out, 16, &["cmd=close status=ok"]);
    let err = scratch.run("strict", "new-esp Seed.esp\nreload 1:1 absent.esp", 1);
    assert!(err.contains("phase=DocumentScript line=2 error=StaleRevision"));
    assert!(!err.contains("cmd=reload status=ok"));
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
}

#[cfg(target_os = "linux")]
#[test]
fn strict_linux_reload_refuses_unproven_input_and_retains_draft() {
    let scratch = Scratch::new("linux");
    let original = fixture(EAST, false);
    fs::write(scratch.0.join(EAST), &original).unwrap();
    let out = scratch.run(
        "strict",
        "new-esp Seed.esp Initial 3F800000
set-glob-fltv 1:0 seed.esp:800 40000000
expect_err reload 1:1 discard East.esm
reader_status
glob-fltv 1:1 seed.esp:800",
        0,
    );
    line(
        &out,
        3,
        &[
            "error=SourceLoad",
            "ImmutabilityUnproven",
            "NonLocalOrUnknownStorage",
            "retained_dirty=true",
            "retained_undo_depth=1",
        ],
    );
    line(&out, 4, &["has_view=true generation=1"]);
    line(&out, 5, &["effective_bits=40000000"]);
    assert_eq!(fs::read(scratch.0.join(EAST)).unwrap(), original);
}

#[cfg(windows)]
#[test]
fn windows_file_lifecycle_reorders_discards_and_reopens() {
    let scratch = Scratch::new("files");
    for name in [EAST, WEST, DRAFT] {
        fs::write(scratch.0.join(name), fixture(name, false)).unwrap();
    }
    let out = scratch.run(
        "strict",
        "open active=Draft.esp East.esm West.esm Draft.esp
replace 1:0 draft.esp:801 0 1
select draft.esp:801
catalog limit=1
expect_err reload 1:1 East.esm
expect_err reload 1:1 discard Draft.esp
expect_err reload 1:1 discard Draft.esp East.esm
expect_err reload 1:1 discard cancel=Publish West.esm East.esm Draft.esp
inspect
next
reload 1:1 discard active=Draft.esp West.esm East.esm Draft.esp
expect_err inspect
expect_err next
expect_err reload 1:1 absent.esp
inspect draft.esp:801
reload 2:0 East.esm Draft.esp
close
reader_status
open East.esm Draft.esp
expect_err reload 3:0 absent.esp
close",
        0,
    );
    line(&out, 1, &["cmd=open status=ok generation=1", "forms=5"]);
    line(&out, 5, &["error=UnsavedChanges"]);
    line(
        &out,
        6,
        &["error=OpenFailed phase=Masters", "MissingMaster"],
    );
    line(
        &out,
        7,
        &["error=OpenFailed phase=Masters", "requested order differs"],
    );
    line(
        &out,
        8,
        &[
            "error=Cancelled phase=Publish",
            "retained_generation=1 retained_edit_sequence=1 retained_dirty=true",
            "retained_undo_depth=1",
        ],
    );
    line(
        &out,
        9,
        &["index=0 raw=00000802 original_raw=00000801 modified=true"],
    );
    line(&out, 10, &["cmd=next status=ok"]);
    line(
        &out,
        11,
        &[
            "cmd=reload status=ok generation=2 edit_sequence=0",
            r#"plugins=["west.esm", "east.esm", "draft.esp"] forms=5"#,
        ],
    );
    line(&out, 12, &["error=StaleHandle"]);
    line(&out, 13, &["error=StaleCursor"]);
    line(&out, 14, &["error=StaleRevision"]);
    line(
        &out,
        15,
        &["index=0 raw=00000801 original_raw=00000801 modified=false target=east.esm:000801"],
    );
    line(
        &out,
        16,
        &[
            "cmd=reload status=ok generation=3",
            "active=None",
            "forms=3",
        ],
    );
    line(&out, 18, &["has_view=false"]);
    line(&out, 19, &["cmd=open status=ok generation=4"]);
    line(&out, 20, &["error=StaleRevision"]);
    for name in [EAST, WEST, DRAFT] {
        assert_eq!(
            fs::read(scratch.0.join(name)).unwrap(),
            fixture(name, false)
        );
    }
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 4);
}

#[test]
#[ignore = "mandatory Windows Release with verified C08 official originals and cache"]
fn installed_official_lifecycle() {
    assert!(cfg!(windows), "requires Windows");
    assert_eq!(std::env::var("NCK_C14_VERIFIED").as_deref(), Ok("official"));
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").expect("verified cache required"));
    assert!(data.is_absolute());
    let paths = [
        ("Fallout4.esm", 330776576),
        ("DLCCoast.esm", 74565260),
        ("DLCNukaWorld.esm", 64313805),
    ]
    .map(|(name, len)| {
        let path = data.join(name);
        assert_eq!(fs::metadata(&path).unwrap().len(), len);
        format!("\"{}\"", path.to_str().unwrap())
    });
    let [base, coast, nuka] = paths;
    let script = format!(
        "open {base} {coast} {nuka}
select fallout4.esm:876
catalog limit=1
expect_err reload 1:0 {coast} {nuka}
expect_err reload 1:0 {coast} {base} {nuka}
expect_err reload 1:0 cancel=Publish {base} {nuka} {coast}
reader_status
inspect
next
reload 1:0 {base} {nuka} {coast}
expect_err reload 1:0 absent.esp
expect_err inspect
expect_err next
inspect fallout4.esm:876
close
reader_status"
    );
    let out = Scratch::new("official").run("full-ck-1.11.246", &script, 0);
    line(
        &out,
        1,
        &[
            "cmd=open status=ok generation=1",
            r#"plugins=["fallout4.esm", "dlccoast.esm", "dlcnukaworld.esm"] forms=2126076"#,
            "blocked=0 diagnostics=0",
        ],
    );
    line(&out, 4, &["error=OpenFailed phase=Links", "missing base"]);
    line(
        &out,
        5,
        &["error=OpenFailed phase=Masters", "requested order differs"],
    );
    line(
        &out,
        6,
        &[
            "error=Cancelled phase=Publish",
            "retained_generation=1 retained_edit_sequence=0 retained_dirty=false",
        ],
    );
    line(&out, 7, &["has_view=true generation=1"]);
    for n in [8, 14] {
        line(&out, n, &["form=fallout4.esm:000876"]);
        line(&out,n,&["index=0 raw=0100080D original_raw=0100080D modified=false target=fallout4.esm:00080D type=GLOB"]);
    }
    line(&out, 9, &["cmd=next status=ok"]);
    line(
        &out,
        10,
        &[
            "cmd=reload status=ok generation=2 edit_sequence=0",
            r#"plugins=["fallout4.esm", "dlcnukaworld.esm", "dlccoast.esm"] forms=2126076"#,
            "blocked=0 diagnostics=0",
        ],
    );
    line(&out, 11, &["error=StaleRevision", "retained_generation=2"]);
    line(&out, 12, &["error=StaleHandle"]);
    line(&out, 13, &["error=StaleCursor"]);
    line(&out, 15, &["cmd=close status=ok generation=0"]);
    line(&out, 16, &["has_view=false"]);
}

#[test]
fn observed_reload_can_decline_each_diagnostic_before_commit() {
    use ck_io::{MemorySource, SourceGeneration};
    use ck_masters::SourceRevision;
    use ck_session::{Plugin, Progress, Session};

    let source = MemorySource::from_vec(fixture(EAST, false), SourceGeneration::new(1));
    let inputs = [Plugin {
        name: EAST.as_bytes(),
        revision: Some(SourceRevision(1)),
        source: &source,
        active: false,
    }];
    let mut writer = Session::new(2, 8 << 20);
    let view = writer.load(&inputs).unwrap();
    let reader = writer.reader();
    for stop in [
        Phase::PrepareStore,
        Phase::Strings,
        Phase::Links,
        Phase::Validate,
    ] {
        let failure = writer
            .stage_reload_observed(&view, &inputs, |event| {
                let phase = match event {
                    Progress::Begin(_) => return true,
                    Progress::Prepared(_) => Phase::PrepareStore,
                    Progress::Strings(_) => Phase::Strings,
                    Progress::Linked(_) => Phase::Links,
                    Progress::Validated(..) => Phase::Validate,
                };
                phase != stop
            })
            .err()
            .unwrap();
        assert_eq!(failure.phase, stop);
        assert_eq!(failure.detail, "cancelled at phase boundary");
        assert_eq!(reader.current().unwrap().generation(), 1);
    }
    let next = writer
        .stage_reload_observed(&view, &inputs, |_| true)
        .unwrap();
    assert_eq!(reader.current().unwrap().generation(), 1);
    assert_eq!(next.commit().unwrap().generation(), 2);
}
