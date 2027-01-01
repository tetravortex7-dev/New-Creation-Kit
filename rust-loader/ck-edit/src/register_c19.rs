use super::*;
use crate::Editor;
use ck_io::SourceGeneration;
use ck_session::{Plugin, Session};

const REV: SourceRevision = SourceRevision(7);
const Z: &[u8] = b"Z.esm";
const A: &[u8] = b"A.esm";
const ACTIVE: &[u8] = b"Draft.esp";
const EMPTY: &[u8; 42] =
    b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0";
const ORDERED:&[u8;94]=b"TES4\x46\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0MAST\x06\0Z.esm\0DATA\x08\0\0\0\0\0\0\0\0\0MAST\x06\0A.esm\0DATA\x08\0\0\0\0\0\0\0\0\0";
const ADDED:&[u8;68]=b"GRUP\x44\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0GLOB\x14\0\0\0\0\0\0\0\0\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x04\0New\0FLTV\x04\0\0\0\0\x80";

fn memory(data: &[u8]) -> MemorySource {
    MemorySource::from_vec(data.to_vec(), SourceGeneration::new(1))
}

fn plugin<'a>(name: &'a [u8], source: &'a MemorySource) -> Plugin<'a> {
    Plugin {
        name,
        source,
        active: name == ACTIVE,
        revision: Some(REV),
    }
}

fn parent() -> MemorySource {
    let mut raw = *EMPTY;
    raw[8] = 1;
    memory(&raw)
}

fn prepare<'a>(
    reg: &FormRegistry,
    active: &'a MemorySource,
    parents: &[(&MemorySource, SourceRevision)],
) -> Result<GlobEnvelope<'a>, CreateGlobError> {
    GlobEnvelope::prepare(reg, active, REV, parents, "New", -0.)
}

#[test]
fn ordered_header_exact_child_group_offset_and_independent_reopen() {
    let z = parent();
    let a = parent();
    let active = memory(ORDERED);
    let mut session = Session::new(2, 32 << 20);
    let old = session
        .load(&[plugin(Z, &z), plugin(A, &a), plugin(ACTIVE, &active)])
        .unwrap();
    let parents = [(&z, REV), (&a, REV)];
    let plan = prepare(old.registry(), &active, &parents).unwrap();
    assert_eq!(plan.output_len(), 162);
    assert_eq!(plan.key().local().raw(), 0x800);
    assert_eq!(plan.key().namespace().raw_name(), "Draft.esp");
    assert!(matches!(plan.render(161), Err(Limit)));
    let result = prepare(old.registry(), &active, &parents)
        .unwrap()
        .render(162)
        .unwrap();
    let mut expected = ORDERED.to_vec();
    expected[34] = 2;
    expected[38] = 1;
    expected.extend(ADDED);
    assert_eq!(result.bytes, expected);
    assert_eq!(result.bytes.capacity(), 162);
    assert_eq!(&result.bytes[42..94], &ORDERED[42..]);
    assert_eq!(&result.bytes[94..98], b"GRUP");
    assert_eq!(&result.bytes[118..122], b"GLOB");
    assert_eq!(&result.bytes[130..134], &[0, 8, 0, 2]);
    assert_eq!(active.as_slice(), ORDERED);
    assert_eq!(z.as_slice(), parent().as_slice());
    assert_eq!(a.as_slice(), parent().as_slice());
    assert_eq!(
        session.reader().current().unwrap().generation(),
        old.generation()
    );
    assert!(old.forms().is_empty());
    let mut editor = Editor::new(&mut session, 2).unwrap();
    assert_eq!(
        editor
            .reserve_glob(&editor.revision(), &active, REV, "New", -0.)
            .unwrap_err(),
        UnsupportedPlugin
    );
    let created = memory(&result.bytes);
    let mut independent = Session::new(1, 32 << 20);
    let fresh = independent
        .load(&[plugin(Z, &z), plugin(A, &a), plugin(ACTIVE, &created)])
        .unwrap();
    let reg = fresh.registry();
    let p = &reg.plugins()[2];
    assert_eq!((p.hedr.num_records, p.hedr.next_form_id), (2, 0x801));
    assert_eq!((p.all_groups.len(), p.versions.len()), (1, 1));
    let v = reg.version(p.versions[0]).unwrap();
    assert_eq!(v.raw_form_id(), 0x02000800);
    assert_eq!(
        reg.form(v.form_handle).unwrap().stable_key,
        result.candidate.key
    );
    assert_eq!(
        prepare(reg, &created, &parents).unwrap_err(),
        UnsupportedLayout
    );
}

