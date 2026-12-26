mod common;

use ck_fields::{
    OpaqueBlockReason, RemapSafety, SchemaRegistry, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID,
    FOURCC_LCTN,
};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{KeyProfile, LocalFormNumber, SessionGeneration, StableFormKey};
use ck_store::{EdidMatchMode, VersionParseState};

use common::{
    build_bundle, default_hedr, experimental_lctn_and_misc_schema, group, record, subrecord,
    tes4_record, FOURCC_MISC,
};

#[test]
fn independent_plugin_permutation_preserves_canonical_views_and_stable_keys() {
    let base = tes4_record(FILE_FLAG_ESM, default_hedr(0, 0x900), &[], &[]);

    let mut mod_a = tes4_record(0, default_hedr(2, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let a_lctn = record(
        FOURCC_LCTN,
        0,
        0x0100_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"AlphaLoc\0"),
    );
    let a_misc = record(
        FOURCC_MISC,
        0,
        0x0100_0802,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"SharedName\0"),
    );
    mod_a.extend_from_slice(&group(FOURCC_LCTN.0, 0, &a_lctn));
    mod_a.extend_from_slice(&group(FOURCC_MISC.0, 0, &a_misc));

    let mut mod_b = tes4_record(0, default_hedr(2, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let b_lctn = record(
        FOURCC_LCTN,
        0,
        0x0100_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"BetaLoc\0"),
    );
    let b_misc = record(
        FOURCC_MISC,
        0,
        0x0100_0802,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"SharedName\0"),
    );
    mod_b.extend_from_slice(&group(FOURCC_LCTN.0, 0, &b_lctn));
    mod_b.extend_from_slice(&group(FOURCC_MISC.0, 0, &b_misc));

    let schema = experimental_lctn_and_misc_schema();
    let bundle_ab = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("ModA.esp", 2, &mod_a, false),
            ("ModB.esp", 3, &mod_b, false),
        ],
        SessionGeneration::new(100),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let bundle_ba = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("ModB.esp", 3, &mod_b, false),
            ("ModA.esp", 2, &mod_a, false),
        ],
        SessionGeneration::new(101),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let reg_ab = bundle_ab.build_registry_default(&schema);
    let reg_ba = bundle_ba.build_registry_default(&schema);

    let canon_ab: Vec<StableFormKey> = reg_ab
        .forms_in_canonical_key_order()
        .iter()
        .map(|&fh| reg_ab.form(fh).unwrap().stable_key.clone())
        .collect();
    let canon_ba: Vec<StableFormKey> = reg_ba
        .forms_in_canonical_key_order()
        .iter()
        .map(|&fh| reg_ba.form(fh).unwrap().stable_key.clone())
        .collect();
    assert_eq!(canon_ab, canon_ba);

    let enc_ab: Vec<StableFormKey> = reg_ab
        .forms_in_encounter_order()
        .iter()
        .map(|&fh| reg_ab.form(fh).unwrap().stable_key.clone())
        .collect();
    let enc_ba: Vec<StableFormKey> = reg_ba
        .forms_in_encounter_order()
        .iter()
        .map(|&fh| reg_ba.form(fh).unwrap().stable_key.clone())
        .collect();
    assert_ne!(enc_ab, enc_ba);

    assert_eq!(reg_ab.record_types(), reg_ba.record_types());
    assert_eq!(reg_ab.record_types(), &[FOURCC_LCTN, FOURCC_MISC]);
    assert_eq!(
        reg_ab.edid_exact_keys_sorted(),
        reg_ba.edid_exact_keys_sorted()
    );

    let lctn_canon_ab: Vec<StableFormKey> = reg_ab
        .forms_by_type_canonical(FOURCC_LCTN)
        .into_iter()
        .map(|fh| reg_ab.form(fh).unwrap().stable_key.clone())
        .collect();
    let lctn_canon_ba: Vec<StableFormKey> = reg_ba
        .forms_by_type_canonical(FOURCC_LCTN)
        .into_iter()
        .map(|fh| reg_ba.form(fh).unwrap().stable_key.clone())
        .collect();
    assert_eq!(lctn_canon_ab, lctn_canon_ba);
}

