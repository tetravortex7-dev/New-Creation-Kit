use ck_document::{
    CancelControl, Document, DocumentConfig, Error, OpenRequest, Phase, PluginInput, SaveAsRequest,
};
use ck_edit::CreateGlobError;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const Z: &str = "Z22.esm";
const A: &str = "A22.esm";
const X: &str = "Other.esm";
const CHILD: &str = "NckC22.esp";
const EMPTY: &[u8; 42] =
    b"TES4\x12\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0";
const HEADER:&[u8;98]=b"TES4\x4a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0MAST\x08\0Z22.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x08\0A22.esm\0DATA\x08\0\0\0\0\0\0\0\0\0";
const GROUP: &[u8; 24] = b"GRUP\x48\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0";
const DUP: &[u8; 48] =
    b"GLOB\x18\0\0\0\0\0\0\0\0\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x08\0Clone22\0FLTV\x04\0\0\x004A";
const OVER: &[u8; 48] =
    b"GLOB\x18\0\0\0\0\0\0\0\0\x08\0\x01\0\0\0\0\x83\0\0\0EDID\x08\0NckC22A\0FLTV\x04\0\0\0\xb4A";
const THIRD: &[u8; 48] =
    b"GLOB\x18\0\0\0\0\0\0\0\x01\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x08\0Again22\0FLTV\x04\0\0\x004A";
const HASHES: [&str; 10] = [
    "221b363091c187e93b1d7ea80fec93458abecaf459b02db432ddc0a9704ffb0e",
    "e37ef59444736119bcdbfbe4b2cd7dfba53ebd2fd55c25f6da2fb36436963da7",
    "42e9f735d0ba4210769aa026fbb18d7da6737ff7a2193e94a48e97093ed5f578",
    "1c2516112c9d74d036ab66a2ced6729a4bf808639a2696c532c83d9589dfa296",
    "3fd7a2f753e383774a3d9732f1de8633bd1f8d0d1e860ab15236c85cba1637e8",
    "042805f838498f85a30a7658e16b667c068963b47270a4907090357e5d6aa784",
    "ca98f86a85da86099f3707bcb465354310eeb38c6aec62e17a52182f580c028a",
    "9fdfa52a937b7eaa6dde8370d8086417fb05ddf6bd6fd66bb6cf63bd64a3227b",
    "3813d76f489f21e6b6fc27f18c8920828a9b046ac713d5b5c0a308bc7cf6ea07",
    "c9f80b27ddde1de4c165f0fe8ca5ef667ceb02e257f2e9ef4a27eaef04a91c31",
];
struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nck-c22-{label}-{}", std::process::id()));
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

