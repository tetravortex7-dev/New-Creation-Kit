use super::*;

const ORIGINAL: &[u8;110] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0GRUP\x44\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x14\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x04\0Val\0FLTV\x04\0\0\0\x80\x3f";
const EXPECTED: &[u8;110] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0GRUP\x44\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x14\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x04\0Val\0FLTV\x04\0\0\0\0\x80";

fn failure(
    label: &str,
    attempt: impl FnOnce(&mut Stage, &[u8], &[(usize, u32)]) -> Result<(), Error>,
) {
    use crate::{save_copy, save_with_writer, Input};
    use ck_edit::{prove_glob, Editor, Operation};
    use ck_io::{ByteSource, MemorySource, SourceGeneration};
    use ck_session::Session;
    let root = std::env::temp_dir().join(format!("nck-c27-{}-{label}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let base = MemorySource::from_vec(ORIGINAL.to_vec(), SourceGeneration::new(1));
    let pinned_source = base.identity().clone();
    let inputs = [Input {
        name: b"Draft.esp",
        revision: ck_masters::SourceRevision(1),
        active: true,
        source: &base,
    }];
    let budget = 32 << 20;
    let mut session = Session::new(1, budget);
    let view = session.load(&[inputs[0].plugin()]).unwrap();
    let [form] = view.forms() else { panic!() };
    let proof = prove_glob(&view, 0, form.handle, &base, inputs[0].revision).unwrap();
    let mut editor = Editor::new(&mut session, 2).unwrap();
    let committed = save_copy(&editor, &inputs, &root, "prior", 110, budget)
        .unwrap()
        .output;
    let before = ck_pal::inspect_path(&committed).unwrap();
    assert_eq!(fs::read(&committed).unwrap(), ORIGINAL);
    editor
        .apply(
            &editor.revision(),
            Operation::SetGlobFltv(proof, 0x80000000),
        )
        .unwrap();
    let result = save_with_writer(
        &editor,
        &inputs,
        &root,
        "attempt",
        110,
        budget,
        || panic!("unexpected checkpoint"),
        attempt,
    );
    assert!(matches!(result, Err(Error::Io(e)) if e.raw_os_error().is_some()));
    assert!(!root.join("attempt").try_exists().unwrap());
    assert!(before
        .identity
        .same_object(&ck_pal::inspect_path(&committed).unwrap().identity));
    assert_eq!(fs::read(&committed).unwrap(), ORIGINAL);
    assert_eq!(editor.revision().sequence(), 1);
    assert_eq!(editor.glob_changes().next().unwrap().after, 0x80000000);
    assert_eq!(base.identity(), &pinned_source);
    assert_eq!(base.as_slice(), ORIGINAL);
    let retry = save_copy(&editor, &inputs, &root, "fresh", 110, budget).unwrap();
    assert_eq!(retry.changed_globs, 1);
    assert_eq!(fs::read(&retry.output).unwrap(), EXPECTED);
    fs::remove_file(retry.output).unwrap();
    fs::remove_dir(root.join("fresh")).unwrap();
    fs::remove_file(committed).unwrap();
    fs::remove_dir(root.join("prior")).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn native_write_denial_prevents_sync_and_publication() {
    failure("write", |stage, original, patches| {
        let part = stage.dir.join(PART);
        let mut readonly = File::open(part)?;
        write_stage(&mut readonly, original, patches, |_| {
            panic!("unexpected sync")
        })
    });
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn native_sync_denial_after_successful_stage_write_prevents_publication() {
    failure("sync", |stage, original, patches| {
        let part = stage.dir.join(PART);
        write_stage(&mut stage.file, original, patches, |_| {
            assert_eq!(fs::read(&part)?, EXPECTED);
            #[cfg(target_os = "linux")]
            let descriptor = {
                use std::os::unix::fs::OpenOptionsExt;
                OpenOptions::new()
                    .read(true)
                    .custom_flags(0o10000000)
                    .open(part)?
            };
            #[cfg(windows)]
            let descriptor = File::open(part)?;
            descriptor.sync_all()
        })
    });
}

#[test]
fn byte_equality_is_not_file_identity_and_extra_hard_links_preclude_ownership() {
    let root = std::env::temp_dir().join(format!("nck-c27-{}-identities", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut stage = Stage::create(&root, "attempt", "Draft.esp").unwrap();
    stage.write(ORIGINAL, &[]).unwrap();
    let part = stage.dir.join(PART);
    let independent = root.join("independent");
    fs::write(&independent, ORIGINAL).unwrap();
    assert!(matches!(
        stage.same_file(&independent, 1),
        Err(Error::Output)
    ));
    let alias = root.join("also-owned-elsewhere");
    fs::hard_link(&part, &alias).unwrap();
    assert!(matches!(stage.check(false, false), Err(Error::Output)));
    stage.cleanup(false, false);
    for path in [&part, &alias, &independent] {
        assert_eq!(fs::read(path).unwrap(), ORIGINAL);
    }
    for path in [alias, independent, part] {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(root.join("attempt")).unwrap();
    fs::remove_dir(root).unwrap();
}