#[test]
fn edid_ambiguity_empty_case_different_types_and_layer_edid_changes() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(6, 0x900), &[], &[]);
    let lctn_same_edid = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"SharedTag\0"),
    );
    let lctn_case_variant = record(
        FOURCC_LCTN,
        0,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"sharedtag\0"),
    );
    let lctn_empty_edid = record(
        FOURCC_LCTN,
        0,
        0x0000_0803,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"\0"),
    );
    let lctn_no_edid = record(FOURCC_LCTN, 0, 0x0000_0804, FALLOUT4_INTERNAL_VERSION, &[]);
    let lctn_renamed_in_patch = record(
        FOURCC_LCTN,
        0,
        0x0000_0805,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"OldName\0"),
    );
    let misc_same_edid = record(
        FOURCC_MISC,
        0,
        0x0000_0806,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"SharedTag\0"),
    );
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[
            lctn_same_edid.as_slice(),
            lctn_case_variant.as_slice(),
            lctn_empty_edid.as_slice(),
            lctn_no_edid.as_slice(),
            lctn_renamed_in_patch.as_slice(),
        ]
        .concat(),
    ));
    base.extend_from_slice(&group(FOURCC_MISC.0, 0, &misc_same_edid));

    let mut patch = tes4_record(0, default_hedr(1, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let patch_rename = record(
        FOURCC_LCTN,
        0,
        0x0000_0805,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"NewName\0"),
    );
    patch.extend_from_slice(&group(FOURCC_LCTN.0, 0, &patch_rename));

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(110),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&experimental_lctn_and_misc_schema());

    let exact_shared = reg.lookup_edid_exact(b"SharedTag");
    assert_eq!(exact_shared.mode, EdidMatchMode::ExactBytes);
    assert_eq!(exact_shared.versions.len(), 2);
    assert_eq!(exact_shared.forms.len(), 2);
    assert!(exact_shared.is_ambiguous);
    assert!(exact_shared.has_multiple_forms);
    assert!(exact_shared.has_multiple_types);
    assert_eq!(exact_shared.distinct_types, vec![FOURCC_LCTN, FOURCC_MISC]);

    let ci_shared = reg.lookup_edid_ascii_ci(b"SHAREDTAG");
    assert_eq!(ci_shared.mode, EdidMatchMode::AsciiCaseInsensitive);
    assert_eq!(ci_shared.versions.len(), 3);
    assert_eq!(ci_shared.forms.len(), 3);
    assert!(ci_shared.is_ambiguous);
    assert!(ci_shared.has_multiple_forms);
    assert!(ci_shared.has_multiple_types);

    let exact_empty = reg.lookup_edid_exact(b"");
    assert_eq!(exact_empty.versions.len(), 1);
    assert_eq!(reg.empty_edid_versions(), exact_empty.versions.as_slice());

    let no_edid_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x804).unwrap(),
    );
    let no_edid_form = reg.form_by_stable_key(&no_edid_key).unwrap();
    let no_edid_ver = reg.version(no_edid_form.versions[0]).unwrap();
    assert!(no_edid_ver.editor_id().is_none());

    let renamed_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x805).unwrap(),
    );
    let renamed_form = reg.form_by_stable_key(&renamed_key).unwrap();
    let layer_edids = reg.form_editor_ids(renamed_form.handle).unwrap();
    assert_eq!(layer_edids.len(), 2);
    assert_eq!(layer_edids[0].1.unwrap().text_bytes(), b"OldName");
    assert_eq!(layer_edids[1].1.unwrap().text_bytes(), b"NewName");
    assert_eq!(
        reg.lookup_edid_exact(b"OldName").forms,
        vec![renamed_form.handle]
    );
    assert_eq!(
        reg.lookup_edid_exact(b"NewName").forms,
        vec![renamed_form.handle]
    );
}

#[test]
fn default_proven_schema_keeps_lctn_opaque_and_does_not_fabricate_edid() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let lctn = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"MustStayOpaque\0"),
    );
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &lctn));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(120),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&SchemaRegistry::fallout4_proven());

    assert_eq!(reg.stats().form_count, 1);
    assert_eq!(reg.stats().distinct_exact_edid_count, 0);
    assert!(reg.lookup_edid_exact(b"MustStayOpaque").versions.is_empty());

    let fh = reg.forms_in_encounter_order()[0];
    let ver = reg.version(reg.form(fh).unwrap().versions[0]).unwrap();
    assert_eq!(
        ver.parse_state,
        VersionParseState::OpaqueRecord {
            reason: OpaqueBlockReason::UnknownRecordType
        }
    );
    assert_eq!(
        ver.remap_safety,
        RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnknownRecordType)
    );
    assert!(ver.editor_id().is_none());
}
