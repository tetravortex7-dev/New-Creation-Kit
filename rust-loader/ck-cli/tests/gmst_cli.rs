use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/gmst-cli-{label}-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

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

fn group(label: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        label.as_slice(),
        &[0; 12],
        &body,
    ]
    .concat()
}

fn plugin(patch: bool) -> Vec<u8> {
    let mut header = sub(
        b"HEDR",
        &[
            0.95f32.to_le_bytes(),
            4u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    if patch {
        header.extend(sub(b"MAST", b"Base.esm\0"));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let setting = |id, name: &[u8], value: &[u8]| {
        record(
            b"GMST",
            id,
            0,
            &[
                sub(b"EDID", name),
                sub(b"DATA", value),
                sub(b"ZZZZ", &[patch as u8]),
            ]
            .concat(),
        )
    };
    let records = [
        setting(0x801, b"fZero\0", &[0, 0, 0, if patch { 128 } else { 0 }]),
        setting(
            0x802,
            if patch { b"iTest\0" } else { b"uTest\0" },
            &[255; 4],
        ),
        setting(0x803, b"sText\0", if patch { b"ab\0" } else { b"ac\0" }),
        setting(0x804, b"fBad\0", &[0; 3]),
    ];
    [
        record(b"TES4", 0, u32::from(!patch), &header),
        group(b"GMST", &records),
    ]
    .concat()
}

fn run(dir: &ScratchDir, profile: &str, script: &str, expected: &[&str]) -> String {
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

#[test]
fn gmst_cli() {
    let dir = ScratchDir::new("synthetic");
    fs::write(dir.path().join("Base.esm"), plugin(false)).unwrap();
    fs::write(dir.path().join("Patch.esp"), plugin(true)).unwrap();
    let script = "open active=Patch.esp Base.esm Patch.esp
select Base.esm:801
inspect-typed
inspect-typed-version 1:0 Base.esm:801 0
compare-typed-versions Base.esm:801 0 1
compare-typed-versions Base.esm:802 0 1
compare-typed-versions Base.esm:803 0 1
expect_err inspect-typed Base.esm:804
expect_err inspect-typed-version Base.esm:801 2
expect_err compare-typed-versions 9:9 Base.esm:801 0 1
status";
    let expected = [
        "cmd=typed_gmst edid_present=true data_present=true",
        "line=3 cmd=typed_field tag=DATA index=1 space=file",
        "kind=gmst_v131 any_known_field_different=true edid=same data=different_value",
        "left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false",
        "kind=gmst_v131 any_known_field_different=true edid=different_value data=different_value",
        "kind=integer_i raw_u32=FFFFFFFF",
        "kind=integer_u raw_u32=FFFFFFFF",
        "kind=unsupported raw_hex=616200",
        "kind=unsupported raw_hex=616300",
        "error=MalformedRecord",
        "error=InvalidSelection",
        "error=StaleRevision",
        "retained_edit_sequence=0 retained_dirty=false",
    ];
    let out = run(&dir, "strict", script, &expected);
    for (line, value) in [(3, "80000000"), (4, "00000000")] {
        assert!(
            out.lines().any(|row| row
                .starts_with(&format!("line={line} cmd=typed_field tag=DATA "))
                && row.contains(&format!("kind=float raw_bits={value}"))),
            "{out}"
        );
    }
    assert_eq!(out.matches("edid=same data=different_value").count(), 2);
}

#[test]
#[ignore = "requires installed Fallout4.esm via CK_CLI_DATA"]
fn installed_gmst_read_only() {
    let path = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let dir = ScratchDir::new("installed");
    run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            r#"open "{}"
inspect-typed Fallout4.esm:249F4B
inspect-typed-version Fallout4.esm:249F4B 0
compare-typed-versions Fallout4.esm:249F4B 0 0
inspect-typed Fallout4.esm:24A4D1
inspect-typed Fallout4.esm:23FC9D
compare-typed-versions Fallout4.esm:23FC9D 0 0"#,
            path.display()
        ),
        &[
            "fDiffMultLegendaryChance_TSV",
            "kind=float raw_bits=3FC00000 f32_view=1.5",
            "kind=gmst_v131 any_known_field_different=false edid=same data=same",
            "kind=unsupported raw_hex=D56C0300",
            "kind=unsupported_version type=GMST version=130 supported_version=131",
            "kind=side_unavailable left_available=false right_available=false",
        ],
    );
}
