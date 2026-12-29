use super::*;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    pub(super) fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/gmst-cli-{label}-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) fn line<'a>(out: &'a str, start: &str) -> &'a str {
    let mut lines = out.lines().filter(|l| l.starts_with(start));
    let value = lines
        .next()
        .unwrap_or_else(|| panic!("missing {start} in {out}"));
    assert!(lines.next().is_none(), "duplicate {start}");
    value
}

pub(super) fn run(dir: &ScratchDir, profile: &str, script: &str, expected: &[&str]) -> String {
    fs::write(dir.path().join("read.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir.path())
        .args(["--profile", profile, "--document-script", "read.txt"])
        .output()
        .unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{out}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for marker in expected {
        assert!(out.contains(marker), "missing {marker} in {out}");
    }
    out
}
