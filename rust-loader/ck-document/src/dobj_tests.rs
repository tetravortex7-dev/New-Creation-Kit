use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::*;
use std::mem::size_of;

#[test]
fn dobj_order_opaque_and_shared_budget() {
    let body = [
        sub(b"EDID", b"unknown"),
        sub(b"DNAM", b"ABCD\x01\0\0\0ABCD\0\0\0\0ABCD\x01\0\0\0"),
    ]
    .concat();
    let bytes = [
        tes4(0, 1, &[]),
        group(b"DOBJ", &[record(b"DOBJ", 0x800, 0, &body)]),
    ]
    .concat();
    let doc = open_doc(vec![PluginInput::from_memory("Test.esp", bytes, true)]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Test.esp", 0x800)
        .unwrap();
    let winner = doc.inspect_typed_selection(&rev, &sel).unwrap();
    let TypedInspectionPayload::DobjV131 {
        fields,
        opaque_fields,
        ..
    } = winner.payload
    else {
        panic!()
    };
    assert_eq!(opaque_fields[0].framing.tag.0, *b"EDID");
    let entries = fields.dnam.unwrap().entries;
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0], entries[2]);
    assert_eq!(
        entries[1],
        DobjEntry {
            code: *b"ABCD",
            raw_u32: 0
        }
    );
    let selectors = [VersionSelector::Index(0); 2];
    let exact = size_of::<TypedVersionComparison>() + 2 * (size_of::<TypedOpaqueField>() + 24);
    let cmp = doc
        .compare_typed_versions_with_budget(&rev, &sel, selectors, exact)
        .unwrap();
    assert_eq!(cmp.result_bytes, exact);
    assert!(
        matches!(doc.compare_typed_versions_with_budget(&rev,&sel,selectors,exact-1),Err(Error::ResultBudgetExceeded{requested_bytes,..}) if requested_bytes==exact)
    );
    assert!(!doc.is_dirty());
    assert!(doc.check_revision(&rev).is_ok());
}
