use super::*;

pub(super) fn loaded_gmst_bits(doc: &Document, form: FormHandle) -> (GmstNumericKind, u32) {
    let TypedInspectionPayload::GmstV131 { fields, .. } = doc
        .inspect_typed_form(&doc.revision(), form)
        .unwrap()
        .payload
    else {
        panic!("expected GmstV131");
    };
    match fields.data.unwrap() {
        GmstData::Float(v) => (GmstNumericKind::Float, v.raw_bits()),
        GmstData::IntegerI(v) => (GmstNumericKind::IntegerI, v.raw_u32()),
        GmstData::IntegerU(v) => (GmstNumericKind::IntegerU, v.raw_u32()),
        GmstData::LocalizedStringId(_) | GmstData::Unsupported { .. } => {
            panic!("unexpected unsupported gmst")
        }
    }
}

#[test]
fn gmst_only_reopen_rejects_unchanged_data() {
    let plugin = |bits| {
        active(
            [
                tes4(0, 1, &[]),
                group(
                    b"GMST",
                    &[record(b"GMST", 0x801, 0, &gmst_body(b"fRate\0", bits))],
                ),
            ]
            .concat(),
        )
    };
    let mut doc = plugin(0);
    let form = doc.find_form("Test.esp", 0x801).unwrap();
    set_gmst(&mut doc, form, 1).unwrap();
    let state = doc.state.as_ref().unwrap();
    let verify = |bits| state.verify_reopen(&plugin(bits).state.unwrap().pinned);
    verify(1).unwrap();
    assert!(matches!(
        verify(0),
        Err(Error::Save(ck_save::Error::Mismatch))
    ));
}
