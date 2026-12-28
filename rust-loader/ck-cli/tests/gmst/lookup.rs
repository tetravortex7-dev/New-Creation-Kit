use super::*;

pub(super) fn assert_data(out: &str, n: usize, side: &str, suffix: &str) {
    let prefix = format!("line={n} cmd=typed_field {side}tag=DATA ");
    let mut rows = out.lines().filter(|row| row.starts_with(&prefix));
    assert!(
        rows.next().is_some_and(|row| row.ends_with(suffix)),
        "{out}"
    );
    assert!(rows.next().is_none(), "{out}");
}

pub(super) fn assert_other_fields(out: &str, reason: &str) {
    assert_data(out, 7, "", "kind=unsupported raw_hex=616300");
    for prefix in [
        "line=5 cmd=typed_unavailable",
        "line=6 cmd=typed_version_unavailable",
    ] {
        let expected = format!("{prefix} {reason}");
        assert!(out.lines().any(|l| l == expected), "{out}");
    }
}

#[test]
fn lookup_script() {
    let dir = ScratchDir::new("lookup");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        bytes[8] |= 0x80;
        let body = [sub(b"EDID", b"sTest\0"), sub(b"DATA", &[0; 4])].concat();
        bytes.extend(group(b"GMST", &[record(b"GMST", 0x810, 0, &body)]));
        fs::write(
            dir.path()
                .join(if patch { "Patch.esp" } else { "Base.esm" }),
            bytes,
        )
        .unwrap();
    }
    let root = dir.path().join("Strings");
    fs::create_dir(&root).unwrap();
    for (file, byte) in [("Base_en.STRINGS", 255), ("Patch_en.STRINGS", 1)] {
        fs::write(
            root.join(file),
            [1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, byte, 0],
        )
        .unwrap();
    }
    fs::write(root.join("Patch_de.STRINGS"), [0]).unwrap();
    fs::write(dir.path().join("bad.ba2"), [0]).unwrap();
    fs::write(root.join("Base_fr.STRINGS"), [0; 8]).unwrap();
    for (name, byte) in [("Base_de.STRINGS", 1), ("Base_it.STRINGS", 2)] {
        fs::write(
            root.join(name),
            [
                2, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, byte,
                0,
            ],
        )
        .unwrap();
    }
    let out = run(
        &dir,
        "strict",
        "open Base.esm Patch.esp
lookup-gmst-string 1:0 Base.esm:810 0 en Strings/Base_en.STRINGS 1
lookup-gmst-string 1:0 Base.esm:810 1 en Strings/Patch_en.STRINGS 1
expect_err lookup-gmst-string 1:0 Base.esm:810 1 en Strings/Patch_en.STRINGS 0
expect_err lookup-gmst-string 1:0 Base.esm:810 1 de Strings/Patch_de.STRINGS 1
expect_err lookup-gmst-string 1:0 Base.esm:810 1 fr Strings/Patch_en.STRINGS 1
expect_err lookup-gmst-string 1:1 Base.esm:810 1 en Strings/Patch_en.STRINGS 1
expect_err lookup-gmst-string 1:0 Base.esm:810 1 . 1
expect_err lookup-gmst-string 1:0 Base.esm:810 1 en bad.ba2 1
lookup-gmst-string 1:0 Base.esm:810 0 fr Strings/Base_fr.STRINGS 0
lookup-gmst-string 1:0 Base.esm:810 0 de Strings/Base_de.STRINGS 0
lookup-gmst-string 1:0 Base.esm:810 0 it Strings/Base_it.STRINGS 0",
        &[
            "line=4 expect_err=ok error=ResultBudgetExceeded requested_bytes=1 budget_bytes=0",
            "line=5 expect_err=ok error=GmstLookup reason=Strings(Table(ShortHeader))",
            "line=6 expect_err=ok error=GmstLookup reason=MissingTable",
            "line=7 expect_err=ok error=StaleRevision",
            "line=8 expect_err=ok error=InvalidSelection",
            "line=9 expect_err=ok error=GmstLookup reason=Strings(Resource(",
        ],
    );
    for (n, suffix) in [
        (10, "Missing rows=0"),
        (11, "DuplicateIdentical rows=2"),
        (12, "Conflicting rows=2"),
    ] {
        let prefix = format!("line={n} cmd=lookup-gmst-string status=ok ");
        let suffix = format!(" raw_u32=00000000 id_status={suffix}");
        assert!(
            out.lines()
                .any(|l| l.starts_with(&prefix) && l.ends_with(&suffix) && !l.contains("raw_hex=")),
            "{out}"
        );
    }
    for (n, plugin, hex) in [(2, "base.esm", "FF"), (3, "patch.esp", "01")] {
        let prefix = format!("line={n} cmd=lookup-gmst-string status=ok generation=1 edit_sequence=0 form=base.esm:000810 version_index={} plugin={plugin} source_revision=",n-2);
        let suffix = format!(" language=en table=STRINGS raw_u32=00000000 id_status=Unique rows=1 len=1 raw_hex={hex}");
        assert!(
            out.lines()
                .any(|l| l.starts_with(&prefix) && l.ends_with(&suffix)),
            "{out}"
        );
    }
}
