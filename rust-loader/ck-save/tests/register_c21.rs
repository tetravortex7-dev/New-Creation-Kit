mod support;

use ck_edit::{prove_glob, Editor, Operation};
use ck_masters::SourceRevision;
use ck_save::{save_copy_checked, Error, Input, Report};
use ck_session::Session;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::{Duration, Instant};
use support::{find, input, src};

const ORIGINAL: &[u8;110] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0GRUP\x44\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x14\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x04\0Val\0FLTV\x04\0\0\0\x80\x3f";
const EXPECTED: &[u8;110] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0GRUP\x44\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x14\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x04\0Val\0FLTV\x04\0\0\0\0\x80";
const NAME: &str = "Draft.esp";
const PART: &str = ".ck-save-part";
const BUDGET: u64 = 32 << 20;
const CHILD: &str = "NCK_C21_AFTER_SYNC_WORKSPACE";
const EXIT: i32 = 73;
const CASE: &str = "interruption_after_sync_preserves_stage_and_requires_fresh_directory";

fn workspace(case: &str) -> PathBuf {
    for i in 0..64 {
        let root = env::temp_dir().join(format!("nck-c21-{}-{case}-{i}", process::id()));
        match fs::create_dir(&root) {
            Ok(()) => {
                fs::write(root.join(NAME), ORIGINAL).unwrap();
                return root;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("{e}"),
        }
    }
    panic!("could not allocate exclusive test workspace")
}

fn entries(dir: &Path, expected: &[&str]) {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, expected);
}

fn original(root: &Path) {
    assert_eq!(fs::read(root.join(NAME)).unwrap(), ORIGINAL);
}

fn finish(root: &Path) {
    entries(root, &[NAME]);
    original(root);
    fs::remove_file(root.join(NAME)).unwrap();
    fs::remove_dir(root).unwrap();
}

fn attempt(
    root: &Path,
    directory: &str,
    reload_budget: u64,
    checkpoint: impl FnOnce() -> bool,
) -> Result<Report, Error> {
    let source = src(fs::read(root.join(NAME)).unwrap());
    assert_eq!(source.as_slice(), ORIGINAL);
    let inputs = [input(NAME.as_bytes(), &source, true)];
    let mut session = Session::new(1, BUDGET);
    let view = session.load(&[inputs[0].plugin()]).unwrap();
    let form = find(&view, 0x800);
    let proof = prove_glob(&view, 0, form, &source, inputs[0].revision).unwrap();
    assert_eq!(proof.original(), 0x3f800000);
    let mut editor = Editor::new(&mut session, 2).unwrap();
    editor
        .apply(
            &editor.revision(),
            Operation::SetGlobFltv(proof, 0x80000000),
        )
        .unwrap();
    let result = save_copy_checked(
        &editor,
        &inputs,
        root,
        directory,
        110,
        reload_budget,
        || {
            assert_eq!(source.as_slice(), ORIGINAL);
            original(root);
            checkpoint()
        },
    );
    assert_eq!(source.as_slice(), ORIGINAL);
    original(root);
    assert_eq!(editor.revision().sequence(), 1);
    assert_eq!(editor.glob_changes().next().unwrap().after, 0x80000000);
    result
}

fn staged(root: &Path) {
    let dir = root.join("stopped");
    entries(&dir, &[PART]);
    assert_eq!(fs::read(dir.join(PART)).unwrap(), EXPECTED);
    assert_eq!(
        fs::symlink_metadata(dir.join(NAME)).unwrap_err().kind(),
        ErrorKind::NotFound
    );
    original(root);
}

fn occupied(root: &Path, directory: &str) {
    let result = attempt(root, directory, BUDGET, || {
        panic!("occupied destination reached staging")
    });
    assert!(matches!(result,Err(Error::Io(e)) if e.kind()==ErrorKind::AlreadyExists));
}