#[test]
fn single_master_ordered_slot_and_closed_public_boundary() {
    let z = parent();
    let mut raw = ORDERED[..68].to_vec();
    raw[4] = 44;
    let active = memory(&raw);
    let mut session = Session::new(1, 32 << 20);
    let view = session
        .load(&[plugin(Z, &z), plugin(ACTIVE, &active)])
        .unwrap();
    let result = prepare(view.registry(), &active, &[(&z, REV)])
        .unwrap()
        .render(136)
        .unwrap();
    raw[34] = 2;
    raw[38] = 1;
    raw.extend(ADDED);
    raw[107] = 1;
    assert_eq!(result.bytes, raw);
    assert_eq!(
        prepare(view.registry(), &active, &[]).unwrap_err(),
        UnsupportedPlugin
    );
}

#[test]
fn bound_instances_revision_and_master_order_are_mandatory() {
    let z = parent();
    let a = parent();
    let active = memory(ORDERED);
    let mut session = Session::new(1, 32 << 20);
    let view = session
        .load(&[plugin(Z, &z), plugin(A, &a), plugin(ACTIVE, &active)])
        .unwrap();
    let reg = view.registry();
    for parents in [[(&a, REV), (&z, REV)], [(&z, SourceRevision(6)), (&a, REV)]] {
        assert_eq!(prepare(reg, &active, &parents).unwrap_err(), SourceMismatch);
    }
    let parents = [(&z, REV), (&a, REV)];
    assert_eq!(
        prepare(reg, &memory(ORDERED), &parents).unwrap_err(),
        SourceMismatch
    );
    assert_eq!(
        GlobEnvelope::prepare(reg, &active, SourceRevision(8), &parents, "New", 0.).unwrap_err(),
        SourceMismatch
    );
    assert_eq!(
        prepare(reg, &active, &parents[..1]).unwrap_err(),
        UnsupportedPlugin
    );
    assert_eq!(active.as_slice(), ORDERED);
}

#[test]
fn nonzero_data_and_noncanonical_declared_headers_refuse_without_repair() {
    let z = parent();
    let a = parent();
    for offset in [22, 38, 60, 93] {
        let mut raw = *ORDERED;
        raw[offset] = 1;
        let active = memory(&raw);
        let mut session = Session::new(1, 32 << 20);
        let view = session
            .load(&[plugin(Z, &z), plugin(A, &a), plugin(ACTIVE, &active)])
            .unwrap();
        assert_eq!(
            prepare(view.registry(), &active, &[(&z, REV), (&a, REV)]).unwrap_err(),
            UnsupportedLayout
        );
        assert_eq!(active.as_slice(), raw);
    }
}

#[test]
fn arithmetic_and_allocation_boundaries() {
    assert_eq!(reserve_output(MAX_BYTES + 1, usize::MAX), Err(Limit));
    assert_eq!(
        reserve_output(MAX_BYTES, usize::MAX).unwrap().capacity(),
        16 << 20
    );
    assert_eq!(reserve_output(usize::MAX, usize::MAX), Err(Limit));
    assert_eq!(grown_size(42, 66, 44), Ok(68));
    assert_eq!(grown_size(80, 40, 44), Err(UnsupportedLayout));
    assert_eq!(grown_size(0, 23, 44), Err(UnsupportedLayout));
    assert_eq!(grown_size(0, u32::MAX as usize, 1), Err(Limit));
    assert_eq!(output_size(usize::MAX, 1), Err(Limit));
    assert_eq!(updated_count(u32::MAX - 1, false), Err(Limit));
    assert_eq!(updated_count(u32::MAX, true), Err(Limit));
    assert_eq!(updated_count(u32::MAX - 1, true), Ok(u32::MAX));
    let source = memory(EMPTY);
    let mut session = Session::new(1, 32 << 20);
    let view = session.load(&[plugin(ACTIVE, &source)]).unwrap();
    let plan = || prepare(view.registry(), &source, &[]).unwrap();
    assert_eq!(plan().output_len(), 110);
    assert!(matches!(plan().render(109), Err(Limit)));
    let result = plan().render(110).unwrap();
    assert_eq!(result.bytes.capacity(), 110);
    assert_eq!(source.as_slice(), EMPTY);
}

