use ck_edit::{CreateGlobError, Editor};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Phase, Plugin, Session};

const REV: SourceRevision = SourceRevision(56);
const HEADER:&[u8;52]=b"TES4\x1c\0\0\0\0\0\0\0\0\0\0\0abcd\x83\0\x91\xffHEDR\x0c\0\0\0\x80\x3f\0\0\0\0\x01\x08\0\0CNAM\x04\0ABC\0";
const LEFT:&[u8;58]=b"GRUP\x3a\0\0\0KYWD\0\0\0\0PREVIOUSKYWD\x0a\0\0\0\0\0\0\0\0\x09\0\0ABCD\x83\0\0\0ZZZZ\x04\0\xfe\xff\0\xae";
const RIGHT:&[u8;57]=b"GRUP\x39\0\0\0MISC\0\0\0\0NEXTTAILMISC\x09\0\0\0\0\0\0\0\x01\x09\0\0DCBA\x83\0\0\0XTRA\x03\0\x80\0\xff";
const OLD:&[u8;68]=b"GRUP\x44\0\0\0GLOB\0\0\0\0OLD_TAILGLOB\x14\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x04\0Old\0FLTV\x04\0\0\0\x80\x3f";
const CHILD: &[u8; 44] =
    b"GLOB\x14\0\0\0\0\0\0\0\x01\x08\0\0\0\0\0\0\x83\0\0\0EDID\x04\0New\0FLTV\x04\0\0\0\x54\xc1";
const GROUP: &[u8; 24] = b"GRUP\x44\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0";

