use super::*;
use ck_document::{CancelControl, DocumentConfig, OpenRequest, PluginInput};
const RECORD_FLAG_DELETED: u32 = 0x0000_0020;
const RECORD_FLAG_IGNORED: u32 = 0x0000_1000;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

static CLI_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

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

fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x800u32.to_le_bytes(),
    ]
    .concat();
    let mut body = sub(b"HEDR", &hedr);
    for m in masters {
        body.extend(sub(b"MAST", m));
        body.extend(sub(b"DATA", &[0; 8]));
    }
    record(b"TES4", 0, flags, 131, &body)
}

fn tokens(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn fixture_plugins() -> (Vec<u8>, Vec<u8>) {
    let base = [
        tes4(1, 6, &[]),
        group(
            b"GLOB",
            &[
                record(
                    b"GLOB",
                    0x0024A3C7,
                    0,
                    131,
                    &[
                        sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
                        sub(b"FLTV", &0x0000_0000u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(b"GLOB", 0x00000806, 0, 130, &sub(b"EDID", b"Old\0")),
            ],
        ),
        group(
            b"KYWD",
            &[
                record(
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
                ),
                record(b"KYWD", 0x00000803, 0, 131, &sub(b"EDID", b"DelBase\0")),
                record(
                    b"KYWD",
                    0x00000804,
                    RECORD_FLAG_IGNORED,
                    131,
                    &sub(b"EDID", b"Ign\0"),
                ),
                record(b"KYWD", 0x00000805, 0, 131, &sub(b"EDID", b"ConfK\0")),
            ],
        ),
    ]
    .concat();

    let patch = [
        tes4(0, 5, &[b"Base.esm\0"]),
        group(
            b"GLOB",
            &[
                record(
                    b"GLOB",
                    0x0024A3C7,
                    0,
                    131,
                    &[
                        sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
                        sub(b"FLTV", &0x8000_0000u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(b"GLOB", 0x00000804, 0, 131, &sub(b"EDID", b"AfterIgn\0")),
                record(b"GLOB", 0x00000805, 0, 131, &sub(b"EDID", b"ConfG\0")),
            ],
        ),
        group(
            b"KYWD",
            &[
                record(
                    b"KYWD",
                    0x0024A4C2,
                    0,
                    131,
                    &[
                        sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
                        sub(b"CNAM", &[0x01, 0x02, 0x03, 0x00]),
                        sub(b"TNAM", &[0, 0, 0, 0]),
                    ]
                    .concat(),
                ),
                record(b"KYWD", 0x00000803, RECORD_FLAG_DELETED, 131, &[]),
            ],
        ),
    ]
    .concat();
    (base, patch)
}

#[test]
fn cli_typed_version_inspect_compare_unavailable_and_errors() {
    let (base, patch) = fixture_plugins();
    let mut doc = Document::new(DocumentConfig::default());
    assert!(matches!(
        dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "base.esm:0024A3C7", "0"])
        )
        .unwrap(),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "base.esm:0024A3C7", "0", "1"])
        )
        .unwrap(),
        Err(Error::NoDocument)
    ));

    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", base, false),
            PluginInput::from_memory("Patch.esp", patch, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();

    let v0 = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "1:0", "base.esm:0024A3C7", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(v0[0].contains("plugin=base.esm") && v0[0].contains("winner_version=false"));
    assert!(v0
        .iter()
        .any(|l| l.contains("tag=FLTV") && l.contains("raw_bits=00000000")));

    let cmp_g = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "base.esm:0024A3C7", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp_g[0].contains("full_record_equality_claimed=false coverage=known_fields_only"));
    assert!(cmp_g
            .iter()
            .any(|l| l.contains("cmd=typed_version_diff kind=glob_v131 any_known_field_different=true edid=same fltv=different_value")));

    let cmp_k = dispatch(
        &doc,
        &tokens(&[
            "compare-typed-versions",
            "1:0",
            "base.esm:0024A4C2",
            "0",
            "1",
        ]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp_k.iter().any(|l| {
            l.contains("kind=kywd_v131 any_known_field_different=true edid=same cnam=different_value tnam=same left_opaque_fields=1 right_opaque_fields=0 opaque_fields_compared=false")
        }));

    let cmp_del = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "base.esm:00000803", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp_del
        .iter()
        .any(|l| l.contains("cmd=typed_version_compare_unavailable kind=side_unavailable")));
    assert!(cmp_del
        .iter()
        .any(|l| l.contains("side=right kind=deleted_version tombstone=true")));

    let cmp_conf = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "base.esm:00000805", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp_conf.iter().any(|l| {
            l.contains("cmd=typed_version_compare_unavailable kind=incompatible_record_types left_type=KYWD right_type=GLOB")
        }));

    let v_old = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "base.esm:00000806", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(v_old
        .iter()
        .any(|l| l.contains("cmd=typed_version_unavailable kind=unsupported_version")));

    assert!(matches!(
        dispatch(
            &doc,
            &tokens(&["inspect-typed-version", "base.esm:0024A3C7", "5"])
        )
        .unwrap(),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        dispatch(
            &doc,
            &tokens(&["compare-typed-versions", "base.esm:0024A3C7", "0", "bad"])
        )
        .unwrap(),
        Err(Error::InvalidQuery(_))
    ));
    assert!(matches!(
        dispatch(
            &doc,
            &tokens(&[
                "compare-typed-versions",
                "9:9",
                "base.esm:0024A3C7",
                "0",
                "1"
            ])
        )
        .unwrap(),
        Err(Error::StaleRevision)
    ));
}

