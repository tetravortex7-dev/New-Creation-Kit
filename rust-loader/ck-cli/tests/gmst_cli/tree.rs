use super::*;
use std::io::{Read, Seek, SeekFrom};
#[path = "../../../ck-document/src/test_sha256.rs"]
mod test_sha256;
use test_sha256::sha256_hex;
#[path = "../../../ck-document/src/tree_tests/evidence.rs"]
mod evidence;
use evidence::{installed_fields, HEADER};

fn verify(
    profile: &str,
    dir: &ScratchDir,
    file: &Path,
    header: u64,
    seq: u64,
    fields: &[(&str, u64, &[u8])],
) {
    let script=format!("open \"{}\"\ninspect-typed Fallout4.esm:004D13\ninspect-typed-version Fallout4.esm:004D13 0\ncompare-typed-versions Fallout4.esm:004D13 0 0\nstatus",file.display());
    let out = run(dir, profile, &script, &[]);
    let len: usize = fields.iter().map(|(_, _, b)| 6 + b.len()).sum();
    let provenance=format!("internal_version=126 flags=00000000 compressed=false record_seq={seq} header_offset={header} payload_len={len}");
    assert!(
        line(&out, "line=2 cmd=inspect-typed ").contains(&format!("raw_id=00004D13 {provenance}"))
    );
    for prefix in [
        "line=3 cmd=inspect-typed-version ",
        "line=4 cmd=typed_version_side side=left ",
        "line=4 cmd=typed_version_side side=right ",
    ] {
        assert!(
            line(&out, prefix).contains(&format!("raw_id=00004D13 record_type=TREE {provenance}"))
        );
    }
    let mut expected = vec![];
    for (n, side) in [(2, ""), (3, ""), (4, "side=left "), (4, "side=right ")] {
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_tree {side}")),
            format!("line={n} cmd=typed_tree {side}edid_present=true")
        );
        for (i, (tag, offset, b)) in fields.iter().enumerate() {
            let raw = b.iter().map(|v| format!("{v:02X}")).collect::<String>();
            expected.push(format!("line={n} cmd=typed_field {side}tag={tag} index={i} space=file offset={offset} len={} extended=false raw_hex={raw}",b.len()));
        }
    }
    let actual = out
        .lines()
        .filter(|s| s.contains(" cmd=typed_field "))
        .collect::<Vec<_>>();
    assert!(
        actual == expected,
        "TREE raw field sequence or provenance mismatch"
    );
    assert_eq!(line(&out,"line=4 cmd=typed_version_diff "),"line=4 cmd=typed_version_diff kind=tree_v126 any_known_field_different=false edid=same obnd=same modl=same modt=same pfpc=same cnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false");
    assert!(line(&out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
fn tree_script_read_only() {
    let dir = ScratchDir::new("tree");
    let file = dir.path().join("Fallout4.esm");
    let tes = record(
        b"TES4",
        0,
        1,
        &sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                1u32.to_le_bytes(),
                0x5000u32.to_le_bytes(),
            ]
            .concat(),
        ),
    );
    let header = tes.len() as u64 + 24;
    let mut body = Vec::new();
    let mut fields = vec![];
    for (tag, b) in [
        ("EDID", b"X\0".as_slice()),
        ("OBND", &[1; 12]),
        ("MODL", b"y\0"),
        ("MODT", &[2; 16]),
        ("PFPC", &[3; 4]),
        ("CNAM", &[4; 48]),
    ] {
        fields.push((tag, header + 30 + body.len() as u64, b));
        body.extend(sub(tag.as_bytes().try_into().unwrap(), b));
    }
    let mut tree = record(b"TREE", 0x4d13, 0, &body);
    tree[20..22].copy_from_slice(&126u16.to_le_bytes());
    let bytes = [tes, group(b"TREE", &[tree])].concat();
    fs::write(&file, &bytes).unwrap();
    verify("strict", &dir, &file, header, 1, &fields);
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
#[ignore = "requires CK_CLI_DATA with a verified single-link Fallout4.esm copy"]
fn installed_tree_read_only() {
    let dir = ScratchDir::new("tree-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let mut input = fs::File::open(&file).unwrap();
    input.seek(SeekFrom::Start(HEADER)).unwrap();
    let mut record = [0; 198];
    input.read_exact(&mut record).unwrap();
    drop(input);
    verify(
        "full-ck-1.11.246",
        &dir,
        &file,
        HEADER,
        46446,
        &installed_fields(&record),
    );
}
