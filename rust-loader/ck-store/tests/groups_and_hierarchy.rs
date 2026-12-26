mod common;

use ck_fields::{SchemaRegistry, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID};
use ck_format::{GroupType, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, LocalFormNumber, SessionGeneration, StableFormKey};
use ck_store::{ChildGroupMergeStatus, GroupChildItem, GroupParentResolution, PluginIdx};

use common::{
    build_bundle, default_hedr, group, record, schema_with_edid_types, subrecord, tes4_record,
    FOURCC_CELL, FOURCC_DIAL, FOURCC_INFO, FOURCC_REFR, FOURCC_WRLD,
};

#[test]
fn nested_wrld_cell_dial_empty_and_unknown_groups_preserve_physical_tree_without_merging() {
    let wrld_id: u32 = 0x0000_0810;
    let cell_id: u32 = 0x0000_0820;
    let refr_perm_id: u32 = 0x0000_0830;
    let refr_temp_id: u32 = 0x0000_0831;
    let dial_id: u32 = 0x0000_0840;
    let info_id: u32 = 0x0000_0841;

    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(6, 0x900), &[], &[]);
    let wrld_rec = record(
        FOURCC_WRLD,
        0,
        wrld_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TestWorld\0"),
    );
    let cell_rec = record(
        FOURCC_CELL,
        0,
        cell_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TestCell\0"),
    );
    let refr_perm = record(
        FOURCC_REFR,
        0,
        refr_perm_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"PermRef\0"),
    );
    let refr_temp = record(
        FOURCC_REFR,
        0,
        refr_temp_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TempRef\0"),
    );
    let g_perm = group(cell_id.to_le_bytes(), 8, &refr_perm);
    let g_temp = group(cell_id.to_le_bytes(), 9, &refr_temp);
    let g_vis_empty = group(cell_id.to_le_bytes(), 10, &[]);
    let g_cell_children = group(
        cell_id.to_le_bytes(),
        6,
        &[g_perm.as_slice(), g_temp.as_slice(), g_vis_empty.as_slice()].concat(),
    );
    let g_ext_sub = group(
        [1, 0, 2, 0],
        5,
        &[cell_rec.as_slice(), g_cell_children.as_slice()].concat(),
    );
    let g_ext_block = group([0, 0, 0, 0], 4, &g_ext_sub);
    let g_wrld_children = group(wrld_id.to_le_bytes(), 1, &g_ext_block);
    let g_top_wrld = group(
        FOURCC_WRLD.0,
        0,
        &[wrld_rec.as_slice(), g_wrld_children.as_slice()].concat(),
    );

    let dial_rec = record(
        FOURCC_DIAL,
        0,
        dial_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TestDial\0"),
    );
    let info_rec = record(
        FOURCC_INFO,
        0,
        info_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TestInfo\0"),
    );
    let g_topic_children = group(dial_id.to_le_bytes(), 7, &info_rec);
    let g_top_dial = group(
        FOURCC_DIAL.0,
        0,
        &[dial_rec.as_slice(), g_topic_children.as_slice()].concat(),
    );
    let g_empty_sibling = group(*b"MISC", 0, &[]);
    let g_unknown_type = group(*b"UNKN", 99, &[]);

    base.extend_from_slice(&g_top_wrld);
    base.extend_from_slice(&g_top_dial);
    base.extend_from_slice(&g_empty_sibling);
    base.extend_from_slice(&g_unknown_type);

    let mut patch = tes4_record(0, default_hedr(2, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let patch_wrld_override = record(
        FOURCC_WRLD,
        0,
        wrld_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TestWorldPatched\0"),
    );
    let patch_refr_temp = record(
        FOURCC_REFR,
        0,
        refr_temp_id,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"TempRefPatched\0"),
    );
    let patch_g_temp = group(cell_id.to_le_bytes(), 9, &patch_refr_temp);
    let patch_g_cell_children = group(cell_id.to_le_bytes(), 6, &patch_g_temp);
    let patch_g_wrld_top = group(
        FOURCC_WRLD.0,
        0,
        &[
            patch_wrld_override.as_slice(),
            patch_g_cell_children.as_slice(),
        ]
        .concat(),
    );
    patch.extend_from_slice(&patch_g_wrld_top);

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(200),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = schema_with_edid_types(&[
        FOURCC_WRLD,
        FOURCC_CELL,
        FOURCC_REFR,
        FOURCC_DIAL,
        FOURCC_INFO,
    ]);
    let reg = bundle.build_registry_default(&schema);

    assert_eq!(reg.physical_plugin_root_groups(PluginIdx(0)).len(), 4);
    assert_eq!(reg.physical_plugin_root_groups(PluginIdx(1)).len(), 1);

    let unknown_root = reg.physical_plugin_root_groups(PluginIdx(0))[3];
    assert_eq!(
        reg.group(unknown_root).unwrap().group_type(),
        GroupType::Unknown(99)
    );
    let empty_root = reg.physical_plugin_root_groups(PluginIdx(0))[2];
    assert!(reg.group(empty_root).unwrap().children.is_empty());

    let refr_temp_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(refr_temp_id).unwrap(),
    );
    let refr_form = reg.form_by_stable_key(&refr_temp_key).unwrap();
    assert_eq!(refr_form.versions.len(), 2);

    let base_path = reg.version_group_path(refr_form.versions[0]).unwrap();
    assert_eq!(base_path.len(), 6);
    let base_path_types: Vec<GroupType> = base_path
        .iter()
        .map(|&gh| reg.group(gh).unwrap().group_type())
        .collect();
    assert_eq!(
        base_path_types,
        vec![
            GroupType::Top,
            GroupType::WorldChildren,
            GroupType::ExteriorCellBlock,
            GroupType::ExteriorCellSubBlock,
            GroupType::CellChildren,
            GroupType::CellTemporaryChildren,
        ]
    );

    let cell_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(cell_id).unwrap(),
    );
    let cell_form = reg.form_by_stable_key(&cell_key).unwrap();
    assert_eq!(cell_form.versions.len(), 1);

    let cell_children_view = reg.child_groups_for_parent(&cell_key);
    assert_eq!(
        cell_children_view.merge_status,
        ChildGroupMergeStatus::UnmergedPhysicalTrees
    );
    assert_eq!(
        cell_children_view.parent_form_handle,
        Some(cell_form.handle)
    );
    assert_eq!(cell_children_view.occurrences.len(), 6);

    let base_occ: Vec<_> = cell_children_view
        .occurrences
        .iter()
        .filter(|o| o.plugin_idx == PluginIdx(0))
        .collect();
    let patch_occ: Vec<_> = cell_children_view
        .occurrences
        .iter()
        .filter(|o| o.plugin_idx == PluginIdx(1))
        .collect();
    assert_eq!(base_occ.len(), 4);
    assert_eq!(patch_occ.len(), 2);
    assert!(base_occ
        .iter()
        .all(|o| o.parent_present_in_same_plugin && o.parent_present_in_registry));
    assert!(patch_occ
        .iter()
        .all(|o| !o.parent_present_in_same_plugin && o.parent_present_in_registry));

    let wrld_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(wrld_id).unwrap(),
    );
    let wrld_children_view = reg.child_groups_for_parent(&wrld_key);
    assert_eq!(wrld_children_view.occurrences.len(), 1);
    assert_eq!(wrld_children_view.occurrences[0].plugin_idx, PluginIdx(0));
    assert_eq!(
        wrld_children_view.merge_status,
        ChildGroupMergeStatus::UnmergedPhysicalTrees
    );
}

