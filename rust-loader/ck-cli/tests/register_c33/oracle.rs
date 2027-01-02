const FILE: &str = "NckC33Native.esp";
const ORIG_EDID: &str = "NckC33Original";
const LONGER_EDID: &str = "NckC33RenamedLonger";
const SHORTER_EDID: &str = "NckC33Short";
const NATIVE_ORIG_SHA256: &str =
    "5c548efac280c8e074546a8a4d12c9e0c314008adde67997cba8c46d5a5b1595";
const NATIVE_LONGER_SHA256: &str =
    "2789d6e3f9b4e82914f1a10ac8ef2d1ac9971b38f772c1d240efe25257a701f3";
const NATIVE_SHORTER_SHA256: &str =
    "6df2fd5a6cf958abe35375dccafb057975b24ba7c3652a193ee5804f48edd933";
const NATIVE_OBND: [u8; 12] = [0; 12];
const NATIVE_FULL: &[u8] = b"NCK Control\0";
const NATIVE_DATA: [u8; 8] = [0x11, 0x00, 0x00, 0x00, 0x00, 0x00, 0xA0, 0x3F];
const NATIVE_META: [u8; 4] = [0x22, 0x36, 0x00, 0x00];

const NATIVE_ORIGINAL_ESP: &[u8; 185] = b"\
    TES4\x2a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\x00\x00\x00\
    HEDR\x0c\x00\x00\x00\x80\x3f\x02\x00\x00\x00\x01\x08\x00\x00\
    CNAM\x08\x00DEFAULT\x00\
    INTV\x04\x00\x01\x00\x00\x00\
    GRUP\x77\x00\x00\x00MISC\x00\x00\x00\x00\x22\x36\x00\x00\x00\x00\x00\x00\
    MISC\x47\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x22\x36\x00\x00\x83\x00\x00\x00\
    EDID\x0f\x00NckC33Original\x00\
    OBND\x0c\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
    FULL\x0c\x00NCK Control\x00\
    DATA\x08\x00\x11\x00\x00\x00\x00\x00\xa0\x3f";

const NATIVE_LONGER_ESP: &[u8; 190] = b"\
    TES4\x2a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\x00\x00\x00\
    HEDR\x0c\x00\x00\x00\x80\x3f\x02\x00\x00\x00\x01\x08\x00\x00\
    CNAM\x08\x00DEFAULT\x00\
    INTV\x04\x00\x01\x00\x00\x00\
    GRUP\x7c\x00\x00\x00MISC\x00\x00\x00\x00\x22\x36\x00\x00\x00\x00\x00\x00\
    MISC\x4c\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x22\x36\x00\x00\x83\x00\x00\x00\
    EDID\x14\x00NckC33RenamedLonger\x00\
    OBND\x0c\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
    FULL\x0c\x00NCK Control\x00\
    DATA\x08\x00\x11\x00\x00\x00\x00\x00\xa0\x3f";