#[test]
fn cli_document_script_scenario_runs_typed_version_commands() {
    let (base, patch) = fixture_plugins();
    let seq = CLI_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "nck-typed-version-cli-{}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let base_path = dir.join("Base.esm");
    let patch_path = dir.join("Patch.esp");
    let script_path = dir.join("scenario.txt");
    fs::write(&base_path, base).unwrap();
    fs::write(&patch_path, patch).unwrap();
    let script = format!(
        "open active=Patch.esp \"{}\" \"{}\"\n\
             select 1:0 base.esm:0024A3C7\n\
             inspect-typed 1:0 base.esm:0024A3C7\n\
             inspect-typed-version 1:0 base.esm:0024A3C7 0\n\
             inspect-typed-version 1:0 base.esm:0024A3C7 1\n\
             compare-typed-versions 1:0 base.esm:0024A3C7 0 1\n\
             compare-typed-versions 1:0 base.esm:0024A4C2 0 1\n\
             compare-typed-versions 1:0 base.esm:00000803 0 1\n\
             compare-typed-versions 1:0 base.esm:00000804 0 1\n\
             compare-typed-versions 1:0 base.esm:00000805 0 1\n\
             expect_err inspect-typed-version 1:0 base.esm:0024A3C7 9\n\
             expect_err compare-typed-versions 9:9 base.esm:0024A3C7 0 1\n\
             expect_err compare-typed-versions 1:0 base.esm:0024A3C7 0 nope\n\
             status\n",
        base_path.display(),
        patch_path.display()
    );
    fs::write(&script_path, script).unwrap();
    let result = crate::document_cli::run_script(&script_path, DocumentConfig::default());
    let _ = fs::remove_dir_all(&dir);
    result.unwrap();
}