#[test]
fn orphan_child_groups_unresolved_parent_labels_and_unkeyed_records_do_not_fabricate_parents() {
    let missing_parent_id: u32 = 0x0000_0999;
    let refr_id: u32 = 0x0000_0855;

    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(2, 0x900), &[], &[]);
    let orphan_child_rec = record(FOURCC_REFR, 0, refr_id, FALLOUT4_INTERNAL_VERSION, &[]);
    let g_orphan_cell_temp = group(missing_parent_id.to_le_bytes(), 9, &orphan_child_rec);
    let null_form_rec = record(FOURCC_REFR, 0, 0x0000_0000, FALLOUT4_INTERNAL_VERSION, &[]);
    let g_null_parent = group(0u32.to_le_bytes(), 6, &null_form_rec);
    let g_oob_parent = group(0x0500_0123u32.to_le_bytes(), 7, &[]);

    base.extend_from_slice(&g_orphan_cell_temp);
    base.extend_from_slice(&g_null_parent);
    base.extend_from_slice(&g_oob_parent);

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(210),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&SchemaRegistry::fallout4_proven());

    let missing_key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(missing_parent_id).unwrap(),
    );
    assert!(reg.form_by_stable_key(&missing_key).is_none());
    assert_eq!(reg.stats().form_count, 1);

    assert_eq!(reg.orphan_parent_groups().len(), 1);
    let orphan_gh = reg.orphan_parent_groups()[0];
    let orphan_view = reg.child_groups_for_parent(&missing_key);
    assert_eq!(orphan_view.parent_form_handle, None);
    assert_eq!(orphan_view.occurrences.len(), 1);
    assert_eq!(orphan_view.occurrences[0].group_handle, orphan_gh);
    assert!(!orphan_view.occurrences[0].parent_present_in_same_plugin);
    assert!(!orphan_view.occurrences[0].parent_present_in_registry);

    assert_eq!(reg.unresolved_parent_groups().len(), 2);
    let null_gh = reg.unresolved_parent_groups()[0];
    let oob_gh = reg.unresolved_parent_groups()[1];
    assert!(matches!(
        reg.group(null_gh)
            .unwrap()
            .parent_target
            .as_ref()
            .unwrap()
            .resolution,
        GroupParentResolution::Null
    ));
    assert!(matches!(
        reg.group(oob_gh)
            .unwrap()
            .parent_target
            .as_ref()
            .unwrap()
            .resolution,
        GroupParentResolution::Unresolved(_)
    ));

    assert_eq!(reg.unkeyed_records_in_load_order().len(), 1);
    let uh = reg.unkeyed_records_in_load_order()[0];
    assert!(reg
        .unkeyed_record(uh)
        .unwrap()
        .form_id_fact
        .resolution
        .is_null());
    assert_eq!(reg.unkeyed_group_path(uh).unwrap(), vec![null_gh]);
    assert_eq!(
        reg.group(null_gh).unwrap().children,
        vec![GroupChildItem::UnkeyedRecord(uh)]
    );
}
