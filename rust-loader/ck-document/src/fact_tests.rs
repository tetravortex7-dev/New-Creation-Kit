use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::*;

#[test]
fn fact_same_key_opaque_only_diff_and_shared_budget() {
    let input = |patch: bool| {
        let (name, header) = if patch {
            ("Patch.esp", tes4(0, 1, &[b"Base.esm\0"]))
        } else {
            ("Base.esm", tes4(ck_format::FILE_FLAG_ESM, 1, &[]))
        };
        let mut parts = [
            sub(b"EDID", b"F\0"),
            sub(b"DATA", &[0; 4]),
            sub(b"XNAM", &[patch as u8; 12]),
        ];
        if patch {
            parts.reverse();
        }
        PluginInput::from_memory(
            name,
            [
                header,
                group(b"FACT", &[record(b"FACT", 0x800, 0, &parts.concat())]),
            ]
            .concat(),
            patch,
        )
    };
    let doc = open_doc(vec![input(false), input(true)]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x800)
        .unwrap();
    let base = doc
        .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
        .unwrap();
    let pair = [
        VersionSelector::Handle(base.version.provenance.handle),
        VersionSelector::Index(1),
    ];
    let cmp = doc.compare_typed_versions(&rev, &sel, pair).unwrap();
    assert!(!cmp.sides[0].provenance.is_winner);
    assert!(cmp.sides[1].provenance.is_winner);
    assert!(!cmp.full_record_equality_claimed);
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::FactV131 {
            any_known_field_different: false,
            opaque_fields_compared: false,
            left_opaque_fields: 1,
            right_opaque_fields: 1,
            ..
        }
    ));
    let exact = std::mem::size_of::<TypedVersionComparison>()
        + 2 * std::mem::size_of::<TypedOpaqueField>()
        + 4;
    assert_eq!(cmp.result_bytes, exact);
    doc.compare_typed_versions_with_budget(&rev, &sel, pair, exact)
        .unwrap();
    assert!(
        matches!(doc.compare_typed_versions_with_budget(&rev,&sel,pair,exact-1),Err(Error::ResultBudgetExceeded{requested_bytes,..}) if requested_bytes==exact)
    );
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
fn legacy_fact_physical_version_and_shared_budget() {
    let body = [
        sub(b"EDID", b"F\0"),
        sub(b"DATA", &[0; 4]),
        sub(b"RNAM", b"opaque"),
    ]
    .concat();
    let mut rec = record(b"FACT", 0x800, 0, &body);
    rec[20] = 40;
    let bytes = [tes4(0, 1, &[]), group(b"FACT", &[rec])].concat();
    let doc = open_doc(vec![PluginInput::from_memory("Legacy.esp", bytes, true)]);
    let r = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&r, "Legacy.esp", 0x800)
        .unwrap();
    let winner = doc.inspect_typed_selection(&r, &sel).unwrap();
    assert_eq!(winner.winner_internal_version, Some(40));
    assert!(matches!(
        winner.payload,
        TypedInspectionPayload::FactLegacy { .. }
    ));
    let version = doc
        .inspect_typed_version(&r, &sel, VersionSelector::Index(0))
        .unwrap()
        .version;
    assert_eq!(version.provenance.internal_version, 40);
    assert!(matches!(
        version.payload,
        TypedVersionPayload::FactLegacy { .. }
    ));
    let pair = [VersionSelector::Handle(version.provenance.handle); 2];
    let exact = size_of::<TypedVersionComparison>() + 2 * (size_of::<TypedOpaqueField>() + 2);
    assert!(
        matches!(doc.compare_typed_versions_with_budget(&r,&sel,pair,exact-1),Err(Error::ResultBudgetExceeded{requested_bytes,..}) if requested_bytes==exact)
    );
    let cmp = doc
        .compare_typed_versions_with_budget(&r, &sel, pair, exact)
        .unwrap();
    assert_eq!(cmp.result_bytes, exact);
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::FactLegacy {
            any_known_field_different: false,
            opaque_fields_compared: false,
            ..
        }
    ));
    assert!(!doc.is_dirty());
    doc.check_revision(&r).unwrap();
}
