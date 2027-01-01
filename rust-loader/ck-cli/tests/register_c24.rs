use ck_document::{
    CancelControl, Document, DocumentConfig, Error, OpenRequest, Phase, PluginInput, SaveAsRequest,
};
use ck_edit::CreateGlobError;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const Z: &str = "Z24.esm";
const A: &str = "A24.esm";
const X: &str = "Other.esm";
const CHILD: &str = "NckC24.esp";
const EMPTY: &[u8; 42] =
    b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0";
const HEADER:&[u8;98]=b"TES4\x4a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0MAST\x08\0Z24.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x08\0A24.esm\0DATA\x08\0\0\0\0\0\0\0\0\0";
const GROUP: &[u8; 24] = b"GRUP\x48\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0";
struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c24-{label}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn input(name: &str, bytes: Vec<u8>) -> PluginInput {
    PluginInput::from_memory(name, bytes, false)
}
fn run(dir: &Path, script: &str, code: i32) -> String {
    fs::write(dir.join("commands.txt"), script).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let out = String::from_utf8(result.stdout).unwrap();
    let err = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(code), "{out}\n{err}");
    assert_eq!(out.contains("status=complete coverage=partial"), code == 0);
    assert_eq!(err.is_empty(), code == 0);
    println!("{out}{err}");
    format!("{out}{err}")
}

fn parent(name: &str) -> Vec<u8> {
    let mut b = EMPTY.to_vec();
    b[34] = 2;
    b[38] = 1;
    b.extend(GROUP);
    b.extend(b"GLOB\x18\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x08\0");
    b.extend(match name {
        Z => b"NckC24Z\0FLTV\x04\0\0\x004A",
        A => b"NckC24A\0FLTV\x04\0\0\0\xb4A",
        _ => panic!(),
    });
    assert_eq!(b.len(), 114);
    b
}
fn save(root: &Scratch, d: &mut Document, leaf: &str) -> Vec<u8> {
    let r = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), leaf))
        .unwrap();
    assert_eq!(r.changed_globs, d.status().change_count);
    fs::read(r.output).unwrap()
}
fn inputs(bytes: Vec<u8>) -> Vec<PluginInput> {
    vec![
        input(Z, parent(Z)),
        input(X, EMPTY.to_vec()),
        input(A, parent(A)),
        PluginInput::from_memory(CHILD, bytes, true),
    ]
}
fn open(plugins: Vec<PluginInput>) -> Document {
    let mut d = Document::new(Default::default());
    d.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    d
}