#[test]
fn c17_parent_definitions_occupy_edids_but_do_not_consume_the_child_cursor() {
    let mut z_bytes = parent().as_slice().to_vec();
    z_bytes[34] = 2;
    z_bytes[38] = 1;
    z_bytes.extend(ADDED);
    z_bytes[81] = 0;
    let z = memory(&z_bytes);
    let a = parent();
    let active = memory(ORDERED);
    let mut session = Session::new(2, 32 << 20);
    let view = session
        .load(&[plugin(Z, &z), plugin(A, &a), plugin(ACTIVE, &active)])
        .unwrap();
    let parents = [(&z, REV), (&a, REV)];
    let plan =
        |name: &str| GlobEnvelope::prepare(view.registry(), &active, REV, &parents, name, -0.);
    assert_eq!(plan("nEW").unwrap_err(), EditorIdCollision);
    let result = plan("Own").unwrap().render(162).unwrap();
    let mut expected = ORDERED.to_vec();
    expected[34] = 2;
    expected[38] = 1;
    expected.extend(ADDED);
    expected[148..151].copy_from_slice(b"Own");
    assert_eq!(result.bytes, expected);
    assert_eq!(z.as_slice(), z_bytes);
    assert_eq!(active.as_slice(), ORDERED);
}

fn reject_parent(bytes: &[u8], count: u32, records: usize, groups: usize) {
    let z = memory(bytes);
    let a = parent();
    let active = memory(ORDERED);
    let mut session = Session::new(2, 32 << 20);
    let view = session
        .load(&[plugin(Z, &z), plugin(A, &a), plugin(ACTIVE, &active)])
        .unwrap();
    let p = &view.registry().plugins()[0];
    assert_eq!(
        (p.hedr.num_records, p.versions.len(), p.all_groups.len()),
        (count, records, groups)
    );
    assert_eq!(
        GlobEnvelope::prepare(
            view.registry(),
            &active,
            REV,
            &[(&z, REV), (&a, REV)],
            "Own",
            0.
        )
        .unwrap_err(),
        UnsupportedLayout
    );
    assert_eq!(z.as_slice(), bytes);
    assert_eq!(active.as_slice(), ORDERED);
}

#[test]
fn parent_declared_count_without_physical_entries() {
    let mut bytes = parent().as_slice().to_vec();
    bytes[34] = 37;
    reject_parent(&bytes, 37, 0, 0);
}

#[test]
fn parent_mislabeled_group_with_matching_count() {
    let mut bytes = parent().as_slice().to_vec();
    bytes[34] = 2;
    bytes[38] = 1;
    bytes.extend(ADDED);
    bytes[81] = 0;
    bytes[50..54].copy_from_slice(b"KYWD");
    reject_parent(&bytes, 2, 1, 1);
}

#[test]
fn parent_duplicate_groups_with_distinct_form_ids() {
    let mut bytes = parent().as_slice().to_vec();
    bytes[34] = 4;
    bytes[38] = 2;
    for id in 0..2 {
        let start = bytes.len();
        bytes.extend(ADDED);
        bytes[start + 39] = 0;
        bytes[start + 36] = id;
        bytes[start + 54] = b'A' + id;
    }
    reject_parent(&bytes, 4, 2, 2);
}

#[test]
fn parent_nested_and_repeated_non_glob_groups() {
    let mut bytes = parent().as_slice().to_vec();
    bytes[34] = 2;
    for _ in 0..2 {
        bytes.extend(&ADDED[..24]);
        let start = bytes.len() - 24;
        bytes[start + 4] = 24;
        bytes[start + 8..start + 12].copy_from_slice(b"KYWD");
    }
    reject_parent(&bytes, 2, 0, 2);
    bytes[46] = 48;
    reject_parent(&bytes, 2, 0, 2);
}
