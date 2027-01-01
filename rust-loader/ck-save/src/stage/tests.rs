use super::*;

fn failure(label: &str, attempt: impl FnOnce(&mut Stage, &Path) -> Result<(), Error>) {
    let root = std::env::temp_dir().join(format!("nck-c27-{}-{label}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let prior = root.join("prior");
    fs::create_dir(&prior).unwrap();
    let committed = prior.join("Draft.esp");
    fs::write(&committed, b"original").unwrap();
    let before = ck_pal::inspect_path(&committed).unwrap();
    let result = transaction(&root, "attempt", "Draft.esp", |stage| {
        let part = stage.dir.join(PART);
        attempt(stage, &part)?;
        stage.publish()
    });
    assert!(matches!(result, Err(Error::Io(e)) if e.raw_os_error().is_some()));
    assert!(!root.join("attempt").try_exists().unwrap());
    assert!(before
        .identity
        .same_object(&ck_pal::inspect_path(&committed).unwrap().identity));
    assert_eq!(fs::read(&committed).unwrap(), b"original");
    fs::remove_file(committed).unwrap();
    fs::remove_dir(prior).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn native_write_denial_prevents_sync_and_publication() {
    failure("write", |_stage, part| {
        let mut readonly = File::open(part)?;
        write_stage(&mut readonly, b"payload", &[], |_| {
            panic!("unexpected sync")
        })
    });
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn native_sync_denial_after_successful_stage_write_prevents_publication() {
    failure("sync", |stage, part| {
        write_stage(&mut stage.file, b"payload", &[], |_| {
            assert_eq!(fs::read(part)?, b"payload");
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