const NATIVE_SHORTER_ESP: &[u8; 182] = b"\
    TES4\x2a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\x00\x00\x00\
    HEDR\x0c\x00\x00\x00\x80\x3f\x02\x00\x00\x00\x01\x08\x00\x00\
    CNAM\x08\x00DEFAULT\x00\
    INTV\x04\x00\x01\x00\x00\x00\
    GRUP\x74\x00\x00\x00MISC\x00\x00\x00\x00\x22\x36\x00\x00\x00\x00\x00\x00\
    MISC\x44\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x22\x36\x00\x00\x83\x00\x00\x00\
    EDID\x0c\x00NckC33Short\x00\
    OBND\x0c\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
    FULL\x0c\x00NCK Control\x00\
    DATA\x08\x00\x11\x00\x00\x00\x00\x00\xa0\x3f";

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c33-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn save(&self, d: &mut Document, leaf: &str) -> Vec<u8> {
        let before = d.status();
        let report = d
            .save_as(&d.revision(), &SaveAsRequest::new(self.0.clone(), leaf))
            .unwrap();
        assert_eq!(before, d.status());
        assert_eq!(
            (
                report.changed_slots,
                report.changed_globs,
                report.changed_kywds,
                report.changed_miscs,
            ),
            (0, 0, 0, usize::from(d.is_dirty()))
        );
        fs::read(report.output).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hex_sha256(bytes: &[u8]) -> Option<String> {
    sha256(bytes).map(|digest| digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn subrecord(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + payload.len());
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn synthetic_misc_record_raw(
    id: u32,
    flags: u32,
    meta: [u8; 4],
    version: u16,
    body: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + body.len());
    out.extend_from_slice(b"MISC");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&meta);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(body);
    out
}

fn synthetic_misc_record(
    id: u32,
    edid: &str,
    obnd: [u8; 12],
    full: &[u8],
    data: [u8; 8],
    meta: [u8; 4],
) -> Vec<u8> {
    let mut edid_bytes = edid.as_bytes().to_vec();
    edid_bytes.push(0);
    let mut body = subrecord(b"EDID", &edid_bytes);
    body.extend_from_slice(&subrecord(b"OBND", &obnd));
    body.extend_from_slice(&subrecord(b"FULL", full));
    body.extend_from_slice(&subrecord(b"DATA", &data));
    synthetic_misc_record_raw(id, 0, meta, 131, &body)
}

fn synthetic_misc_plugin(
    with_ck_header: bool,
    group_tail: [u8; 8],
    records: &[Vec<u8>],
) -> Vec<u8> {
    let mut tes4_body = Vec::new();
    let mut hedr = Vec::with_capacity(12);
    hedr.extend_from_slice(&1.0f32.to_le_bytes());
    hedr.extend_from_slice(&(1 + records.len() as u32).to_le_bytes());
    hedr.extend_from_slice(&(0x800 + records.len() as u32).to_le_bytes());
    tes4_body.extend_from_slice(&subrecord(b"HEDR", &hedr));
    if with_ck_header {
        tes4_body.extend_from_slice(&subrecord(b"CNAM", b"DEFAULT\0"));
        tes4_body.extend_from_slice(&subrecord(b"INTV", &1u32.to_le_bytes()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(tes4_body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0; 12]);
    out.extend_from_slice(&131u16.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&tes4_body);
    let group_size = 24 + records.iter().map(Vec::len).sum::<usize>();
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&(group_size as u32).to_le_bytes());
    out.extend_from_slice(b"MISC");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&group_tail);
    for rec in records {
        out.extend_from_slice(rec);
    }
    out
}

fn synthetic_native_reconstruction(edid: &str) -> Vec<u8> {
    let rec = synthetic_misc_record(
        0x800,
        edid,
        NATIVE_OBND,
        NATIVE_FULL,
        NATIVE_DATA,
        NATIVE_META,
    );
    synthetic_misc_plugin(true, [0x22, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], &[rec])
}

fn open_mem(bytes: Vec<u8>, config: DocumentConfig) -> Document {
    let mut d = Document::new(config);
    d.open(
        OpenRequest::new(vec![PluginInput::from_memory(FILE, bytes, true)]),
        CancelControl::none(),
    )
    .unwrap();
    d
}

fn assert_misc_typed(
    d: &Document,
    local_id: u32,
    expected_edid: &str,
    expected_obnd: &[u8; 12],
    expected_data: &[u8; 8],
) {
    let form = d.find_form(FILE, local_id).unwrap();
    let info = d.inspect_typed_form(&d.revision(), form).unwrap();
    assert_eq!(info.winner_raw_form_id, Some(local_id));
    assert_eq!(info.winner_internal_version, Some(131));
    let TypedInspectionPayload::MiscV131 {
        fields,
        total_opaque_fields,
        opaque_fields,
        ..
    } = info.payload
    else {
        panic!("expected MiscV131 payload");
    };
    let mut expected_raw = expected_edid.as_bytes().to_vec();
    expected_raw.push(0);
    assert_eq!(fields.edid().raw_bytes(), expected_raw.as_slice());
    assert_eq!(fields.obnd().raw_bytes(), expected_obnd);
    assert_eq!(fields.data().raw_bytes(), expected_data);
    assert_eq!(total_opaque_fields, 1);
    assert_eq!(opaque_fields.len(), 1);
    assert_eq!(opaque_fields[0].framing.tag, ck_fields::FOURCC_FULL);
}

#[test]
fn native_literal_oracle_longer_shorter_case_max_history_and_reopen() {
    assert_eq!(
        synthetic_native_reconstruction(ORIG_EDID),
        NATIVE_ORIGINAL_ESP.as_slice()
    );
    assert_eq!(
        synthetic_native_reconstruction(LONGER_EDID),
        NATIVE_LONGER_ESP.as_slice()
    );
    assert_eq!(
        synthetic_native_reconstruction(SHORTER_EDID),
        NATIVE_SHORTER_ESP.as_slice()
    );
    if let Some(digest) = hex_sha256(NATIVE_ORIGINAL_ESP) {
        assert_eq!(digest, NATIVE_ORIG_SHA256);
    }
    if let Some(digest) = hex_sha256(NATIVE_LONGER_ESP) {
        assert_eq!(digest, NATIVE_LONGER_SHA256);
    }
    if let Some(digest) = hex_sha256(NATIVE_SHORTER_ESP) {
        assert_eq!(digest, NATIVE_SHORTER_SHA256);
    }

    let root = Scratch::new("oracle");
    let max_name = "A".repeat(255);
    let cases: [(&str, Vec<u8>); 6] = [
        (LONGER_EDID, NATIVE_LONGER_ESP.to_vec()),
        (SHORTER_EDID, NATIVE_SHORTER_ESP.to_vec()),
        ("Z", synthetic_native_reconstruction("Z")),
        (
            "nckc33original",
            synthetic_native_reconstruction("nckc33original"),
        ),
        ("DEFAULT", synthetic_native_reconstruction("DEFAULT")),
        (&max_name, synthetic_native_reconstruction(&max_name)),
    ];
    for (i, (name, expected)) in cases.iter().enumerate() {
        let mut d = open_mem(NATIVE_ORIGINAL_ESP.to_vec(), Default::default());
        let r = d.revision();
        let h = d.select_form(&r, FILE, 0x800).unwrap().handle();
        let result = d.set_edid(&r, h, name, CancelControl::none()).unwrap();
        assert!(result.changed);
        assert_eq!(result.record_type, FOURCC_MISC);
        assert_eq!(
            (result.raw_form_id, result.published_form_id),
            (0x800, 0x800)
        );
        assert_eq!(
            (
                d.revision().generation(),
                d.revision().edit_sequence(),
                d.undo_depth(),
                d.redo_depth(),
            ),
            (2, 1, 1, 0)
        );
        assert!(d.current_selection().unwrap().is_none());
        assert!(matches!(
            d.set_edid(&r, h, ORIG_EDID, CancelControl::none()),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            d.set_edid(&d.revision(), h, ORIG_EDID, CancelControl::none()),
            Err(Error::StaleHandle)
        ));
        assert!(matches!(
            d.set_edid(&d.revision(), result.form, ORIG_EDID, CancelControl::none()),
            Err(Error::GlobEdid(Failure::DraftNotClean))
        ));
        for scope in [
            PendingScope::Misc,
            PendingScope::All,
            PendingScope::Glob,
            PendingScope::Kywd,
            PendingScope::Flst,
        ] {
            let page = d
                .all_pending_changes(
                    &d.revision(),
                    &AllPendingChangesQuery {
                        scope,
                        ..Default::default()
                    },
                    None,
                )
                .unwrap();
            assert_eq!(page.total_changes, 1);
            if matches!(scope, PendingScope::Misc | PendingScope::All) {
                assert!(matches!(
                    page.changes.as_slice(),
                    [PendingChange::MiscEdid { source }] if source.handle() == result.form
                ));
            } else {
                assert!(page.changes.is_empty());
            }
        }
        assert_misc_typed(&d, 0x800, name, &NATIVE_OBND, &NATIVE_DATA);
        assert_eq!(root.save(&mut d, &format!("edit{i}")), *expected);
        d.undo_steps(&d.revision(), 1).unwrap();
        assert_misc_typed(&d, 0x800, ORIG_EDID, &NATIVE_OBND, &NATIVE_DATA);
        assert_eq!(
            root.save(&mut d, &format!("undo{i}")),
            NATIVE_ORIGINAL_ESP.as_slice()
        );
        let current = d.select_form(&d.revision(), FILE, 0x800).unwrap().handle();
        let before = d.status();
        assert_eq!(before.redo_depth, 1);
        assert!(
            !d.set_edid(&d.revision(), current, ORIG_EDID, CancelControl::none())
                .unwrap()
                .changed
        );
        assert_eq!(before, d.status());
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), current);
        d.redo_steps(&d.revision(), 1).unwrap();
        let saved = root.save(&mut d, &format!("redo{i}"));
        assert_eq!(saved, *expected);
        let fresh = open_mem(saved, Default::default());
        assert!(!fresh.is_dirty());
        assert_eq!(fresh.undo_depth(), 0);
        assert_misc_typed(&fresh, 0x800, name, &NATIVE_OBND, &NATIVE_DATA);
    }
}

