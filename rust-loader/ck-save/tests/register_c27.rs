mod support;

use ck_edit::{prove_glob, Editor, Operation};
use ck_io::ByteSource;
use ck_save::{save_copy_checked, Error};
use ck_session::Session;
use std::fs;
use std::path::Path;
use std::process::Command;
use support::{find, input, rec, src, sub, Temp};

const NAME: &str = "Draft.esp";
const PART: &str = ".ck-save-part";
const BUDGET: u64 = 32 << 20;
const CHILD: &str = "NCK_C27_REOPEN_VERIFIED_RETRY";
const INTERRUPT: &str = "NCK_C27_PROCESS_STOP_AFTER_STAGE";
const CASE: &str = "explicit_failures_keep_prior_commit_and_fresh_process_reopens_retry";

fn image(bits: u32) -> Vec<u8> {
    let header = sub(b"HEDR", b"\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0");
    let mut bytes = rec(b"TES4", 0, &header);
    let mut fields = sub(b"EDID", b"Probe\0");
    fields.extend(sub(b"FLTV", &bits.to_le_bytes()));
    let child = rec(b"GLOB", 0x800, &fields);
    bytes.extend(b"GRUP");
    bytes.extend((24 + child.len() as u32).to_le_bytes());
    bytes.extend(b"GLOB");
    bytes.extend([0; 12]);
    bytes.extend(child);
    bytes
}

fn reopen(path: &Path, bits: u32) {
    let raw = fs::read(path).unwrap();
    assert_eq!(raw, image(bits));
    let src = src(raw);
    let inp = input(NAME.as_bytes(), &src, true);
    let session = Session::new(1, BUDGET).load(&[inp.plugin()]).unwrap();
    let proof = prove_glob(&session, 0, find(&session, 0x800), &src, inp.revision).unwrap();
    assert_eq!(proof.original(), bits);
}