#[test]
fn stat_cli_lines_bind_presence_and_side() {
    let base = [sub(b"OBND", &[1; 12]), sub(b"DNAM", &[2; 16])].concat();
    let patch = [
        sub(b"EDID", b"A\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DNAM", &[3; 16]),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 1, &[]),
                    group(b"STAT", &[record(b"STAT", 0x810, 0, 131, &base)]),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 1, &[b"Base.esm\0"]),
                    group(b"STAT", &[record(b"STAT", 0x810, 0, 131, &patch)]),
                ]
                .concat(),
                true,
            ),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let winner =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:810"]))
            .unwrap()
            .unwrap();
    let version = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:810", "0"]),
    )
    .unwrap()
    .unwrap();
    let cmp = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:810", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        winner[2],
        "cmd=typed_stat edid_present=true obnd_present=true modl_present=true dnam_present=true"
    );
    assert_eq!(
        version[2],
        "cmd=typed_stat edid_present=false obnd_present=true modl_present=false dnam_present=true"
    );
    assert_eq!(version.len(), 5);
    assert_eq!(winner.len(), 7);
    assert_eq!(
        winner[5],
        "cmd=typed_field tag=MODL index=2 space=file offset=151 len=2 extended=false raw_hex=FF00"
    );
    assert_eq!(cmp[2],"cmd=typed_version_diff kind=stat_v131 any_known_field_different=true edid=added_on_right obnd=same modl=added_on_right dnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false");
    assert!(cmp[0]
        .ends_with("read_only=true full_record_equality_claimed=false coverage=known_fields_only"));
    for (label, plugin, expected) in [
        ("left", "base.esm", version),
        ("right", "patch.esp", winner),
    ] {
        let actual: Vec<_> = cmp
            .iter()
            .filter(|s| s.contains(&format!(" side={label} ")))
            .collect();
        assert!(actual[0].starts_with(&format!("cmd=typed_version_side side={label} ")));
        assert!(actual[0].contains(&format!(" plugin={plugin} ")));
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual[1..].iter().zip(&expected[1..]) {
            assert_eq!(**a, e.replacen(' ', &format!(" side={label} "), 1));
        }
    }
}