fn plugin(src: &MemorySource) -> Plugin<'_> {
    Plugin {
        name: b"Draft.esp",
        revision: Some(REV),
        source: src,
        active: true,
    }
}
fn source(bytes: &[u8]) -> MemorySource {
    MemorySource::from_vec(bytes.to_vec(), SourceGeneration::new(5))
}
fn input(groups: &[&[u8]], count: u8) -> Vec<u8> {
    let mut bytes = HEADER.to_vec();
    bytes[34] = count;
    for group in groups {
        bytes.extend_from_slice(group)
    }
    bytes
}
fn commit(original: &[u8], expected: &[u8], offset: usize) {
    let src = source(original);
    let mut session = Session::new(2, 32 << 20);
    let prior = session.load(&[plugin(&src)]).unwrap();
    let mut editor = Editor::new(&mut session, 1).unwrap();
    let ticket = editor
        .reserve_glob(&editor.revision(), &src, REV, "New", -13.25)
        .unwrap();
    assert_eq!(ticket.output_len(), expected.len());
    let created = editor.commit_glob(ticket).unwrap();
    assert_eq!(created.source.as_slice(), expected);
    assert_eq!(&created.source.as_slice()[offset..offset + 44], CHILD);
    assert_eq!(src.as_slice(), original);
    assert_eq!(prior.registry().plugins()[0].hedr.next_form_id, 0x801);
    let mut reopen = Session::new(1, 32 << 20);
    let fresh = reopen.load(&[plugin(&created.source)]).unwrap();
    let reg = fresh.registry();
    let p = &reg.plugins()[0];
    assert_eq!(
        (p.hedr.num_records, p.hedr.next_form_id),
        (expected[34] as u32, 0x802)
    );
    assert_eq!(p.root_groups.len(), 3);
    let f = reg.form_by_stable_key(&created.key).unwrap();
    let v = reg.version(f.versions[0]).unwrap();
    assert_eq!(v.header_span.offset, offset as u64);
    assert_eq!(v.raw_form_id(), 0x801);
    assert_eq!(v.payload_span.offset, offset as u64 + 24);
    assert_eq!(v.payload_span.len, 20);
}
#[test]
fn middle_group_grows_in_place_with_unchanged_opaque_neighbors() {
    let original = input(&[LEFT, OLD, RIGHT], 6);
    assert_eq!(original.len(), 235);
    let mut expected = input(&[LEFT, OLD, CHILD, RIGHT], 7);
    expected[38] = 2;
    expected[114] = 112;
    assert_eq!(expected.len(), 279);
    assert_eq!(&expected[126..134], b"OLD_TAIL");
    assert_eq!(&expected[222..], RIGHT);
    commit(&original, &expected, 178);
}
#[test]
fn absent_group_appends_after_unknown_bytes_without_sorting() {
    let original = input(&[RIGHT, LEFT], 4);
    let mut expected = input(&[RIGHT, LEFT, GROUP, CHILD], 6);
    expected[38] = 2;
    assert_eq!(expected.len(), 235);
    assert_eq!(&expected[167..191], GROUP);
    commit(&original, &expected, 191);
}
fn refuse(bytes: &[u8]) {
    let src = source(bytes);
    let mut session = Session::new(2, 32 << 20);
    let original = source(HEADER);
    let old = session.load(&[plugin(&original)]).unwrap();
    let reader = session.reader();
    match session.load(&[plugin(&src)]) {
        Err(err) => {
            assert!(
                matches!(
                    err.phase,
                    Phase::Masters | Phase::PrepareStore | Phase::Sources
                ),
                "{err:?}"
            );
            assert_eq!(reader.current().unwrap().generation(), old.generation());
        }
        Ok(view) => {
            let mut editor = Editor::new(&mut session, 2).unwrap();
            let rev = editor.revision();
            for _ in 0..2 {
                let err = editor
                    .reserve_glob(&rev, &src, REV, "New", -13.25)
                    .unwrap_err();
                assert_eq!(err, CreateGlobError::UnsupportedLayout);
            }
            assert_eq!(editor.revision().sequence(), rev.sequence());
            assert_eq!(editor.change_count(), 0);
            assert_eq!(reader.current().unwrap().generation(), view.generation());
        }
    }
    assert_eq!(src.as_slice(), bytes);
    assert_eq!(original.as_slice(), HEADER);
}
#[test]
fn inconsistent_counts_duplicate_glob_and_mismatched_child_are_refused() {
    for count in [0, 1, 3, 255] {
        refuse(&input(&[OLD], count))
    }
    let mut other = *OLD;
    other[36] = 4;
    refuse(&input(&[OLD, &other], 4));
    let mut wrong = *OLD;
    wrong[8..12].copy_from_slice(b"KYWD");
    refuse(&input(&[&wrong], 2));
    let mut nested = *GROUP;
    nested[4] = 92;
    refuse(&input(&[&nested, OLD], 3));
}
#[test]
fn truncated_or_inconsistent_physical_sizes_never_reach_render() {
    let bytes = input(&[OLD], 2);
    for end in [0, 23, 41, 51, 53, 75, 76, 99, 119] {
        refuse(&bytes[..end])
    }
    for (at, size) in [
        (4, 17u32),
        (56, 23),
        (56, 67),
        (56, 69),
        (80, 19),
        (80, 21),
        (56, u32::MAX),
        (80, u32::MAX),
    ] {
        let mut changed = bytes.clone();
        changed[at..at + 4].copy_from_slice(&size.to_le_bytes());
        refuse(&changed);
    }
}

#[test]
fn independent_insert_after_two_existing_children() {
    let mut extra = OLD[24..].to_vec();
    extra[12..16].copy_from_slice(&0x950u32.to_le_bytes());
    extra[30..33].copy_from_slice(b"Two");
    let mut two = OLD.to_vec();
    two[4..8].copy_from_slice(&112u32.to_le_bytes());
    two.extend(extra);
    let orig = input(&[LEFT, &two, RIGHT], 7);
    let mut expected = input(&[LEFT, &two, CHILD, RIGHT], 8);
    expected[38] = 2;
    expected[114..118].copy_from_slice(&156u32.to_le_bytes());
    commit(&orig, &expected, 222);
}
