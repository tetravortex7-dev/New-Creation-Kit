use super::*;
use ck_document::{CancelControl, DocumentConfig, OpenRequest, PluginInput};

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn record(tag: &[u8; 4], id: u32, flags: u32, version: u16, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &version.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        tag.as_slice(),
        &[0; 12],
        body.as_slice(),
    ]
    .concat()
}

fn tes4(count: u32) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x800u32.to_le_bytes(),
    ]
    .concat();
    record(b"TES4", 0, 1, 131, &sub(b"HEDR", &hedr))
}

fn tokens(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn cli_inspect_typed_formats_glob_kywd_unavailable_and_errors() {
    let g = record(
        b"GLOB",
        0x0024A3C7,
        0,
        131,
        &[
            sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
            sub(b"FLTV", &[0, 0, 0, 0]),
        ]
        .concat(),
    );
    let k = record(
        b"KYWD",
        0x0024A4C2,
        0,
        131,
        &[
            sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
            sub(b"CNAM", &[0xFF, 0xFF, 0xFF, 0x00]),
            sub(b"TNAM", &[0, 0, 0, 0]),
            sub(b"FULL", &[1, 2, 3, 4]),
        ]
        .concat(),
    );
    let old = record(b"GLOB", 0x801, 0, 130, &sub(b"EDID", b"Old\0"));
    let bad = record(b"GLOB", 0x802, 0, 131, &sub(b"FLTV", &[0, 0]));
    let bytes = [
        tes4(4),
        group(b"GLOB", &[g, old, bad]),
        group(b"KYWD", &[k]),
    ]
    .concat();

    let mut doc = Document::new(DocumentConfig::default());
    assert!(matches!(
        dispatch(&doc, &tokens(&["inspect-typed"])).unwrap(),
        Err(Error::NoDocument)
    ));

    doc.open(
        OpenRequest::new(vec![PluginInput::from_memory("Base.esm", bytes, false)]),
        CancelControl::none(),
    )
    .unwrap();

    let g_lines = dispatch(&doc, &tokens(&["inspect-typed", "base.esm:0024A3C7"]))
        .unwrap()
        .unwrap();
    assert!(g_lines[0].contains("read_only=true coverage=partial_observed_framing"));
    assert!(g_lines
        .iter()
        .any(|l| l.contains("tag=EDID") && l.contains("VRWorkshopShared_IsInstalled")));
    assert!(g_lines
        .iter()
        .any(|l| l.contains("tag=FLTV") && l.contains("raw_bits=00000000")));

    let k_lines = dispatch(
        &doc,
        &tokens(&["inspect-typed", "1:0", "base.esm:0024A4C2"]),
    )
    .unwrap()
    .unwrap();
    assert!(k_lines
        .iter()
        .any(|l| l.contains("tag=CNAM") && l.contains("raw_u32=00FFFFFF")));
    assert!(k_lines
        .iter()
        .any(|l| l.contains("tag=TNAM") && l.contains("raw_u32=00000000")));
    assert!(k_lines
        .iter()
        .any(|l| l.starts_with("cmd=typed_opaque tag=FULL")));

    let u_lines = dispatch(&doc, &tokens(&["inspect-typed", "base.esm:801"]))
        .unwrap()
        .unwrap();
    assert!(u_lines
        .iter()
        .any(|l| l.contains("cmd=typed_unavailable kind=unsupported_version")));

    assert!(matches!(
        dispatch(&doc, &tokens(&["inspect-typed", "base.esm:802"])).unwrap(),
        Err(Error::MalformedRecord(_))
    ));
    assert!(matches!(
        dispatch(
            &doc,
            &tokens(&["inspect-typed", "9:9", "base.esm:0024A3C7"])
        )
        .unwrap(),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        dispatch(&doc, &tokens(&["inspect-typed"])).unwrap(),
        Err(Error::NoSelection)
    ));
    assert!(matches!(
        dispatch(&doc, &tokens(&["inspect-typed", "base.esm:801", "extra"])).unwrap(),
        Err(Error::InvalidSelection(_))
    ));
}