fn interrupt(root: &Path) {
    let mut child = Command::new(env::current_exe().unwrap())
        .args(["--exact", CASE, "--test-threads=1"])
        .env(CHILD, root)
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(EXIT));
            break;
        }
        if start.elapsed() >= Duration::from_secs(60) {
            let _ = child.kill();
            child.wait().unwrap();
            panic!("C21 child exceeded the test deadline");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn interruption_after_sync_preserves_stage_and_requires_fresh_directory() {
    if let Some(root) = env::var_os(CHILD) {
        assert!(env::args_os()
            .skip(1)
            .eq(["--exact", CASE, "--test-threads=1"]));
        let root = PathBuf::from(root);
        entries(&root, &[NAME]);
        let _ = attempt(&root, "stopped", 1, || {
            staged(&root);
            process::exit(EXIT)
        });
        panic!("stage callback did not terminate the child");
    }
    let root = workspace("exit");
    interrupt(&root);
    entries(&root, &[NAME, "stopped"]);
    staged(&root);
    occupied(&root, "stopped");
    entries(&root, &[NAME, "stopped"]);
    staged(&root);

    let saved = attempt(&root, "fresh", BUDGET, || true).unwrap();
    let fresh = root.join("fresh");
    entries(&root, &[NAME, "fresh", "stopped"]);
    entries(&fresh, &[NAME]);
    assert_eq!(saved.output, fresh.canonicalize().unwrap().join(NAME));
    assert_eq!(
        (saved.bytes, saved.changed_globs, saved.edit_sequence),
        (110, 1, 1)
    );
    let written = fs::read(&saved.output).unwrap();
    assert_eq!(written, EXPECTED);
    let reopened = src(written);
    let fresh_input = Input {
        revision: SourceRevision(11),
        ..input(NAME.as_bytes(), &reopened, true)
    };
    let view = Session::new(1, BUDGET)
        .load(&[fresh_input.plugin()])
        .unwrap();
    assert_eq!(view.forms().len(), 1);
    let proof = prove_glob(
        &view,
        0,
        find(&view, 0x800),
        &reopened,
        fresh_input.revision,
    )
    .unwrap();
    assert_eq!((proof.file_offset(), proof.original()), (106, 0x80000000));
    staged(&root);
    fs::remove_file(saved.output).unwrap();
    fs::remove_dir(fresh).unwrap();
    fs::remove_file(root.join("stopped").join(PART)).unwrap();
    fs::remove_dir(root.join("stopped")).unwrap();
    finish(&root);
}

#[test]
fn normal_cancellation_cleans_its_own_stage() {
    let root = workspace("cancel");
    let mut reached = false;
    let result = attempt(&root, "stopped", 1, || {
        staged(&root);
        reached = true;
        false
    });
    assert!(reached);
    assert!(matches!(result, Err(Error::Cancelled)));
    finish(&root);
}

#[test]
fn foreign_marker_and_existing_destination_survive_refusal() {
    let root = workspace("foreign");
    let dir = root.join("taken");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(PART), b"foreign").unwrap();
    occupied(&root, "taken");
    entries(&dir, &[PART]);
    assert_eq!(fs::read(dir.join(PART)).unwrap(), b"foreign");
    fs::write(dir.join(NAME), b"prior").unwrap();
    occupied(&root, "taken");
    entries(&root, &[NAME, "taken"]);
    entries(&dir, &[PART, NAME]);
    assert_eq!(fs::read(dir.join(PART)).unwrap(), b"foreign");
    assert_eq!(fs::read(dir.join(NAME)).unwrap(), b"prior");
    fs::remove_file(dir.join(PART)).unwrap();
    fs::remove_file(dir.join(NAME)).unwrap();
    fs::remove_dir(dir).unwrap();
    finish(&root);
}

#[test]
fn continuing_with_the_child_budget_reaches_reload_failure() {
    let root = workspace("reload");
    let mut reached = false;
    let result = attempt(&root, "stopped", 1, || {
        staged(&root);
        reached = true;
        true
    });
    assert!(reached);
    assert!(matches!(result, Err(Error::Reload(_))));
    finish(&root);
}