#[path = "../../ck-document/src/test_sha256.rs"]
mod hash;
fn parent(name: &str) -> Vec<u8> {
    let mut b = EMPTY.to_vec();
    b[34] = 2;
    b[38] = 1;
    b.extend(GROUP);
    b.extend(b"GLOB\x18\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x08\0");
    b.extend(match name {
        Z => b"NckC22Z\0FLTV\x04\0\0\x004A",
        A => b"NckC22A\0FLTV\x04\0\0\0\xb4A",
        _ => panic!(),
    });
    assert_eq!(b.len(), 114);
    assert_eq!(hash::sha256_hex(&b), HASHES[usize::from(name == A)]);
    b
}
fn image(rows: &[&[u8; 48]]) -> Vec<u8> {
    let mut b = HEADER.to_vec();
    if !rows.is_empty() {
        b[34] = rows.len() as u8 + 1;
        b[38] = rows.iter().filter(|r| r[15] == 2).count() as u8;
        b.extend(GROUP);
        b[102] = (24 + 48 * rows.len()) as u8;
        for r in rows {
            b.extend(*r)
        }
    }
    b
}
fn save(root: &Scratch, d: &mut Document, leaf: &str) -> Vec<u8> {
    let r = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), leaf))
        .unwrap();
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
fn validate(d: &Document, rows: &[&[u8; 48]]) {
    let own = rows.iter().filter(|r| r[15] == 2).count();
    assert_eq!(d.status().form_count, 2 + own);
    let reg = d.view().unwrap().registry();
    let active = reg.plugin(reg.active_plugin_idx().unwrap()).unwrap();
    assert_eq!(active.hedr.next_form_id, 0x800 + own as u32);
    assert_eq!(
        active.hedr.num_records,
        if rows.is_empty() {
            0
        } else {
            1 + rows.len() as u32
        }
    );
    assert_eq!(active.all_groups.len(), usize::from(!rows.is_empty()));
    assert_eq!(active.versions.len(), rows.len());
    for (&id, r) in active.versions.iter().zip(rows) {
        let v = reg.version(id).unwrap();
        let raw = u32::from_le_bytes(r[12..16].try_into().unwrap());
        assert_eq!(v.raw_form_id(), raw);
        let owner = if r[15] == 2 { CHILD } else { A };
        assert_eq!(d.find_form(owner, raw & 0xffffff), Some(v.form_handle));
        assert_eq!(
            reg.form(v.form_handle).unwrap().versions.len(),
            if owner == A { 2 } else { 1 }
        );
        let ck_document::TypedInspectionPayload::GlobV131 { fields, .. } = d
            .inspect_typed_form(&d.revision(), v.form_handle)
            .unwrap()
            .payload
        else {
            panic!()
        };
        assert_eq!(fields.edid.unwrap().raw_bytes(), &r[30..38]);
        assert_eq!(fields.fltv.unwrap().raw_bytes(), r[44..]);
    }
}
fn sequence(reverse: bool) {
    let root = Scratch::new(if reverse { "reverse" } else { "forward" });
    let mut pool = inputs(vec![]);
    pool.pop();
    let pool = open(pool);
    let init = pool
        .initialize_esp(
            &pool.revision(),
            CHILD,
            &[Z, A],
            &SaveAsRequest::new(root.0.clone(), "init"),
            CancelControl::none(),
        )
        .unwrap();
    let mut bytes = fs::read(&init.output).unwrap();
    assert_eq!(bytes, HEADER);
    assert_eq!(hash::sha256_hex(&bytes), HASHES[2]);
    let order = if reverse {
        [OVER, DUP, THIRD]
    } else {
        [DUP, OVER, THIRD]
    };
    for (i, &row) in order.iter().enumerate() {
        let mut d = open(inputs(bytes.clone()));
        validate(&d, &order[..i]);
        let r = d.revision();
        let from = d
            .select_form(&r, if row == OVER { A } else { Z }, 0x800)
            .unwrap()
            .handle();
        let prior = d.status();
        let apply = |d: &mut Document, c| {
            if row == OVER {
                d.override_glob(&r, from, c)
            } else {
                d.duplicate_glob(&r, from, if row == DUP { "Clone22" } else { "Again22" }, c)
            }
        };
        assert!(matches!(
            apply(&mut d, CancelControl::at_phase(Phase::Publish)),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
        assert_eq!(d.status(), prior);
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), from);
        let change = apply(&mut d, CancelControl::none()).unwrap();
        let raw = u32::from_le_bytes(row[12..16].try_into().unwrap());
        assert_eq!(
            (change.raw_form_id, change.published_form_id),
            (raw, raw + 0x1000000)
        );
        assert_eq!(
            change.bits,
            u32::from_le_bytes(row[44..].try_into().unwrap())
        );
        assert!(matches!(
            apply(&mut d, CancelControl::none()),
            Err(Error::StaleRevision)
        ));
        assert!(d.current_selection().unwrap().is_none());
        validate(&d, &order[..=i]);
        d.undo_steps(&d.revision(), 1).unwrap();
        validate(&d, &order[..i]);
        assert_eq!(save(&root, &mut d, &format!("undo{i}")), bytes);
        d.redo_steps(&d.revision(), 1).unwrap();
        validate(&d, &order[..=i]);
        assert_eq!((d.generation(), d.revision().edit_sequence()), (4, 3));
        let saved = d.status();
        let leaf = format!("step{i}");
        let dest = SaveAsRequest::new(root.0.clone(), &leaf);
        assert!(matches!(
            d.save_as_cancellable(
                &d.revision(),
                &dest,
                CancelControl::at_phase(Phase::Publish)
            ),
            Err(Error::Save(ck_save::Error::Cancelled))
        ));
        assert!(!root.0.join(&leaf).exists());
        bytes = save(&root, &mut d, &leaf);
        assert_eq!(bytes, image(&order[..=i]));
        assert_eq!(
            hash::sha256_hex(&bytes),
            HASHES[3 + i + 3 * usize::from(reverse)]
        );
        assert!(matches!(
            d.save_as(&d.revision(), &dest),
            Err(Error::Save(ck_save::Error::Io(_)))
        ));
        assert_eq!(d.status(), saved);
        assert_eq!(fs::read(root.0.join(leaf).join(CHILD)).unwrap(), bytes);
        assert_eq!(fs::read(&init.output).unwrap(), HEADER);
    }
    validate(&open(inputs(bytes)), &order)
}
#[test]
fn duplicate_then_override_then_third_duplicate() {
    sequence(false)
}
#[test]
fn override_then_duplicate_then_third_duplicate() {
    sequence(true)
}