const OLD: &str = "Clone24";
fn record(raw: u32, name: &str, bits: u32) -> Vec<u8> {
    let mut b = b"GLOB".to_vec();
    b.extend((17 + name.len() as u32).to_le_bytes());
    b.extend([0; 4]);
    b.extend(raw.to_le_bytes());
    b.extend([0, 0, 0, 0, 131, 0, 0, 0]);
    b.extend(b"EDID");
    b.extend((1 + name.len() as u16).to_le_bytes());
    b.extend(name.as_bytes());
    b.extend(b"\0FLTV\x04\0");
    b.extend(bits.to_le_bytes());
    b
}
fn image(name: &str, second: &str) -> Vec<u8> {
    let mut b = HEADER.to_vec();
    b[22..24].copy_from_slice(&[0x96, 0x5a]);
    b[34] = 4;
    b[38] = 2;
    b.extend(GROUP);
    b.extend(record(0x02000800, name, 0x80000000));
    b.extend(record(0x01000800, "NckC24A", 0x41b40000));
    b.extend(record(0x02000801, second, 0x41340000));
    let size = (b.len() - 98) as u32;
    b[102..106].copy_from_slice(&size.to_le_bytes());
    b
}
fn files(dir: &Path) {
    for (n, b) in [
        (Z, parent(Z)),
        (A, parent(A)),
        (X, EMPTY.to_vec()),
        (CHILD, original_image()),
    ] {
        fs::write(dir.join(n), b).unwrap()
    }
}
fn original(dir: &Path) {
    for (n, b) in [
        (Z, parent(Z)),
        (A, parent(A)),
        (X, EMPTY.to_vec()),
        (CHILD, original_image()),
    ] {
        assert_eq!(fs::read(dir.join(n)).unwrap(), b)
    }
}
const START: &str = "open active=NckC24.esp Z24.esm Other.esm A24.esm NckC24.esp";
#[cfg(target_os = "linux")]
#[test]
fn linux_strict_source_refusal() {
    let root = Scratch::new("linux");
    files(&root.0);
    let out = run(
        &root.0,
        &format!("{START}\nset-glob-edid-pair 1:0 {CHILD}:800 {GROW} {CHILD}:801 {SHORT}\nsave_as 2:1 . out"),
        1,
    );
    assert!(out.contains("line=1 error=SourceLoad") && out.contains("NonLocalOrUnknownStorage"));
    original(&root.0);
    assert!(!root.0.join("out").exists());
}
fn sequence(dir: &Path) {
    files(dir);
    let out=run(dir,&format!("{START}\nexpect_err set-glob-edid-pair 1:0 {CHILD}:800 Longer24 {CHILD}:801 longer24\nexpect_err set-glob-edid-pair 1:0 {CHILD}:800 {GROW} {CHILD}:801 {SHORT} cancel=Publish\nset-glob-edid-pair 1:0 {CHILD}:800 {GROW} {CHILD}:801 {SHORT}\nundo 2:1\nredo 3:2\nsave_as 4:3 . out"),0);
    for s in [
        "raw=02000801 published=03000801 effective_bits=41340000",
        "EditorIdCollision",
        "Cancelled phase=Publish",
        "raw=02000800 published=03000800 effective_bits=80000000",
    ] {
        assert!(out.contains(s))
    }
    let fresh=run(dir,&format!("open active={CHILD} {Z} {X} {A} out/{CHILD}\ninspect-typed {CHILD}:800\ninspect-typed {A}:800\ninspect-typed {CHILD}:801\nplan-own-form 1:0"),0);
    for s in [
        GROW,
        "NckC24A",
        SHORT,
        "raw_bits=80000000",
        "raw=02000802 published=03000802",
    ] {
        assert!(fresh.contains(s), "{fresh}")
    }
    original(dir);
    assert_eq!(
        fs::read(dir.join("out").join(CHILD)).unwrap(),
        image(GROW, SHORT)
    );
    fs::remove_file(dir.join("commands.txt")).unwrap();
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows file-backed CLI")]
fn windows_fresh_process() {
    let root = Scratch::new("windows");
    sequence(&root.0)
}
#[test]
#[ignore = "requires a new absolute Windows NCK_C24_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C24_NATIVE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    sequence(&path)
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows source identity")]
fn changed_file_refuses_edit_and_save() {
    for (staged, replace) in [(false, false), (true, false), (false, true), (true, true)] {
        let scratch = Scratch::new("identity");
        let root = &scratch.0;
        files(root);
        let mut d = open(
            [Z, X, A, CHILD]
                .iter()
                .map(|&name| PluginInput::from_file(root.join(name), name == CHILD).unwrap())
                .collect(),
        );
        let edits = request(&d, GROW, SHORT);
        if staged {
            d.set_glob_edid_pair(&d.revision(), edits, CancelControl::none())
                .unwrap();
        }
        let prior = d.status();
        let path = root.join(CHILD);
        let expected = if replace {
            let stamp = fs::metadata(&path).unwrap().modified().unwrap();
            let replacement = root.join("replacement.esp");
            fs::write(&replacement, original_image()).unwrap();
            fs::OpenOptions::new()
                .write(true)
                .open(&replacement)
                .unwrap()
                .set_modified(stamp)
                .unwrap();
            fs::rename(&path, root.join("prior.esp")).unwrap();
            fs::rename(&replacement, &path).unwrap();
            assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stamp);
            assert_eq!(fs::read(root.join("prior.esp")).unwrap(), original_image());
            original_image()
        } else {
            let changed = image("Other24", AGAIN);
            fs::write(&path, &changed).unwrap();
            changed
        };
        if staged {
            assert!(matches!(
                d.save_as(&d.revision(), &SaveAsRequest::new(root.clone(), "out")),
                Err(Error::Save(ck_save::Error::Binding))
            ));
        } else {
            assert!(matches!(
                d.set_glob_edid_pair(&d.revision(), edits, CancelControl::none()),
                Err(Error::Save(ck_save::Error::Binding))
            ));
        }
        assert_eq!(d.status(), prior);
        assert_eq!(fs::read(root.join(CHILD)).unwrap(), expected);
        assert!(!root.join("out").exists());
    }
}

