use super::*;
fn record_ver(id: u32, ver: u16, body: &[u8]) -> Vec<u8> {
    let mut rec = record(b"DOOR", id, 0, body);
    rec[20..22].copy_from_slice(&ver.to_le_bytes());
    rec
}
#[test]
#[ignore = "requires CK_CLI_DATA with an independent single-link Fallout4.esm"]
fn installed_door_read_only() {
    let dir = ScratchDir::new("door-installed");
    let fo4 = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let header = [
        sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                3u32.to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        ),
        sub(b"MAST", b"Fallout4.esm\0"),
        sub(b"DATA", &[0; 8]),
    ]
    .concat();
    let edited = [
        sub(b"EDID", b"D\0"),
        sub(
            b"OBND",
            &[
                0xec, 0xff, 0xf3, 0xff, 0xee, 0xff, 0x0f, 0, 0xf8, 0xff, 0x12, 0,
            ],
        ),
        sub(b"ANAM", &[0x4a, 0xba, 0x18, 0]),
        sub(b"FNAM", &[0x80]),
    ]
    .concat();
    let patch = [
        record(b"TES4", 0, 0, &header),
        group(
            b"DOOR",
            &[
                record_ver(0x14F725, 131, &edited),
                record_ver(0x01000801, 120, &[]),
                record_ver(0x01000802, 132, &[]),
            ],
        ),
    ]
    .concat();
    fs::write(dir.path().join("DoorSynth.esp"), patch).unwrap();
    let script=format!("open \"{}\" DoorSynth.esp\ncatalog ns=Fallout4.esm type=DOOR local=14F725\ninspect-typed Fallout4.esm:14F725\ninspect-typed-version Fallout4.esm:14F725 0\ncompare-typed-versions Fallout4.esm:14F725 0 1\ninspect-typed DoorSynth.esp:801\ninspect-typed-version DoorSynth.esp:802 0\ninspect-typed Fallout4.esm:24A40C\nstatus",fo4.display());
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    let row = line(&out, "line=2 cmd=catalog_row ");
    assert!(row.contains("form=fallout4.esm:14F725 ") && row.contains("type=DOOR version=131 "));
    assert!(line(&out, "line=3 cmd=inspect-typed ").contains("internal_version=131 "));
    assert!(line(&out, "line=4 cmd=inspect-typed-version ").contains("internal_version=126 "));
    assert_eq!(line(&out,"line=3 cmd=typed_door "),"line=3 cmd=typed_door edid_present=true obnd_present=true modl_present=false snam_present=false anam_present=true fnam_present=true");
    assert_eq!(line(&out,"line=4 cmd=typed_door "),"line=4 cmd=typed_door edid_present=true obnd_present=true modl_present=true snam_present=true anam_present=true fnam_present=true");
    assert!(line(&out, "line=4 cmd=typed_field tag=SNAM ")
        .ends_with("len=4 extended=false raw_hex=49BA1800"));
    assert!(line(&out, "line=4 cmd=typed_field tag=ANAM ")
        .ends_with("len=4 extended=false raw_hex=4ABA1800"));
    let diff = line(&out, "line=5 cmd=typed_version_diff ");
    assert!(diff.starts_with("line=5 cmd=typed_version_diff kind=door_legacy any_known_field_different=true edid=different_value obnd=same modl=removed_on_right snam=removed_on_right anam=same fnam=different_value "));
    assert!(diff.ends_with("right_opaque_fields=0 opaque_fields_compared=false"));
    for (n, cmd, v) in [
        (6, "typed_unavailable", 120),
        (7, "typed_version_unavailable", 132),
    ] {
        let p = format!("line={n} cmd={cmd} ");
        assert_eq!(line(&out,&p),format!("{p}kind=unsupported_version type=DOOR version={v} supported_versions=115,126,131 reason=door_internal_version_not_observed"));
    }
    assert!(line(&out, "line=8 cmd=typed_field tag=SNAM ")
        .ends_with("len=4 extended=false raw_hex=05FD1000"));
    assert!(line(&out, "line=8 cmd=typed_field tag=ANAM ")
        .ends_with("len=4 extended=false raw_hex=04FD1000"));
    assert!(line(&out, "line=9 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