#[test]
fn explicit_failures_keep_prior_commit_and_fresh_process_reopens_retry() {
    let before = 11.25f32.to_bits();
    let after = (-7.5f32).to_bits();
    if let Some(root) = std::env::var_os(CHILD) {
        assert!(std::env::args()
            .skip(1)
            .eq(["--exact", CASE, "--test-threads=1"].map(String::from)));
        let root = Path::new(&root);
        reopen(&root.join("prior").join(NAME), before);
        reopen(&root.join("retry").join(NAME), after);
        std::process::exit(37);
    }
    if let Some(root) = std::env::var_os(INTERRUPT) {
        assert!(std::env::args()
            .skip(1)
            .eq(["--exact", CASE, "--test-threads=1"].map(String::from)));
        let root = Path::new(&root);
        let src = src(image(before));
        let inputs = [input(NAME.as_bytes(), &src, true)];
        let mut session = Session::new(1, BUDGET);
        let view = session.load(&[inputs[0].plugin()]).unwrap();
        let proof = prove_glob(&view, 0, find(&view, 0x800), &src, inputs[0].revision).unwrap();
        let mut ed = Editor::new(&mut session, 2).unwrap();
        ed.apply(&ed.revision(), Operation::SetGlobFltv(proof, after))
            .unwrap();
        let _ = save_copy_checked(&ed, &inputs, root, "stopped", 512, BUDGET, || {
            assert_eq!(
                fs::read(root.join("stopped").join(PART)).unwrap(),
                image(after)
            );
            reopen(&root.join("prior").join(NAME), before);
            std::process::exit(73)
        });
        panic!("child did not reach staging");
    }
    let t = Temp::new();
    let src = src(image(before));
    let identity = src.identity().clone();
    let inputs = [input(NAME.as_bytes(), &src, true)];
    let mut session = Session::new(1, BUDGET);
    let view = session.load(&[inputs[0].plugin()]).unwrap();
    let proof = prove_glob(&view, 0, find(&view, 0x800), &src, inputs[0].revision).unwrap();
    let mut ed = Editor::new(&mut session, 2).unwrap();
    let saved = save_copy_checked(&ed, &inputs, &t.0, "prior", 512, BUDGET, || true).unwrap();
    let pinned = ck_pal::inspect_path(&saved.output).unwrap();
    assert_eq!(fs::read(&saved.output).unwrap(), image(before));
    ed.apply(&ed.revision(), Operation::SetGlobFltv(proof, after))
        .unwrap();
    let seq = ed.revision().sequence();
    for leaf in ["mismatch", "collision", "foreign", "cancel", "validate"] {
        let dir = t.0.join(leaf);
        let budget = if leaf == "validate" { 1 } else { BUDGET };
        let result = save_copy_checked(&ed, &inputs, &t.0, leaf, 512, budget, || {
            assert_eq!(fs::read(dir.join(PART)).unwrap(), image(after));
            match leaf {
                "mismatch" => fs::write(dir.join(PART), image(before)).unwrap(),
                "collision" => fs::write(dir.join(NAME), b"prior output").unwrap(),
                "foreign" => fs::write(dir.join("unrelated"), b"kept").unwrap(),
                "cancel" => return false,
                _ => {}
            }
            true
        });
        match leaf {
            "mismatch" => {
                assert!(matches!(result, Err(Error::Mismatch)));
                assert_eq!(fs::read(dir.join(PART)).unwrap(), image(before));
                assert!(!dir.join(NAME).try_exists().unwrap());
            }
            "collision" => {
                assert!(
                    matches!(result,Err(Error::Io(e)) if e.kind()==std::io::ErrorKind::AlreadyExists)
                );
                assert_eq!(fs::read(dir.join(NAME)).unwrap(), b"prior output");
                assert_eq!(fs::read(dir.join(PART)).unwrap(), image(after));
            }
            "foreign" => {
                assert!(matches!(result, Err(Error::Output)));
                assert_eq!(fs::read(dir.join("unrelated")).unwrap(), b"kept");
                assert_eq!(fs::read(dir.join(PART)).unwrap(), image(after));
                assert!(!dir.join(NAME).try_exists().unwrap());
            }
            "cancel" => {
                assert!(matches!(result, Err(Error::Cancelled)));
                assert!(!dir.try_exists().unwrap());
            }
            _ => {
                assert!(matches!(result, Err(Error::Reload(_))));
                assert!(!dir.try_exists().unwrap());
            }
        }
        assert!(pinned
            .identity
            .same_object(&ck_pal::inspect_path(&saved.output).unwrap().identity));
        assert_eq!(fs::read(&saved.output).unwrap(), image(before));
        assert_eq!(src.as_slice(), image(before));
        assert_eq!(&identity, src.identity());
        assert_eq!(ed.revision().sequence(), seq);
        assert_eq!(ed.glob_changes().next().unwrap().after, after);
    }
    let stopped = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CASE, "--test-threads=1"])
        .env(INTERRUPT, &t.0)
        .status()
        .unwrap();
    assert_eq!(stopped.code(), Some(73));
    assert!(
        matches!(save_copy_checked(&ed, &inputs, &t.0, "stopped", 512, BUDGET, || panic!("must not adopt")), Err(Error::Io(e)) if e.kind()==std::io::ErrorKind::AlreadyExists)
    );
    assert!(!t.0.join("stopped").join(NAME).try_exists().unwrap());
    assert_eq!(
        fs::read(t.0.join("stopped").join(PART)).unwrap(),
        image(after)
    );
    assert_eq!(ed.revision().sequence(), seq);
    let retry = save_copy_checked(&ed, &inputs, &t.0, "retry", 512, BUDGET, || true).unwrap();
    assert_eq!(retry.edit_sequence, seq);
    assert_eq!(fs::read(&retry.output).unwrap(), image(after));
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CASE, "--test-threads=1"])
        .env(CHILD, &t.0)
        .status()
        .unwrap();
    assert_eq!(child.code(), Some(37));
}

#[cfg(unix)]
#[test]
fn existing_workspace_alias_and_parent_traversal_are_not_output_roots() {
    use std::os::unix::fs::symlink;
    let t = Temp::new();
    let alias = t.0.join("alias");
    symlink(&t.0, &alias).unwrap();
    fs::create_dir(t.0.join("plain")).unwrap();
    for root in [&alias, &t.0.join("plain/..")] {
        assert!(matches!(
            ck_save::export_single_glob_esp(root, "out", NAME, "Probe", 0.0, 512, BUDGET),
            Err(ck_save::SingleGlobExportError::Save(Error::Output))
        ));
        assert!(!t.0.join("out").try_exists().unwrap());
    }
    fs::remove_file(alias).unwrap();
}