#[test]
fn one_master_keeps_opaque_header_and_signed_zero() {
    let mut first = HEADER[..70].to_vec();
    first[4] = 46;
    first[22..24].copy_from_slice(&[0x96, 0x5a]);
    let mut p = parent(Z);
    p[110..].copy_from_slice(&0x80000000u32.to_le_bytes());
    first[34] = 2;
    first[38] = 1;
    first.extend(GROUP);
    first.extend(DUP);
    first[109] = 1;
    first[138..].copy_from_slice(&0x80000000u32.to_le_bytes());
    let mut d = open(vec![
        input(Z, p.clone()),
        PluginInput::from_memory(CHILD, first.clone(), true),
    ]);
    let z = d.find_form(Z, 0x800).unwrap();
    let out = d
        .override_glob(&d.revision(), z, CancelControl::none())
        .unwrap();
    assert_eq!(
        (out.raw_form_id, out.published_form_id, out.bits),
        (0x800, 0x800, 0x80000000)
    );
    first[34] = 3;
    first[74] = 120;
    first.extend(&p[66..]);
    assert_eq!(save(&Scratch::new("one"), &mut d, "one"), first);
}
#[test]
fn overridden_sources_and_case_collisions_preserve_selection() {
    let mut d = open(inputs(image(&[DUP, OVER])));
    let r = d.revision();
    let a = d.select_form(&r, A, 0x800).unwrap().handle();
    let z = d.find_form(Z, 0x800).unwrap();
    let prior = d.status();
    assert!(matches!(
        d.override_glob(&r, a, CancelControl::none()),
        Err(Error::Creation(CreateGlobError::UnsupportedLayout))
    ));
    assert!(d
        .duplicate_glob(&r, a, "Other", CancelControl::none())
        .is_err());
    for name in ["cLoNe22", "nckc22a", "NCKC22Z"] {
        assert!(matches!(
            d.duplicate_glob(&r, z, name, CancelControl::none()),
            Err(Error::Creation(CreateGlobError::EditorIdCollision))
        ));
    }
    let own = d.find_form(CHILD, 0x800).unwrap();
    assert!(matches!(
        d.duplicate_glob(&r, own, "Other", CancelControl::none()),
        Err(Error::Creation(CreateGlobError::Binding))
    ));
    assert_eq!(d.status(), prior);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), a);
    d.check_revision(&r).unwrap();
    assert_eq!(
        save(&Scratch::new("refuse"), &mut d, "unchanged"),
        image(&[DUP, OVER])
    );
}
fn reject(plugins: Vec<PluginInput>) {
    let mut d = Document::new(Default::default());
    if d.open(OpenRequest::new(plugins), CancelControl::none())
        .is_err()
    {
        assert!(!d.is_open());
        return;
    }
    let prior = d.status();
    let r = d.revision();
    let from = d.find_form(Z, 0x800).unwrap();
    assert!(d
        .duplicate_glob(&r, from, "Next", CancelControl::none())
        .is_err());
    assert_eq!(d.status(), prior);
    d.check_revision(&r).unwrap();
    assert_eq!((d.undo_depth(), d.redo_depth()), (0, 0));
}
#[test]
fn malformed_counts_groups_record_shapes_ownership_and_cursor() {
    for (offset, value) in [
        (34, 1),
        (34, 3),
        (38, 0),
        (38, 2),
        (69, 1),
        (102, 71),
        (106, b'X'),
        (110, 1),
        (114, 1),
        (126, 23),
        (130, 32),
        (132, 4),
        (134, 1),
        (137, 3),
        (142, 130),
        (144, 1),
        (152, b'!'),
        (160, b'X'),
    ] {
        let mut b = image(&[DUP]);
        b[offset] = value;
        reject(inputs(b))
    }
    let mut duplicate = image(&[DUP]);
    duplicate.extend(GROUP);
    duplicate.extend(THIRD);
    duplicate[34] = 4;
    duplicate[38] = 2;
    reject(inputs(duplicate));
    let mut nested = image(&[DUP]);
    nested.splice(122..122, GROUP.iter().copied());
    nested[34] = 3;
    nested[102] = 96;
    reject(inputs(nested));
    let mut unknown = image(&[DUP]);
    unknown.extend(b"ZZZZ\x01\0X");
    unknown[102] += 7;
    unknown[126] += 7;
    reject(inputs(unknown));
    let mut collision = image(&[DUP]);
    collision[152..159].copy_from_slice(b"NCKC22A");
    reject(inputs(collision));
    for offset in [134, 137, 152, 169] {
        let mut b = image(&[OVER]);
        b[offset] ^= 1;
        reject(inputs(b))
    }
    let mut duplicate_id = image(&[DUP, THIRD]);
    duplicate_id[182] = 0;
    reject(inputs(duplicate_id))
}
#[test]
fn damaged_or_inconsistent_parent_cannot_supply_a_source() {
    for (offset, value) in [
        (34, 1),
        (34, 37),
        (50, b'K'),
        (74, 32),
        (86, 130),
        (96, b'!'),
    ] {
        let mut p = parent(A);
        p[offset] = value;
        let mut plugins = inputs(image(&[DUP]));
        plugins[2] = input(A, p);
        reject(plugins)
    }
    let mut p = parent(A);
    p[113] ^= 1;
    let mut plugins = inputs(image(&[OVER]));
    plugins[2] = input(A, p);
    reject(plugins);
    let mut p = EMPTY.to_vec();
    p[34] = 37;
    let mut plugins = inputs(image(&[DUP]));
    plugins[1] = input(X, p);
    reject(plugins)
}