const AGAIN: &str = "Again24";
const GROW: &str = "LongerName24";
const SHORT: &str = "B24";
fn original_image() -> Vec<u8> {
    image(OLD, AGAIN)
}
fn request<'a>(d: &Document, a: &'a str, b: &'a str) -> [(ck_document::FormHandle, &'a str); 2] {
    [
        (d.find_form(CHILD, 0x800).unwrap(), a),
        (d.find_form(CHILD, 0x801).unwrap(), b),
    ]
}
fn check(d: &Document, names: [&str; 2], sequence: u64, changes: usize, redo: usize) {
    let r = d.revision();
    assert_eq!(
        (r.generation(), r.edit_sequence()),
        (sequence + 1, sequence)
    );
    assert_eq!(
        (
            d.is_dirty(),
            d.status().change_count,
            d.undo_depth(),
            d.redo_depth()
        ),
        (changes > 0, changes, usize::from(changes > 0), redo)
    );
    let reg = d.view().unwrap().registry();
    let p = reg.plugin(reg.active_plugin_idx().unwrap()).unwrap();
    assert_eq!((p.hedr.num_records, p.hedr.next_form_id), (4, 0x802));
    for (i, (h, name)) in request(d, names[0], names[1]).into_iter().enumerate() {
        let info = d.inspect_typed_form(&r, h).unwrap();
        assert_eq!(info.winner_raw_form_id, Some(0x02000800 + i as u32));
        let ck_document::TypedInspectionPayload::GlobV131 { fields, .. } = info.payload else {
            panic!()
        };
        assert_eq!(
            fields.edid.unwrap().raw_bytes(),
            format!("{name}\0").as_bytes()
        );
        assert_eq!(fields.fltv.unwrap().raw_bits(), [0x80000000, 0x41340000][i]);
    }
}
fn query() -> ck_document::CatalogQuery {
    ck_document::CatalogQuery {
        page_size: 1,
        ..Default::default()
    }
}
#[test]
fn both_orders_oracle_history_and_cursors() {
    for reverse in [false, true] {
        let root = Scratch::new("oracle");
        let mut d = open(inputs(original_image()));
        let r = d.revision();
        let mut pair = request(&d, GROW, SHORT);
        if reverse {
            pair.reverse();
        }
        let selection = d.select_handle(&r, pair[0].0).unwrap();
        let cursor = d
            .catalog_page(&r, &query(), None)
            .unwrap()
            .next_cursor
            .unwrap();
        let rows = d
            .set_glob_edid_pair(&r, pair, CancelControl::none())
            .unwrap();
        let names = [GROW, SHORT];
        check(&d, names, 1, 2, 0);
        assert!(d.current_selection().unwrap().is_none());
        assert!(matches!(
            d.inspect_selection(&d.revision(), &selection, Default::default()),
            Err(Error::StaleHandle)
        ));
        assert!(matches!(
            d.catalog_page(&d.revision(), &query(), Some(&cursor)),
            Err(Error::StaleCursor)
        ));
        assert!(matches!(
            d.set_glob_edid_pair(&r, pair, CancelControl::none()),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            d.set_glob_edid_pair(
                &d.revision(),
                request(&d, OLD, AGAIN),
                CancelControl::none()
            ),
            Err(Error::GlobEdid(CreateGlobError::DraftNotClean))
        ));
        let q = ck_document::AllPendingChangesQuery {
            page_size: 1,
            ..Default::default()
        };
        let mut next = None;
        for (i, row) in rows.iter().enumerate() {
            let page = d
                .all_pending_changes(&d.revision(), &q, next.as_ref())
                .unwrap();
            assert_eq!(page.total_changes, 2);
            assert!(
                matches!(&page.changes[..],[ck_document::PendingChange::GlobEdid{source}] if source.handle()==row.form)
            );
            assert!(row.changed);
            let j = i ^ usize::from(reverse);
            assert_eq!(
                (row.raw_form_id, row.published_form_id, row.bits),
                (
                    0x02000800 + j as u32,
                    0x03000800 + j as u32,
                    [0x80000000, 0x41340000][j]
                )
            );
            if i == 0 {
                next = Some(page.next_cursor.unwrap())
            } else {
                assert!(page.next_cursor.is_none())
            }
        }
        let expected = image(GROW, SHORT);
        assert_eq!(save(&root, &mut d, "pair"), expected);
        let status = d.status();
        assert!(d
            .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "pair"))
            .is_err());
        assert_eq!(d.status(), status);
        assert_eq!(fs::read(root.0.join("pair").join(CHILD)).unwrap(), expected);
        let selected = d.select_handle(&d.revision(), rows[0].form).unwrap();
        assert_eq!(d.undo_steps(&d.revision(), 1).unwrap().change_count, 0);
        check(&d, [OLD, AGAIN], 2, 0, 1);
        assert!(matches!(
            d.inspect_selection(&d.revision(), &selected, Default::default()),
            Err(Error::StaleHandle)
        ));
        assert!(matches!(
            d.all_pending_changes(&d.revision(), &q, next.as_ref()),
            Err(Error::StaleCursor)
        ));
        assert_eq!(save(&root, &mut d, "undo"), original_image());
        let selected = d.select_form(&d.revision(), CHILD, 0x801).unwrap();
        let cursor = d
            .catalog_page(&d.revision(), &query(), None)
            .unwrap()
            .next_cursor
            .unwrap();
        assert_eq!(d.redo_steps(&d.revision(), 1).unwrap().change_count, 2);
        check(&d, names, 3, 2, 0);
        assert!(matches!(
            d.inspect_selection(&d.revision(), &selected, Default::default()),
            Err(Error::StaleHandle)
        ));
        assert!(matches!(
            d.catalog_page(&d.revision(), &query(), Some(&cursor)),
            Err(Error::StaleCursor)
        ));
        let bytes = save(&root, &mut d, "redo");
        assert_eq!(bytes, expected);
        check(&open(inputs(bytes)), names, 0, 0, 0);
    }
}
#[test]
fn refusals_and_noop_keep_redo_selection_cursor() {
    let mut d = open(inputs(original_image()));
    let foreign = open(inputs(original_image()));
    let prior = request(&d, GROW, SHORT);
    d.set_glob_edid_pair(&d.revision(), prior, CancelControl::none())
        .unwrap();
    d.undo_steps(&d.revision(), 1).unwrap();
    let r = d.revision();
    let [(a, _), (b, _)] = request(&d, GROW, SHORT);
    d.select_handle(&r, b).unwrap();
    let before = d.status();
    let cursor = d
        .catalog_page(&r, &query(), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let none = CancelControl::none();
    assert!(matches!(
        d.set_glob_edid_pair(&foreign.revision(), request(&d, GROW, SHORT), none.clone()),
        Err(Error::StaleRevision)
    ));
    for h in [prior[0].0, foreign.find_form(CHILD, 0x800).unwrap()] {
        for pair in [[(h, GROW), (b, SHORT)], [(a, GROW), (h, SHORT)]] {
            assert!(matches!(
                d.set_glob_edid_pair(&r, pair, none.clone()),
                Err(Error::StaleHandle)
            ));
        }
    }
    for h in [
        a,
        d.find_form(Z, 0x800).unwrap(),
        d.find_form(A, 0x800).unwrap(),
    ] {
        assert!(matches!(
            d.set_glob_edid_pair(&r, [(a, GROW), (h, SHORT)], none.clone()),
            Err(Error::GlobEdid(CreateGlobError::Binding))
        ));
    }
    for invalid in ["", "Bad-Name", "a b", "A\0B", "Ä", &"a".repeat(256)] {
        for names in [(GROW, invalid), (invalid, SHORT)] {
            assert!(matches!(
                d.set_glob_edid_pair(&r, request(&d, names.0, names.1), none.clone()),
                Err(Error::GlobEdid(CreateGlobError::Edid(
                    ck_fields::GlobEdidError::InvalidReplacement
                )))
            ));
        }
    }
    for (x, y) in [
        (AGAIN, OLD),
        ("again24", SHORT),
        (GROW, "CLONE24"),
        ("Same", "same"),
        ("NckC24A", SHORT),
        (GROW, "nckc24z"),
    ] {
        assert!(matches!(
            d.set_glob_edid_pair(&r, request(&d, x, y), none.clone()),
            Err(Error::GlobEdid(CreateGlobError::EditorIdCollision))
        ));
    }
    for (x, y) in [(OLD, AGAIN), (GROW, SHORT), (OLD, SHORT)] {
        assert!(matches!(
            d.set_glob_edid_pair(
                &r,
                request(&d, x, y),
                CancelControl::at_phase(Phase::Publish)
            ),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
    }
    let rows = d
        .set_glob_edid_pair(&r, request(&d, OLD, AGAIN), none.clone())
        .unwrap();
    assert_eq!(
        rows.map(|row| (row.form, row.changed)),
        [(a, false), (b, false)]
    );
    assert_eq!(d.status(), before);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), b);
    d.catalog_page(&r, &query(), Some(&cursor)).unwrap();
    assert_eq!(
        save(&Scratch::new("before"), &mut d, "prior"),
        original_image()
    );
    d.redo_steps(&r, 1).unwrap();
    check(&d, [GROW, SHORT], 3, 2, 0);
}
#[test]
fn half_noop_and_case_changes() {
    for (x, y, i) in [(OLD, "aGAIN24", 1), ("cLONE24", AGAIN, 0)] {
        let mut d = open(inputs(original_image()));
        let rows = d
            .set_glob_edid_pair(&d.revision(), request(&d, x, y), CancelControl::none())
            .unwrap();
        assert!(rows[i].changed && !rows[1 - i].changed);
        check(&d, [x, y], 1, 1, 0);
        let page = d
            .all_pending_changes(&d.revision(), &Default::default(), None)
            .unwrap();
        assert!(
            matches!(&page.changes[..],[ck_document::PendingChange::GlobEdid{source}] if source.handle()==rows[i].form)
        );
        assert_eq!(save(&Scratch::new("half"), &mut d, "half"), image(x, y));
        d.undo_steps(&d.revision(), 1).unwrap();
        check(&d, [OLD, AGAIN], 2, 0, 1);
        d.redo_steps(&d.revision(), 1).unwrap();
        check(&d, [x, y], 3, 1, 0);
    }
}
#[test]
fn exact_aggregate_budget_and_history_limit() {
    let total = (270 + original_image().len() + image(GROW, SHORT).len()) as u64;
    for (budget, history) in [(total - 1, 1), (total, 0), (total, 1)] {
        let mut d = Document::new(DocumentConfig {
            source_budget: budget,
            history_limit: history,
            ..Default::default()
        });
        d.open(
            OpenRequest::new(inputs(original_image())),
            CancelControl::none(),
        )
        .unwrap();
        let r = d.revision();
        let before = d.status();
        let result = d.set_glob_edid_pair(&r, request(&d, GROW, SHORT), CancelControl::none());
        if history == 0 {
            assert!(matches!(
                result,
                Err(Error::Edit(ck_edit::Error::HistoryLimit))
            ));
        } else if budget < total {
            assert!(matches!(
                result,
                Err(Error::GlobEdid(CreateGlobError::Limit))
            ));
        } else {
            result.unwrap();
            check(&d, [GROW, SHORT], 1, 2, 0);
            d.undo_steps(&d.revision(), 1).unwrap();
            d.redo_steps(&d.revision(), 1).unwrap();
            check(&d, [GROW, SHORT], 3, 2, 0);
            continue;
        }
        assert_eq!(before, d.status());
        check(&d, [OLD, AGAIN], 0, 0, 0);
    }
}
#[test]
fn final_size_ceiling_in_both_orders() {
    let build = |a: &str, b: &str| {
        let mut bytes = image(a, b);
        bytes[34] = 6;
        bytes[38] = 4;
        bytes.extend(record(0x02000802, &"C".repeat(214), 1f32.to_bits()));
        bytes.extend(record(0x02000803, &"D".repeat(214), 2f32.to_bits()));
        let size = (bytes.len() - 98) as u32;
        bytes[102..106].copy_from_slice(&size.to_le_bytes());
        bytes
    };
    let a = "Q".repeat(255);
    let b = "Y".repeat(255);
    for reverse in [true, false] {
        let mut d = open(inputs(build(OLD, &b)));
        let before = d.status();
        for name in ["BBBBBBBB", "BBBBBBB"] {
            let mut requests = request(&d, &a, name);
            if reverse {
                requests.reverse();
            }
            let result = d.set_glob_edid_pair(&d.revision(), requests, CancelControl::none());
            if name.len() == 8 {
                assert!(matches!(
                    result,
                    Err(Error::GlobEdid(CreateGlobError::Limit))
                ));
                assert_eq!(d.status(), before);
            } else {
                result.unwrap();
                assert_eq!(build(&a, name).len(), 1024);
                assert_eq!(
                    save(&Scratch::new("limit"), &mut d, "exact"),
                    build(&a, name)
                );
            }
        }
    }
}
#[test]
fn noncanonical_or_malformed() {
    for (offset, value) in [
        (34, 3),
        (38, 4),
        (110, 1),
        (142, 130),
        (238, 130),
        (242, b'X'),
        (248, 255),
        (255, 1),
        (256, b'Q'),
    ] {
        let mut bytes = original_image();
        bytes[offset] = value;
        let mut d = Document::new(Default::default());
        if d.open(OpenRequest::new(inputs(bytes)), CancelControl::none())
            .is_err()
        {
            continue;
        }
        let before = d.status();
        assert!(
            matches!(
                d.set_glob_edid_pair(
                    &d.revision(),
                    request(&d, GROW, SHORT),
                    CancelControl::none()
                ),
                Err(Error::GlobEdid(_))
            ),
            "offset {offset}"
        );
        assert_eq!(before, d.status());
    }
    let mut bytes = original_image();
    bytes.pop();
    let mut d = Document::new(Default::default());
    assert!(d
        .open(OpenRequest::new(inputs(bytes)), CancelControl::none())
        .is_err());
}
#[test]
fn actual_cli_rejects_duplicate_in_memory() {
    let root = Scratch::new("duplicate");
    let out=run(&root.0,"new-esp Probe.esp Old 80000000\nexpect_err set-glob-edid-pair 1:0 Probe.esp:800 One Probe.esp:800 Two\nstatus\nvalidate-glob 1:0 Probe.esp:800 Old 80000000",0);
    assert!(
        out.contains("error=GlobEdid reason=Binding")
            && out.contains("dirty=false changes=0 undo_depth=0"),
        "{out}"
    );
}

#[test]
fn combined_growth_refuses_after_undo_and_preserves_lease() {
    let longer = "SecondLong24";
    let total = 270 + original_image().len() + image(GROW, longer).len();
    let mut d = Document::new(DocumentConfig {
        source_budget: (total - 1) as u64,
        ..Default::default()
    });
    d.open(
        OpenRequest::new(inputs(original_image())),
        CancelControl::none(),
    )
    .unwrap();
    d.set_glob_edid_pair(
        &d.revision(),
        request(&d, GROW, SHORT),
        CancelControl::none(),
    )
    .unwrap();
    d.undo_steps(&d.revision(), 1).unwrap();
    let r = d.revision();
    let pair = request(&d, GROW, longer);
    d.select_handle(&r, pair[1].0).unwrap();
    let prior = d.status();
    let lease = d.reserve_own_form(&r).unwrap();
    assert!(matches!(
        d.set_glob_edid_pair(&r, pair, CancelControl::none()),
        Err(Error::GlobEdid(CreateGlobError::Reserved))
    ));
    d.validate_own_form(&lease).unwrap();
    d.cancel_own_form(lease).unwrap();
    assert!(matches!(
        d.set_glob_edid_pair(&r, pair, CancelControl::none()),
        Err(Error::GlobEdid(CreateGlobError::Limit))
    ));
    assert_eq!(d.status(), prior);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), pair[1].0);
    check(&d, [OLD, AGAIN], 2, 0, 1);
    d.redo_steps(&r, 1).unwrap();
    check(&d, [GROW, SHORT], 3, 2, 0);
}