#[test]
fn synthetic_multi_record_preserves_neighbors_opaque_full_and_refuses_hedr_only() {
    let root = Scratch::new("multi");
    let obnd_a = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let obnd_b = [0xAA, 0xBB, 0xCC, 0xDD, 0, 1, 2, 3, 4, 5, 6, 7];
    let obnd_c = [0xFF; 12];
    let data_a = [0x10, 0x20, 0x30, 0x40, 0x00, 0x00, 0x80, 0x3F];
    let data_b = [0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF];
    let data_c = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80];
    let full_a = b"First Item\0";
    let full_b = b"\x80\xFE\xFF Opaque\0";
    let full_c = b"Third\0";
    let build = |with_ck_header: bool, middle: &str| {
        synthetic_misc_plugin(
            with_ck_header,
            [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0],
            &[
                synthetic_misc_record(0x800, "BeforeMisc", obnd_a, full_a, data_a, [1, 2, 3, 4]),
                synthetic_misc_record(0x801, middle, obnd_b, full_b, data_b, [5, 6, 7, 8]),
                synthetic_misc_record(0x802, "AfterMisc", obnd_c, full_c, data_c, [9, 10, 11, 12]),
            ],
        )
    };
    for (i, next_name) in ["S", "nCKc33oRIGINAL", "NckC33LongerMiddle_2"]
        .into_iter()
        .enumerate()
    {
        let mut d = open_mem(build(true, ORIG_EDID), Default::default());
        let r = d.revision();
        let h = d.find_form(FILE, 0x801).unwrap();
        let res = d.set_edid(&r, h, next_name, CancelControl::none()).unwrap();
        assert!(res.changed);
        assert_eq!((res.raw_form_id, res.published_form_id), (0x801, 0x801));
        assert_eq!(root.save(&mut d, &format!("m{i}")), build(true, next_name));
        assert_misc_typed(&d, 0x800, "BeforeMisc", &obnd_a, &data_a);
        assert_misc_typed(&d, 0x801, next_name, &obnd_b, &data_b);
        assert_misc_typed(&d, 0x802, "AfterMisc", &obnd_c, &data_c);
    }

    let mut hedr_only = open_mem(build(false, ORIG_EDID), Default::default());
    let r = hedr_only.revision();
    let h = hedr_only.select_form(&r, FILE, 0x801).unwrap().handle();
    let before = hedr_only.status();
    for name in [ORIG_EDID, "NckC33LongerMiddle_2"] {
        assert!(matches!(
            hedr_only.set_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(Failure::UnsupportedLayout))
        ));
    }
    assert_eq!(before, hedr_only.status());
    assert_eq!(hedr_only.current_selection().unwrap().unwrap().handle(), h);
}