#[test]
fn exact_source_and_image_budgets() {
    for budget in [657, 658] {
        let mut d = Document::new(DocumentConfig {
            source_budget: budget,
            ..Default::default()
        });
        d.open(
            OpenRequest::new(inputs(image(&[DUP]))),
            CancelControl::none(),
        )
        .unwrap();
        let r = d.revision();
        let before = d.status();
        let result = d.override_glob(&r, d.find_form(A, 0x800).unwrap(), CancelControl::none());
        if budget == 657 {
            assert!(matches!(
                result,
                Err(Error::SourceBudgetExceeded {
                    size: 218,
                    remaining: 217,
                    ..
                })
            ));
            assert_eq!(d.status(), before);
            d.check_revision(&r).unwrap();
        } else {
            result.unwrap();
        }
    }
    let mut b = HEADER.to_vec();
    b[34] = 4;
    b[38] = 3;
    b.extend(GROUP);
    b[102..106].copy_from_slice(&873u32.to_le_bytes());
    for i in 0..3u8 {
        let mut r = DUP[..30].to_vec();
        r[4..8].copy_from_slice(&259u32.to_le_bytes());
        r[12] = i;
        r[28] = 243;
        r.extend([b'A' + i; 242]);
        r.push(0);
        r.extend(&DUP[38..]);
        b.extend(r);
    }
    assert_eq!(b.len(), 971);
    let mut d = open(inputs(b.clone()));
    let r = d.revision();
    let z = d.find_form(Z, 0x800).unwrap();
    assert!(matches!(
        d.duplicate_glob(&r, z, "ThirteenChars", CancelControl::none()),
        Err(Error::Creation(CreateGlobError::Limit))
    ));
    d.check_revision(&r).unwrap();
    let c = d
        .duplicate_glob(&r, z, "TwelveChars1", CancelControl::none())
        .unwrap();
    assert_eq!(c.raw_form_id, 0x02000803);
    b[34] = 5;
    b[38] = 4;
    b[102..106].copy_from_slice(&926u32.to_le_bytes());
    b.extend(b"GLOB\x1d\0\0\0\0\0\0\0\x03\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x0d\0TwelveChars1\0FLTV\x04\0\0\x004A");
    assert_eq!(b.len(), 1024);
    assert_eq!(save(&Scratch::new("limit"), &mut d, "exact"), b);
}
#[test]
fn second_override_preserves_distinct_inherited_local_and_existing_versions() {
    let mut z = parent(Z);
    z[38..42].copy_from_slice(&0x924u32.to_le_bytes());
    z[78..82].copy_from_slice(&0x923u32.to_le_bytes());
    let mut before = image(&[OVER, DUP, THIRD]);
    before[22..24].copy_from_slice(&[0x3a, 0x5c]);
    let plugins = |bytes| {
        let mut all = inputs(bytes);
        all[0] = input(Z, z.clone());
        all
    };
    let mut d = open(plugins(before.clone()));
    let result = d
        .override_glob(
            &d.revision(),
            d.find_form(Z, 0x923).unwrap(),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(
        (result.raw_form_id, result.published_form_id, result.bits),
        (0x923, 0x923, 0x41340000)
    );
    let mut expected = before.clone();
    expected[34] = 5;
    expected[102] = 216;
    expected.extend(&z[66..]);
    let root = Scratch::new("second");
    let actual = save(&root, &mut d, "grown");
    assert_eq!(actual, expected);
    let fresh = open(plugins(actual));
    let reg = fresh.view().unwrap().registry();
    assert_eq!(fresh.status().form_count, 4);
    for (owner, local) in [(Z, 0x923), (A, 0x800)] {
        let form = reg.form(fresh.find_form(owner, local).unwrap()).unwrap();
        assert_eq!(form.versions.len(), 2);
    }
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(save(&root, &mut d, "prior"), before);
}
fn check_file(path: &Path, expected: &[u8], digest: &str) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes, expected);
    assert_eq!(hash::sha256_hex(&bytes), digest);
    println!(
        "{} bytes={} sha256={digest}",
        path.file_name().unwrap().to_string_lossy(),
        bytes.len()
    );
}
fn write_parents(root: &Path) {
    for name in [Z, A] {
        fs::write(root.join(name), parent(name)).unwrap();
    }
    fs::write(root.join(X), EMPTY).unwrap();
}
fn original_files(root: &Path) {
    for (i, name) in [Z, A].iter().enumerate() {
        check_file(&root.join(name), &parent(name), HASHES[i]);
    }
    check_file(&root.join(X), EMPTY, HASHES[9]);
}
#[test]
#[cfg(target_os = "linux")]
fn strict_linux_refusal_leaves_original_and_prior_copy_untouched() {
    let root = Scratch::new("linux");
    let dir = &root.0;
    write_parents(dir);
    fs::write(dir.join(CHILD), image(&[DUP])).unwrap();
    for script in [
        format!("open {Z} {A}\ninit-esp 1:0 . out {CHILD} {Z} {A}"),
        format!(
            "open active={CHILD} {Z} {X} {A} {CHILD}\noverride-glob 1:0 {A}:800\nsave_as 2:1 . out"
        ),
    ] {
        let text = run(dir, &script, 1);
        assert!(
            text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage")
        );
        original_files(dir);
        check_file(&dir.join(CHILD), &image(&[DUP]), HASHES[3]);
        assert!(!dir.join("out").exists())
    }
}
fn file_sequence(root: &Path, reverse: bool) {
    write_parents(root);
    let init = run(
        root,
        &format!("open {Z} {A}\ninit-esp 1:0 . seed {CHILD} {Z} {A}"),
        0,
    );
    assert!(init.contains("bytes=98"));
    let mut prior = "seed".to_string();
    let order = if reverse {
        [OVER, DUP, THIRD]
    } else {
        [DUP, OVER, THIRD]
    };
    let mut digest = HASHES[2];
    for (i, &row) in order.iter().enumerate() {
        let start = format!("open active={CHILD} {Z} {X} {A} {prior}/{CHILD}");
        let (cmd, ids) = if row == OVER {
            (
                format!("override-glob 1:0 {A}:800"),
                "raw=01000800 published=02000800",
            )
        } else if row == DUP {
            (
                format!("duplicate-glob 1:0 {Z}:800 Clone22"),
                "raw=02000800 published=03000800",
            )
        } else {
            (
                format!("duplicate-glob 1:0 {Z}:800 Again22"),
                "raw=02000801 published=03000801",
            )
        };
        let leaf = format!("step{i}");
        let text=run(root,&format!("{start}\nexpect_err {cmd} cancel=Publish\n{cmd}\nexpect_err {cmd}\nundo 2:1\nredo 3:2\nsave_as 4:3 . {leaf}\nexpect_err save_as 4:3 . {leaf}"),0);
        for fragment in [
            ids,
            "Cancelled phase=Publish",
            "StaleRevision",
            "error=Save reason=Io",
        ] {
            assert!(text.contains(fragment), "{text}")
        }
        check_file(&root.join(&prior).join(CHILD), &image(&order[..i]), digest);
        prior = leaf;
        digest = HASHES[3 + i + 3 * usize::from(reverse)];
        check_file(&root.join(&prior).join(CHILD), &image(&order[..=i]), digest);
        original_files(root);
    }
    let text=run(root,&format!("open active={CHILD} {Z} {X} {A} step2/{CHILD}\nexpect_err override-glob 1:0 {A}:800\nexpect_err duplicate-glob 1:0 {Z}:800 cLoNe22\ninspect-typed {A}:800\ninspect-typed {CHILD}:800\ninspect-typed {CHILD}:801\nplan-own-form 1:0"),0);
    for fragment in [
        "UnsupportedLayout",
        "EditorIdCollision",
        "raw_bits=41B40000",
        "raw_bits=41340000",
        "raw=02000802 published=03000802",
    ] {
        assert!(text.contains(fragment), "{text}")
    }
    check_file(&root.join("step2").join(CHILD), &image(&order), digest);
    original_files(root);
    fs::remove_file(root.join("commands.txt")).unwrap();
}
#[test]
#[cfg_attr(not(windows), ignore = "strict Windows file-backed CLI")]
fn windows_cli_both_orders_and_fresh_process_reopen() {
    for reverse in [false, true] {
        file_sequence(
            &Scratch::new(if reverse { "files-r" } else { "files-f" }).0,
            reverse,
        )
    }
}
#[test]
#[ignore = "requires Windows and a new absolute NCK_C22_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let root = PathBuf::from(std::env::var_os("NCK_C22_NATIVE_DIR").expect("NCK_C22_NATIVE_DIR"));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    file_sequence(&root, false);
    println!("Select Z22.esm then A22.esm then step2/NckC22.esp only. NckC22Z 00000800 11.25, NckC22A 01000800 22.5, Clone22 02000800 11.25, Again22 02000801 11.25");
}
