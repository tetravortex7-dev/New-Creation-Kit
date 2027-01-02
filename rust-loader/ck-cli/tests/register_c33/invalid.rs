fn zlib_stored_payload(raw: &[u8]) -> Vec<u8> {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in raw {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    let len = u16::try_from(raw.len()).unwrap();
    let mut out = Vec::with_capacity(4 + 2 + 1 + 4 + raw.len() + 4);
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01, 0x01]);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(raw);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn three_record_image(middle: &str) -> Vec<u8> {
    synthetic_misc_plugin(
        true,
        [0x22, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[
            synthetic_misc_record(
                0x800,
                "BeforeMisc",
                NATIVE_OBND,
                b"Before\0",
                NATIVE_DATA,
                NATIVE_META,
            ),
            synthetic_misc_record(
                0x801,
                middle,
                NATIVE_OBND,
                NATIVE_FULL,
                NATIVE_DATA,
                NATIVE_META,
            ),
            synthetic_misc_record(
                0x802,
                "AfterMisc",
                NATIVE_OBND,
                b"After\0",
                NATIVE_DATA,
                NATIVE_META,
            ),
        ],
    )
}

#[test]
fn refusals_keep_selection_revision_history_and_original() {
    let mut d = open_mem(three_record_image(ORIG_EDID), Default::default());
    let r = d.revision();
    let h = d.select_form(&r, FILE, 0x801).unwrap().handle();
    let before = d.status();
    let foreign = open_mem(three_record_image(ORIG_EDID), Default::default());
    let foreign_handle = foreign.find_form(FILE, 0x801).unwrap();
    assert!(matches!(
        d.set_edid(&foreign.revision(), h, "X", CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.set_edid(&r, foreign_handle, "X", CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert!(d.set_glob_edid(&r, h, "X", CancelControl::none()).is_err());
    for name in ["", "A-B", "A B", "A\0B", "Ä", &"B".repeat(256)] {
        assert!(matches!(
            d.set_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(Failure::Edid(
                GlobEdidError::InvalidReplacement
            )))
        ));
    }
    for name in ["BeforeMisc", "aftermisc", "BEFOREMISC", "AfterMisc"] {
        assert!(matches!(
            d.set_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(Failure::EditorIdCollision))
        ));
    }
    for name in [ORIG_EDID, LONGER_EDID] {
        assert!(matches!(
            d.set_edid(&r, h, name, CancelControl::at_phase(Phase::Publish)),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
    }
    let lease = d.reserve_own_form(&r).unwrap();
    assert!(matches!(
        d.set_edid(&r, h, LONGER_EDID, CancelControl::none()),
        Err(Error::GlobEdid(Failure::Reserved))
    ));
    d.cancel_own_form(lease).unwrap();
    assert_eq!(before, d.status());
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), h);
    assert_eq!(
        Scratch::new("clean").save(&mut d, "clean"),
        three_record_image(ORIG_EDID)
    );

    let mut no_hist = open_mem(
        NATIVE_ORIGINAL_ESP.to_vec(),
        DocumentConfig {
            history_limit: 0,
            ..Default::default()
        },
    );
    let h0 = no_hist.find_form(FILE, 0x800).unwrap();
    assert!(matches!(
        no_hist.set_edid(&no_hist.revision(), h0, LONGER_EDID, CancelControl::none()),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
}

#[test]
fn unverified_siblings_and_unsupported_record_types_refused() {
    let valid_first = synthetic_misc_record(
        0x800,
        ORIG_EDID,
        NATIVE_OBND,
        NATIVE_FULL,
        NATIVE_DATA,
        NATIVE_META,
    );
    let mut xxxx_obnd = subrecord(b"EDID", b"ExtObnd\0");
    xxxx_obnd.extend_from_slice(&subrecord(b"XXXX", &12u32.to_le_bytes()));
    xxxx_obnd.extend_from_slice(b"OBND\0\0");
    xxxx_obnd.extend_from_slice(&NATIVE_OBND);
    xxxx_obnd.extend_from_slice(&subrecord(b"FULL", NATIVE_FULL));
    xxxx_obnd.extend_from_slice(&subrecord(b"DATA", &NATIVE_DATA));

    let mut extra_modl = subrecord(b"EDID", b"WithModl\0");
    extra_modl.extend_from_slice(&subrecord(b"OBND", &NATIVE_OBND));
    extra_modl.extend_from_slice(&subrecord(b"FULL", NATIVE_FULL));
    extra_modl.extend_from_slice(&subrecord(b"MODL", b"a.nif\0"));
    extra_modl.extend_from_slice(&subrecord(b"DATA", &NATIVE_DATA));

    let mut missing_full = subrecord(b"EDID", b"NoFull\0");
    missing_full.extend_from_slice(&subrecord(b"OBND", &NATIVE_OBND));
    missing_full.extend_from_slice(&subrecord(b"DATA", &NATIVE_DATA));

    let mut bad_obnd_width = subrecord(b"EDID", b"BadObnd\0");
    bad_obnd_width.extend_from_slice(&subrecord(b"OBND", &[0; 11]));
    bad_obnd_width.extend_from_slice(&subrecord(b"FULL", NATIVE_FULL));
    bad_obnd_width.extend_from_slice(&subrecord(b"DATA", &NATIVE_DATA));

    let mut bad_data_width = subrecord(b"EDID", b"BadData\0");
    bad_data_width.extend_from_slice(&subrecord(b"OBND", &NATIVE_OBND));
    bad_data_width.extend_from_slice(&subrecord(b"FULL", NATIVE_FULL));
    bad_data_width.extend_from_slice(&subrecord(b"DATA", &[0; 4]));

    let distinct_body = synthetic_misc_record(
        0x801,
        "SiblingDistinct",
        NATIVE_OBND,
        NATIVE_FULL,
        NATIVE_DATA,
        NATIVE_META,
    );
    let bad_siblings: Vec<(Vec<u8>, Failure)> = vec![
        (
            synthetic_misc_record(
                0x801,
                "nckc33original",
                NATIVE_OBND,
                NATIVE_FULL,
                NATIVE_DATA,
                NATIVE_META,
            ),
            Failure::EditorIdCollision,
        ),
        (
            synthetic_misc_record(
                0x801,
                "Bad-Name",
                NATIVE_OBND,
                NATIVE_FULL,
                NATIVE_DATA,
                NATIVE_META,
            ),
            Failure::Edid(GlobEdidError::InvalidSourceEdid),
        ),
        (
            synthetic_misc_record(
                0x801,
                "LocFull",
                NATIVE_OBND,
                &[1, 0, 0, 0],
                NATIVE_DATA,
                NATIVE_META,
            ),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record(
                0x801,
                "EmptyFull",
                NATIVE_OBND,
                b"",
                NATIVE_DATA,
                NATIVE_META,
            ),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record(
                0x801,
                "NulOnlyFull",
                NATIVE_OBND,
                b"\0",
                NATIVE_DATA,
                NATIVE_META,
            ),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record_raw(0x801, 0, NATIVE_META, 131, &xxxx_obnd),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record_raw(0x801, 0, NATIVE_META, 131, &extra_modl),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record_raw(0x801, 0, NATIVE_META, 131, &missing_full),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record_raw(0x801, 0, NATIVE_META, 131, &bad_obnd_width),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record_raw(0x801, 0, NATIVE_META, 131, &bad_data_width),
            Failure::Edid(GlobEdidError::InvalidLayout),
        ),
        (
            synthetic_misc_record_raw(0x801, 0x0000_0020, NATIVE_META, 131, &distinct_body[24..]),
            Failure::Edid(GlobEdidError::UnsupportedHeader),
        ),
        (
            synthetic_misc_record_raw(
                0x801,
                0x0004_0000,
                NATIVE_META,
                131,
                &zlib_stored_payload(&distinct_body[24..]),
            ),
            Failure::Edid(GlobEdidError::UnsupportedHeader),
        ),
        (
            synthetic_misc_record_raw(0x801, 0, NATIVE_META, 130, &distinct_body[24..]),
            Failure::Edid(GlobEdidError::UnsupportedHeader),
        ),
    ];

    for (sibling, expected) in bad_siblings {
        let bytes = synthetic_misc_plugin(
            true,
            [0x22, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            &[valid_first.clone(), sibling],
        );
        let mut d = open_mem(bytes, Default::default());
        let before = d.status();
        let h = d.find_form(FILE, 0x800).unwrap();
        for name in [ORIG_EDID, "UniqueName"] {
            let err = d
                .set_edid(&d.revision(), h, name, CancelControl::none())
                .unwrap_err();
            assert!(
                matches!(&err, Error::GlobEdid(actual) if actual == &expected),
                "expected {expected:?}, got {err:?}"
            );
        }
        assert_eq!(before, d.status());
    }

    let malformed_comp_sibling = synthetic_misc_plugin(
        true,
        [0x22, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[
            valid_first.clone(),
            synthetic_misc_record_raw(0x801, 0x0004_0000, NATIVE_META, 131, &distinct_body[24..]),
        ],
    );
    let mut malformed_sib_doc = Document::new(Default::default());
    let before_closed = malformed_sib_doc.status();
    let err = malformed_sib_doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                FILE,
                malformed_comp_sibling,
                true,
            )]),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(
        matches!(
            &err,
            Error::OpenFailed {
                phase: Phase::PrepareStore,
                detail,
                ..
            } if detail.contains("BudgetExceeded")
        ),
        "expected PrepareStore BudgetExceeded, got {err:?}"
    );
    assert!(!malformed_sib_doc.is_open());
    assert_eq!(before_closed, malformed_sib_doc.status());

    let mut stat_body = subrecord(b"EDID", b"StatItem\0");
    stat_body.extend_from_slice(&subrecord(b"OBND", &NATIVE_OBND));
    stat_body.extend_from_slice(&subrecord(b"DNAM", &[0; 16]));
    let mut stat_rec = Vec::new();
    stat_rec.extend_from_slice(b"STAT");
    stat_rec.extend_from_slice(&(stat_body.len() as u32).to_le_bytes());
    stat_rec.extend_from_slice(&0u32.to_le_bytes());
    stat_rec.extend_from_slice(&0x800u32.to_le_bytes());
    stat_rec.extend_from_slice(&[0, 0, 0, 0, 131, 0, 0, 0]);
    stat_rec.extend_from_slice(&stat_body);
    let mut stat_plugin = Vec::new();
    stat_plugin.extend_from_slice(b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0");
    stat_plugin.extend_from_slice(b"HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0");
    stat_plugin.extend_from_slice(b"GRUP");
    stat_plugin.extend_from_slice(&((24 + stat_rec.len()) as u32).to_le_bytes());
    stat_plugin.extend_from_slice(b"STAT");
    stat_plugin.extend_from_slice(&[0; 12]);
    stat_plugin.extend_from_slice(&stat_rec);
    let mut stat_doc = open_mem(stat_plugin, Default::default());
    let stat_h = stat_doc.find_form(FILE, 0x800).unwrap();
    assert!(matches!(
        stat_doc.set_edid(&stat_doc.revision(), stat_h, "RenamedStat", CancelControl::none()),
        Err(Error::GlobEdid(Failure::UnsupportedLayout))
    ));

    let mut two_groups = NATIVE_ORIGINAL_ESP.to_vec();
    let glob_rec = [
        b"GLOB\x16\0\0\0\0\0\0\0\x01\x08\0\0\0\0\0\0\x83\0\0\0".as_slice(),
        b"EDID\x06\0GTest\0FLTV\x04\0\0\0\x80\x3f",
    ]
    .concat();
    let mut glob_group = b"GRUP".to_vec();
    glob_group.extend_from_slice(&((24 + glob_rec.len()) as u32).to_le_bytes());
    glob_group.extend_from_slice(b"GLOB");
    glob_group.extend_from_slice(&[0; 12]);
    glob_group.extend_from_slice(&glob_rec);
    two_groups[34..38].copy_from_slice(&4u32.to_le_bytes());
    two_groups[38..42].copy_from_slice(&0x802u32.to_le_bytes());
    two_groups.extend_from_slice(&glob_group);
    let mut two_group_doc = open_mem(two_groups, Default::default());
    let before_two = two_group_doc.status();
    let misc_h = two_group_doc.find_form(FILE, 0x800).unwrap();
    assert!(matches!(
        two_group_doc.set_edid(
            &two_group_doc.revision(),
            misc_h,
            LONGER_EDID,
            CancelControl::none()
        ),
        Err(Error::GlobEdid(Failure::UnsupportedLayout))
    ));
    assert_eq!(before_two, two_group_doc.status());

    let mut parent = NATIVE_ORIGINAL_ESP.to_vec();
    parent[8] = 1;
    let mut multi_doc = Document::new(Default::default());
    multi_doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Parent.esm", parent, false),
                PluginInput::from_memory(FILE, NATIVE_ORIGINAL_ESP.to_vec(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let prior = multi_doc.status();
    for ns in ["Parent.esm", FILE] {
        let h = multi_doc.find_form(ns, 0x800).unwrap();
        assert!(matches!(
            multi_doc.set_edid(&multi_doc.revision(), h, LONGER_EDID, CancelControl::none()),
            Err(Error::GlobEdid(Failure::Binding))
        ));
    }
    assert_eq!(prior, multi_doc.status());
}

#[test]
fn tes4_header_count_cursor_and_group_invariants() {
    let mut active_esm = NATIVE_ORIGINAL_ESP.to_vec();
    active_esm[8] = 1;
    let mut closed = Document::new(Default::default());
    assert!(matches!(
        closed.open(
            OpenRequest::new(vec![PluginInput::from_memory(FILE, active_esm.clone(), true)]),
            CancelControl::none(),
        ),
        Err(Error::OpenFailed {
            phase: Phase::Masters,
            ..
        })
    ));
    assert!(!closed.is_open());

    let mut readonly_esm = Document::new(Default::default());
    readonly_esm
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(FILE, active_esm, false)]),
            CancelControl::none(),
        )
        .unwrap();
    let prior_ro = readonly_esm.status();
    let ro_h = readonly_esm.find_form(FILE, 0x800).unwrap();
    assert!(matches!(
        readonly_esm.set_edid(
            &readonly_esm.revision(),
            ro_h,
            LONGER_EDID,
            CancelControl::none(),
        ),
        Err(Error::GlobEdid(Failure::UnsupportedLayout))
    ));
    assert_eq!(prior_ro, readonly_esm.status());

    for (offset, value, local_id, expected) in [
        (8, 0x80, 0x800, Failure::UnsupportedPlugin),
        (9, 2, 0x800, Failure::UnsupportedPlugin),
        (34, 3, 0x800, Failure::UnsupportedLayout),
        (38, 9, 0x800, Failure::UnsupportedLayout),
        (78, 1, 0x800, Failure::UnsupportedLayout),
        (102, 1, 0x801, Failure::UnsupportedLayout),
        (
            110,
            130,
            0x800,
            Failure::Edid(GlobEdidError::UnsupportedHeader),
        ),
        (
            98,
            1,
            0x800,
            Failure::Edid(GlobEdidError::UnsupportedHeader),
        ),
    ] {
        let mut b = NATIVE_ORIGINAL_ESP.to_vec();
        b[offset] = value;
        let mut d = open_mem(b, Default::default());
        let prior = d.status();
        if local_id == 0x801 {
            assert!(d.find_form(FILE, 0x800).is_none());
        }
        let h = d.find_form(FILE, local_id).unwrap();
        let err = d
            .set_edid(&d.revision(), h, LONGER_EDID, CancelControl::none())
            .unwrap_err();
        assert!(
            matches!(&err, Error::GlobEdid(actual) if actual == &expected),
            "offset {offset} expected {expected:?}, got {err:?}"
        );
        assert_eq!(prior, d.status());
    }

    let valid_compressed = synthetic_misc_plugin(
        true,
        [0x22, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[synthetic_misc_record_raw(
            0x800,
            0x0004_0000,
            NATIVE_META,
            131,
            &zlib_stored_payload(&NATIVE_ORIGINAL_ESP[114..]),
        )],
    );
    let mut comp_doc = open_mem(valid_compressed, Default::default());
    let prior_comp = comp_doc.status();
    let comp_h = comp_doc.find_form(FILE, 0x800).unwrap();
    let comp_err = comp_doc
        .set_edid(&comp_doc.revision(), comp_h, LONGER_EDID, CancelControl::none())
        .unwrap_err();
    assert!(
        matches!(
            comp_err,
            Error::GlobEdid(Failure::Edid(GlobEdidError::UnsupportedHeader))
        ),
        "expected UnsupportedHeader for valid compressed MISC, got {comp_err:?}"
    );
    assert_eq!(prior_comp, comp_doc.status());

    let mut malformed_compressed = NATIVE_ORIGINAL_ESP.to_vec();
    malformed_compressed[100] = 4;
    let mut closed_comp = Document::new(Default::default());
    let before_comp_closed = closed_comp.status();
    let open_err = closed_comp
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                FILE,
                malformed_compressed,
                true,
            )]),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(
        matches!(
            &open_err,
            Error::OpenFailed {
                phase: Phase::PrepareStore,
                detail,
                ..
            } if detail.contains("BudgetExceeded")
        ),
        "expected PrepareStore BudgetExceeded, got {open_err:?}"
    );
    assert!(!closed_comp.is_open());
    assert_eq!(before_comp_closed, closed_comp.status());

    let extra_tes4_cases: [Vec<u8>; 7] = [
        Vec::new(),
        subrecord(b"CNAM", b"DEFAULT\0"),
        subrecord(b"INTV", &1u32.to_le_bytes()),
        subrecord(b"EDID", b"Tes4Id\0"),
        [
            subrecord(b"CNAM", b"DEF\0A\0"),
            subrecord(b"INTV", &1u32.to_le_bytes()),
        ]
        .concat(),
        [
            subrecord(b"CNAM", b"DEFAULT\0"),
            subrecord(b"INTV", &[1, 0]),
        ]
        .concat(),
        [
            subrecord(b"CNAM", b"DEFAULT\0"),
            subrecord(b"INTV", &1u32.to_le_bytes()),
            subrecord(b"SNAM", b"Desc\0"),
        ]
        .concat(),
    ];
    for extra in extra_tes4_cases {
        let mut b = synthetic_misc_plugin(
            false,
            [0; 8],
            &[synthetic_misc_record(
                0x800,
                ORIG_EDID,
                NATIVE_OBND,
                NATIVE_FULL,
                NATIVE_DATA,
                NATIVE_META,
            )],
        );
        let new_tes4_size = 18 + extra.len() as u32;
        b[4..8].copy_from_slice(&new_tes4_size.to_le_bytes());
        b.splice(42..42, extra);
        let mut d = open_mem(b, Default::default());
        let prior = d.status();
        let h = d.find_form(FILE, 0x800).unwrap();
        assert!(matches!(
            d.set_edid(&d.revision(), h, LONGER_EDID, CancelControl::none()),
            Err(Error::GlobEdid(Failure::UnsupportedLayout))
        ));
        assert_eq!(prior, d.status());
    }
}

#[test]
fn exact_budget_image_ceiling_and_record_level_candidate_bounds() {
    let total = (NATIVE_ORIGINAL_ESP.len() + NATIVE_LONGER_ESP.len()) as u64;
    for source_budget in [total - 1, total] {
        let mut d = open_mem(
            NATIVE_ORIGINAL_ESP.to_vec(),
            DocumentConfig {
                source_budget,
                ..Default::default()
            },
        );
        let before = d.status();
        let res = d.set_edid(
            &d.revision(),
            d.find_form(FILE, 0x800).unwrap(),
            LONGER_EDID,
            CancelControl::none(),
        );
        if source_budget == total {
            assert!(res.unwrap().changed);
        } else {
            assert!(matches!(res, Err(Error::GlobEdid(Failure::Limit))));
            assert_eq!(d.status(), before);
        }
    }

    let build_cap = |n: usize| {
        synthetic_misc_plugin(
            true,
            [0x22, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            &[
                synthetic_misc_record(
                    0x800,
                    &"A".repeat(n),
                    NATIVE_OBND,
                    NATIVE_FULL,
                    NATIVE_DATA,
                    NATIVE_META,
                ),
                synthetic_misc_record(
                    0x801,
                    &"B".repeat(200),
                    NATIVE_OBND,
                    NATIVE_FULL,
                    NATIVE_DATA,
                    NATIVE_META,
                ),
                synthetic_misc_record(
                    0x802,
                    &"C".repeat(150),
                    NATIVE_OBND,
                    NATIVE_FULL,
                    NATIVE_DATA,
                    NATIVE_META,
                ),
                synthetic_misc_record(
                    0x803,
                    &"D".repeat(5),
                    NATIVE_OBND,
                    NATIVE_FULL,
                    NATIVE_DATA,
                    NATIVE_META,
                ),
            ],
        )
    };
    assert_eq!(build_cap(255).len(), 1024);
    let mut d = open_mem(build_cap(1), Default::default());
    d.set_edid(
        &d.revision(),
        d.find_form(FILE, 0x800).unwrap(),
        &"A".repeat(255),
        CancelControl::none(),
    )
    .unwrap();
    assert_eq!(Scratch::new("cap").save(&mut d, "exact"), build_cap(255));

    let mut d = open_mem(build_cap(255), Default::default());
    let before = d.status();
    assert!(matches!(
        d.set_edid(
            &d.revision(),
            d.find_form(FILE, 0x801).unwrap(),
            &"B".repeat(201),
            CancelControl::none()
        ),
        Err(Error::GlobEdid(Failure::Limit))
    ));
    assert_eq!(before, d.status());

    let raw_rec = &NATIVE_ORIGINAL_ESP[90..];
    assert_eq!(misc_v131_edid(raw_rec), Ok(ORIG_EDID));
    let max_name = "X".repeat(255);
    assert_eq!(
        build_misc_v131_edid_candidate(raw_rec, &max_name, 335),
        Err(GlobEdidError::OutputLimit)
    );
    assert_eq!(
        build_misc_v131_edid_candidate(raw_rec, &max_name, 336)
            .unwrap()
            .len(),
        336
    );
    assert_eq!(
        build_misc_v131_edid_candidate(raw_rec, LONGER_EDID, 1024).unwrap(),
        &NATIVE_LONGER_ESP[90..]
    );
    assert_eq!(
        build_misc_v131_edid_candidate(raw_rec, SHORTER_EDID, 1024).unwrap(),
        &NATIVE_SHORTER_ESP[90..]
    );
    for (offset, value) in [
        (0, b'S'),
        (8, 1),
        (10, 4),
        (20, 130),
        (24, b'X'),
        (28, 255),
        (44, 1),
        (49, 11),
        (67, 1),
        (75, 0),
        (80, b'X'),
        (85, 7),
    ] {
        let mut b = raw_rec.to_vec();
        b[offset] = value;
        assert!(
            build_misc_v131_edid_candidate(&b, "OkName", 1024).is_err(),
            "offset {offset}"
        );
    }
    let mut bad_size = raw_rec.to_vec();
    bad_size[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        build_misc_v131_edid_candidate(&bad_size, "OkName", 1024),
        Err(GlobEdidError::InvalidLayout)
    );

    let src = MemorySource::from_vec(NATIVE_ORIGINAL_ESP.to_vec(), SourceGeneration::new(1));
    let other = MemorySource::from_vec(NATIVE_SHORTER_ESP.to_vec(), SourceGeneration::new(1));
    let rev = SourceRevision(1);
    let view = Session::new(1, 32 << 20)
        .load(&[Plugin {
            name: FILE.as_bytes(),
            revision: Some(rev),
            active: true,
            source: &src,
        }])
        .unwrap();
    let h = view.forms()[0].handle;
    for pins in [(&src, SourceRevision(2)), (&other, rev)] {
        assert!(matches!(
            ck_edit::build_misc_edid_edit(&view, &[pins], h, LONGER_EDID, 1024),
            Err(Failure::Binding)
        ));
    }
    assert_eq!(
        ck_edit::build_misc_edid_edit(&view, &[(&src, rev)], h, LONGER_EDID, 1024)
            .unwrap()
            .bytes
            .unwrap(),
        NATIVE_LONGER_ESP.as_slice()
    );
}