#[test]
fn stat_legacy_cli_outputs_widths_diffs_and_unsupported_versions() {
    let dnam8 = [0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00];
    let dnam16 = [
        0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x80,
        0x3f,
    ];
    let v25_no_modl = [
        sub(b"EDID", b"Leg25\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"DNAM", &dnam8),
    ]
    .concat();
    let v99_with_modl = [
        sub(b"EDID", b"Leg99\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"A\0"),
        sub(b"DNAM", &dnam8),
    ]
    .concat();
    let v131_same_prefix = [
        sub(b"EDID", b"Leg99\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"A\0"),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let v106_same_8 = [
        sub(b"EDID", b"Leg25\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"DNAM", &dnam8),
    ]
    .concat();
    let v108_dnam16 = [
        sub(b"EDID", b"Leg108\0"),
        sub(b"OBND", &[2; 12]),
        sub(b"MODL", b"B\0"),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let v131_obnd_diff = [
        sub(b"EDID", b"Leg108\0"),
        sub(b"OBND", &[3; 12]),
        sub(b"MODL", b"B\0"),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let gap_107 = [
        sub(b"EDID", b"Gap\0"),
        sub(b"OBND", &[0; 12]),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(
                "Base.esm",
                [
                    tes4(1, 6, &[]),
                    group(
                        b"STAT",
                        &[
                            record(b"STAT", 0x820, 0, 99, &v99_with_modl),
                            record(b"STAT", 0x821, 0, 25, &v25_no_modl),
                            record(b"STAT", 0x822, 0, 108, &v108_dnam16),
                            record(b"STAT", 0x823, 0, 107, &gap_107),
                        ],
                    ),
                    group(
                        b"GLOB",
                        &[record(b"GLOB", 0x824, 0, 130, &sub(b"EDID", b"G\0"))],
                    ),
                    group(
                        b"NPC_",
                        &[record(b"NPC_", 0x825, 0, 128, &sub(b"EDID", b"N\0"))],
                    ),
                ]
                .concat(),
                false,
            ),
            PluginInput::from_memory(
                "Patch.esp",
                [
                    tes4(0, 4, &[b"Base.esm\0"]),
                    group(
                        b"STAT",
                        &[
                            record(b"STAT", 0x820, 0, 131, &v131_same_prefix),
                            record(b"STAT", 0x821, 0, 106, &v106_same_8),
                            record(b"STAT", 0x822, 0, 131, &v131_obnd_diff),
                            record(b"STAT", 0x01000826, 0, 132, &gap_107),
                        ],
                    ),
                ]
                .concat(),
                true,
            ),
        ]),
        CancelControl::none(),
    )
    .unwrap();

    let v25 = dispatch(
        &doc,
        &tokens(&["inspect-typed-version", "Base.esm:821", "0"]),
    )
    .unwrap()
    .unwrap();
    assert!(v25[0].contains(" internal_version=25 "));
    assert_eq!(
        v25[2],
        "cmd=typed_stat edid_present=true obnd_present=true modl_present=false dnam_present=true"
    );
    assert!(v25[5].ends_with(" len=8 extended=false raw_hex=0000B44200000000"));

    let cmp_cross = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:820", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp_cross[0]
        .ends_with("read_only=true full_record_equality_claimed=false coverage=known_fields_only"));
    assert!(cmp_cross[1].contains("internal_version_changed=true"));
    assert_eq!(
        cmp_cross[2],
        "cmd=typed_version_diff kind=stat_legacy any_known_field_different=true edid=same obnd=same modl=same dnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );
    assert!(cmp_cross.iter().any(|l| l.contains("side=left ")
        && l.contains("tag=DNAM")
        && l.ends_with("len=8 extended=false raw_hex=0000B44200000000")));
    assert!(cmp_cross.iter().any(|l| l.contains("side=right ")
        && l.contains("tag=DNAM")
        && l.ends_with("len=16 extended=false raw_hex=0000B442000000000000803F0000803F")));

    let cmp_same8 = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:821", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert!(cmp_same8[1].contains("internal_version_changed=true"));
    assert_eq!(
        cmp_same8[2],
        "cmd=typed_version_diff kind=stat_legacy any_known_field_different=false edid=same obnd=same modl=both_absent dnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );

    let cmp_obnd = dispatch(
        &doc,
        &tokens(&["compare-typed-versions", "Base.esm:822", "0", "1"]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        cmp_obnd[2],
        "cmd=typed_version_diff kind=stat_legacy any_known_field_different=true edid=same obnd=different_value modl=same dnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );

    let expected_versions =
        "25,34,35,41,57,59,60,63,71,76,84,87,90,98,99,100,105,106,108,109,111,118,119,120,122,124,125,126,127,128,129,130,131";
    for (key, ver) in [("Base.esm:823", 107), ("Patch.esp:826", 132)] {
        let w = crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", key]))
            .unwrap()
            .unwrap();
        assert_eq!(
            w[1],
            format!("cmd=typed_unavailable kind=unsupported_version type=STAT version={ver} supported_versions={expected_versions} reason=stat_internal_version_not_observed")
        );
        let v = dispatch(&doc, &tokens(&["inspect-typed-version", key, "0"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            v[1],
            format!("cmd=typed_version_unavailable kind=unsupported_version type=STAT version={ver} supported_versions={expected_versions} reason=stat_internal_version_not_observed")
        );
    }

    let glob_old =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:824"]))
            .unwrap()
            .unwrap();
    assert_eq!(
        glob_old[1],
        "cmd=typed_unavailable kind=unsupported_version type=GLOB version=130 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131"
    );
    let npc_gap =
        crate::typed_inspect_cli::dispatch(&doc, &tokens(&["inspect-typed", "Base.esm:825"]))
            .unwrap()
            .unwrap();
    assert_eq!(
        npc_gap[1],
        "cmd=typed_unavailable kind=unsupported_version type=NPC_ version=128 supported_versions=127,129,130,131 reason=typed_inspection_verified_only_for_npc_internal_versions_127_129_130_131"
    );
}

mod door;

mod acti;

mod cont;

mod flor;
mod furn;
mod gras;
mod mstt;

mod addn;
mod debr;
mod scol;
mod sndr;
mod soun;
mod tree;
mod txst;
