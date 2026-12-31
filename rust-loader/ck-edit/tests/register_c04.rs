mod support;
use ck_edit::{prove_glob, CreateGlobError::*, Editor, Error, Operation};
use ck_fields::{build_single_glob_esp, GlobCandidateError};
use ck_io::{sha256, ByteSource, ImmutabilityGuarantee, MemorySource, SourceError, SourceIdentity};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session as Writer};
use support::*;

const REV: SourceRevision = SourceRevision(7);

fn empty() -> Vec<u8> {
    let mut bytes = envelope(&[]);
    bytes[30..34].copy_from_slice(&1f32.to_le_bytes());
    bytes[38..42].copy_from_slice(&0x800u32.to_le_bytes());
    bytes
}

fn one() -> Vec<u8> {
    build_single_glob_esp("Draft.esp", "C02_Probe", -13.25, 116)
        .unwrap()
        .bytes
}

fn loaded(src: &MemorySource) -> Writer {
    let mut s = Writer::new(3, 32 << 20);
    s.load(&[plugin(src, true)]).unwrap();
    s
}

fn state(e: &Editor<'_>, src: &MemorySource) -> (u64, u64, usize, usize, usize, u32, u32, Vec<u8>) {
    let p = &e.base().registry().plugins()[0];
    assert_eq!(src.identity(), &p.source_identity);
    (
        e.revision().sequence(),
        e.base().generation(),
        e.undo_depth(),
        e.group_history_bytes(),
        e.change_count(),
        p.hedr.num_records,
        p.hedr.next_form_id,
        src.as_slice().to_vec(),
    )
}

#[test]
fn committed_bytes_match_c03_and_new_handle_proves_exact_value() {
    let src = source(empty());
    let mut s = loaded(&src);
    let reader = s.reader();
    let old = reader.current().unwrap();
    let mut e = Editor::new(&mut s, 3).unwrap();
    let rev = e.revision();
    let token = e
        .reserve_glob(&rev, &src, REV, "C02_Probe", -13.25)
        .unwrap();
    assert_eq!(token.key().local().raw(), 0x800);
    assert!(reader.current().unwrap().forms().is_empty());
    let created = e.commit_glob(token).unwrap();
    assert_eq!(created.source.as_slice(), one());
    if let Some(digest) = sha256(created.source.as_slice()) {
        let hex = digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert_eq!(
            hex,
            "669465a384c45896c606f5ff5f28a08a589f27a4c1da969e374e40160e68f41b"
        );
        println!("C03 SHA-256 {hex}");
    }
    assert_eq!(src.as_slice(), empty());
    assert!(old.forms().is_empty());
    assert_eq!(created.revision.sequence(), 1);
    assert_eq!(created.source_revision, SourceRevision(8));
    assert_eq!(e.undo_depth(), 0);
    let now = reader.current().unwrap();
    assert_eq!(now.generation(), old.generation() + 1);
    assert_eq!(now.forms().len(), 1);
    assert_eq!(
        now.registry().form_handle_by_stable_key(&created.key),
        Some(created.form)
    );
    let proof = prove_glob(
        &now,
        e.form_row(created.form).unwrap(),
        created.form,
        &created.source,
        created.source_revision,
    )
    .unwrap();
    assert_eq!(proof.original(), (-13.25f32).to_bits());
    assert_eq!(
        e.reserve_glob(&rev, &src, REV, "Other", 1.).unwrap_err(),
        Edit(Error::StaleRevision)
    );
    assert_eq!(
        e.reserve_glob(&e.revision(), &src, REV, "Other", 1.)
            .unwrap_err(),
        SourceMismatch
    );
}

#[test]
fn insertion_updates_only_count_cursor_and_group_size_preserving_following_group() {
    let mut bytes = one();
    bytes.extend_from_slice(
        &envelope(&[(
            b"KYWD",
            vec![record(b"KYWD", 0x900, &sub(b"EDID", b"Keep\0"))],
        )])[42..],
    );
    bytes[34..38].copy_from_slice(&4u32.to_le_bytes());
    bytes[58..66].copy_from_slice(b"metadata");
    let src = source(bytes.clone());
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 4).unwrap();
    let old = e.base().clone();
    let old_id = find(&old, 0x900);
    let token = e.reserve_glob(&e.revision(), &src, REV, "B", -0.).unwrap();
    let result = e.commit_glob(token).unwrap();
    let mut expected = bytes.clone();
    expected[34..38].copy_from_slice(&5u32.to_le_bytes());
    expected[38..42].copy_from_slice(&0x802u32.to_le_bytes());
    expected[46..50].copy_from_slice(&116u32.to_le_bytes());
    let new = record(
        b"GLOB",
        0x801,
        &[sub(b"EDID", b"B\0"), sub(b"FLTV", &(-0f32).to_le_bytes())].concat(),
    );
    expected.splice(116..116, new);
    assert_eq!(result.source.as_slice(), expected);
    assert_eq!(src.as_slice(), bytes);
    assert_eq!(e.form_row(old_id), Err(Error::UnknownForm));
    assert_eq!(find(&old, 0x900), old_id);
    assert_ne!(find(e.base(), 0x900), old_id);
    assert_eq!(find(e.base(), 0x801), result.form);
    assert_eq!(e.base().registry().groups_in_load_order().len(), 2);
    assert_eq!(e.base().forms().len(), 3);
    assert_eq!(
        e.reserve_glob(
            &e.revision(),
            &result.source,
            result.source_revision,
            "Next",
            1.
        )
        .unwrap()
        .key()
        .local()
        .raw(),
        0x802
    );
}

#[test]
fn drop_cancels_and_simultaneous_reservation_cannot_claim_same_cursor() {
    let src = source(empty());
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 2).unwrap();
    let before = state(&e, &src);
    let rev = e.revision();
    let token = e.reserve_glob(&rev, &src, REV, "A", 0.).unwrap();
    assert_eq!(
        e.reserve_glob(&rev, &src, REV, "B", 1.).unwrap_err(),
        Reserved
    );
    let key = token.key().clone();
    drop(token);
    assert_eq!(before, state(&e, &src));
    assert_eq!(
        e.reserve_glob(&rev, &src, REV, "B", 1.).unwrap().key(),
        &key
    );
}

#[test]
fn stale_after_scalar_edit_preserves_delta_and_undo() {
    let src = source(one());
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 3).unwrap();
    let rev = e.revision();
    let token = e.reserve_glob(&rev, &src, REV, "Other", 1.).unwrap();
    let proof = prove_glob(e.base(), 0, find(e.base(), 0x800), &src, REV).unwrap();
    let r = e.apply(&rev, Operation::SetGlobFltv(proof, 42)).unwrap();
    let before = state(&e, &src);
    assert_eq!(
        e.commit_glob(token).unwrap_err(),
        Edit(Error::StaleRevision)
    );
    assert_eq!(
        e.reserve_glob(&r, &src, REV, "B", 2.).unwrap_err(),
        DraftNotClean
    );
    assert_eq!(state(&e, &src), before);
    assert_eq!(e.glob_changes().next().unwrap().after, 42);
    e.undo(&r).unwrap();
    assert_eq!(e.change_count(), 0);
}

#[test]
fn editor_identity_is_not_a_numeric_sequence() {
    let src = source(empty());
    let mut s = loaded(&src);
    let token = {
        let mut e = Editor::new(&mut s, 2).unwrap();
        e.reserve_glob(&e.revision(), &src, REV, "A", 1.).unwrap()
    };
    let mut e = Editor::new(&mut s, 2).unwrap();
    let before = state(&e, &src);
    assert_eq!(
        e.commit_glob(token).unwrap_err(),
        Edit(Error::StaleRevision)
    );
    assert_eq!(state(&e, &src), before);
}

#[test]
fn cursor_collision_and_exhaustion_do_not_skip_wrap_or_mutate() {
    for (id, cursor, error) in [
        (0x800u32, 0x800u32, FormIdCollision),
        (0xffffff, 0xffffff, Exhausted),
        (0x800, 0xffffff, Exhausted),
    ] {
        let mut bytes = one();
        bytes[78..82].copy_from_slice(&id.to_le_bytes());
        bytes[38..42].copy_from_slice(&cursor.to_le_bytes());
        let src = source(bytes);
        let mut s = loaded(&src);
        let mut e = Editor::new(&mut s, 3).unwrap();
        let before = state(&e, &src);
        assert_eq!(
            e.reserve_glob(&e.revision(), &src, REV, "New", 1.)
                .unwrap_err(),
            error
        );
        assert_eq!(state(&e, &src), before);
    }
}

#[test]
fn invalid_fields_identity_and_case_folded_collision_leave_no_lease() {
    let src = source(one());
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 3).unwrap();
    let before = state(&e, &src);
    let rev = e.revision();
    assert_eq!(
        e.reserve_glob(&rev, &src, SourceRevision(6), "B", 1.)
            .unwrap_err(),
        SourceMismatch
    );
    assert_eq!(
        e.reserve_glob(&rev, &source(one()), REV, "B", 1.)
            .unwrap_err(),
        SourceMismatch
    );
    assert_eq!(
        e.reserve_glob(&rev, &src, REV, "c02_PROBE", 1.)
            .unwrap_err(),
        EditorIdCollision
    );
    for id in ["", "a b", &"x".repeat(256)] {
        assert_eq!(
            e.reserve_glob(&rev, &src, REV, id, 1.).unwrap_err(),
            Candidate(GlobCandidateError::InvalidEdid)
        );
    }
    assert_eq!(
        e.reserve_glob(&rev, &src, REV, "B", f32::NAN).unwrap_err(),
        Candidate(GlobCandidateError::NonFiniteFltv)
    );
    assert_eq!(state(&e, &src), before);
    let token = e
        .reserve_glob(&rev, &src, REV, &"x".repeat(255), f32::MAX)
        .unwrap();
    assert_eq!(
        e.commit_glob(token).unwrap().source.as_slice().len(),
        116 + 296
    );
}

#[test]
fn failed_publication_releases_reservation_and_keeps_reader() {
    let src = source(empty());
    let mut s = Writer::new(1, 8 << 20);
    s.load(&[plugin(&src, true)]).unwrap();
    let reader = s.reader();
    let mut e = Editor::new(&mut s, 2).unwrap();
    let before = state(&e, &src);
    let token = e.reserve_glob(&e.revision(), &src, REV, "A", 1.).unwrap();
    assert!(matches!(
        e.commit_glob(token),
        Err(Session(ck_session::Error {
            phase: ck_session::Phase::Admission,
            ..
        }))
    ));
    assert_eq!(state(&e, &src), before);
    assert!(reader.current().unwrap().forms().is_empty());
    assert_eq!(
        e.reserve_glob(&e.revision(), &src, REV, "B", 2.)
            .unwrap()
            .key()
            .local()
            .raw(),
        0x800
    );
}

struct Proxy<'a>(&'a MemorySource);
impl ByteSource for Proxy<'_> {
    fn len(&self) -> u64 {
        self.0.len()
    }
    fn identity(&self) -> &SourceIdentity {
        self.0.identity()
    }
    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.0.guarantee()
    }
    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        self.0.read_some_at(offset, dst)
    }
    fn validate_handle(&self) -> Result<(), SourceError> {
        Ok(())
    }
    fn validate_path_target(&self) -> Result<(), SourceError> {
        Ok(())
    }
}

#[test]
fn custom_identity_proxy_cannot_authorize_creation() {
    let src = source(empty());
    let mut s = loaded(&src);
    assert!(s.is_standalone_memory());
    s.load(&[Plugin {
        source: &Proxy(&src),
        ..plugin(&src, true)
    }])
    .unwrap();
    assert!(!s.is_standalone_memory());
    let mut e = Editor::new(&mut s, 1).unwrap();
    assert_eq!(
        e.reserve_glob(&e.revision(), &src, REV, "A", 1.)
            .unwrap_err(),
        SourceMismatch
    );
    drop(e);
    s.load(&[plugin(&src, true)]).unwrap();
    assert!(s.is_standalone_memory());
    assert!(s.unpublish());
    assert!(!s.is_standalone_memory());
}

#[test]
fn malformed_count_and_non_ordinary_inputs_fail_closed() {
    let mut bytes = one();
    bytes[34..38].copy_from_slice(&1u32.to_le_bytes());
    let src = source(bytes);
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 2).unwrap();
    let before = state(&e, &src);
    assert_eq!(
        e.reserve_glob(&e.revision(), &src, REV, "B", 1.)
            .unwrap_err(),
        UnsupportedLayout
    );
    assert_eq!(state(&e, &src), before);
    drop(e);
    let other = source(empty());
    s.load(&[
        Plugin {
            name: b"Other.esp",
            ..plugin(&other, false)
        },
        plugin(&src, true),
    ])
    .unwrap();
    let mut e = Editor::new(&mut s, 2).unwrap();
    assert_eq!(
        e.reserve_glob(&e.revision(), &src, REV, "B", 1.)
            .unwrap_err(),
        UnsupportedPlugin
    );
    drop(e);
    s.load(&[plugin(&other, false)]).unwrap();
    assert_eq!(Editor::new(&mut s, 2).err(), Some(Error::NoActiveFile));
}

#[test]
fn highest_representable_successor_and_deleted_occupancy() {
    let mut bytes = empty();
    bytes[38..42].copy_from_slice(&0xfffffeu32.to_le_bytes());
    let src = source(bytes);
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 1).unwrap();
    let token = e.reserve_glob(&e.revision(), &src, REV, "A", 1.).unwrap();
    let created = e.commit_glob(token).unwrap();
    assert_eq!(created.key.local().raw(), 0xfffffe);
    assert_eq!(e.base().registry().plugins()[0].hedr.next_form_id, 0xffffff);
    let before = state(&e, &created.source);
    assert_eq!(
        e.reserve_glob(
            &created.revision,
            &created.source,
            created.source_revision,
            "B",
            2.
        )
        .unwrap_err(),
        Exhausted
    );
    assert_eq!(state(&e, &created.source), before);
    let mut bytes = one();
    bytes[74..78].copy_from_slice(&ck_store::RECORD_FLAG_DELETED.to_le_bytes());
    bytes[38..42].copy_from_slice(&0x800u32.to_le_bytes());
    let src = source(bytes);
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 1).unwrap();
    let before = state(&e, &src);
    assert_eq!(
        e.reserve_glob(&e.revision(), &src, REV, "New", 1.)
            .unwrap_err(),
        FormIdCollision
    );
    assert_eq!(state(&e, &src), before);
}

#[test]
fn revision_overflow_and_pipeline_limit_do_not_publish() {
    for revision in [SourceRevision(u64::MAX), REV] {
        let src = source(one());
        let mut s = Writer::new(2, 8 << 20).with_stage_limits(ck_session::StageLimits {
            forms: 1,
            ..Default::default()
        });
        s.load(&[Plugin {
            revision: Some(revision),
            ..plugin(&src, true)
        }])
        .unwrap();
        let reader = s.reader();
        let mut e = Editor::new(&mut s, 2).unwrap();
        let before = state(&e, &src);
        let token = e
            .reserve_glob(&e.revision(), &src, revision, "B", 2.)
            .unwrap();
        let failure = e.commit_glob(token).unwrap_err();
        if revision == REV {
            assert!(matches!(failure, Session(_)));
        } else {
            assert_eq!(failure, CounterExhausted);
        }
        assert_eq!(state(&e, &src), before);
        assert_eq!(reader.current().unwrap().generation(), 1);
        assert_eq!(
            e.reserve_glob(&e.revision(), &src, revision, "C", 3.)
                .unwrap()
                .key()
                .local()
                .raw(),
            0x801
        );
    }
}

fn with_header_field(mut bytes: Vec<u8>, tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    let field = sub(tag, value);
    bytes[4..8].copy_from_slice(&(18 + field.len() as u32).to_le_bytes());
    bytes.splice(42..42, field);
    bytes
}

fn header_refusal(value: &[u8], expected: ck_edit::CreateGlobError) {
    for bytes in [empty(), one()] {
        let src = source(with_header_field(bytes, b"EDID", value));
        let mut s = loaded(&src);
        let reader = s.reader();
        let mut e = Editor::new(&mut s, 2).unwrap();
        let before = state(&e, &src);
        let hash = sha256(src.as_slice());
        let old = reader.current().unwrap();
        let handles = old.registry().forms_in_canonical_key_order();
        let result = e.reserve_glob(&e.revision(), &src, REV, "A", 1.).err();
        assert_eq!(result.as_ref(), Some(&expected));
        assert_eq!(state(&e, &src), before);
        assert_eq!(sha256(src.as_slice()), hash);
        let current = reader.current().unwrap();
        assert_eq!(current.generation(), old.generation());
        assert_eq!(current.registry().forms_in_canonical_key_order(), handles);
        for &handle in handles {
            assert_eq!(e.form_row(handle), Ok(0));
            assert_eq!(
                current.registry().form(handle).unwrap().versions.as_slice(),
                old.registry().form(handle).unwrap().versions.as_slice()
            );
        }
        if expected == EditorIdCollision {
            let next = e.reserve_glob(&e.revision(), &src, REV, "B", 1.).unwrap();
            assert_eq!(next.key().local().raw(), before.6);
        }
    }
}

#[test]
fn tes4_edid_collision_preserves_state() {
    header_refusal(b"A\0", EditorIdCollision);
    header_refusal(b"a\0", EditorIdCollision);
}

#[test]
fn tes4_edid_missing_terminator_preserves_state() {
    header_refusal(b"A", UnsupportedLayout);
}

#[test]
fn tes4_cnam_is_preserved_and_does_not_reserve_an_editor_id() {
    let src = source(with_header_field(empty(), b"CNAM", b"A\0"));
    let mut s = loaded(&src);
    let mut e = Editor::new(&mut s, 2).unwrap();
    let ticket = e.reserve_glob(&e.revision(), &src, REV, "A", 1.).unwrap();
    let created = e.commit_glob(ticket).unwrap();
    let expected = build_single_glob_esp("Draft.esp", "A", 1., 108).unwrap();
    assert_eq!(
        created.source.as_slice(),
        with_header_field(expected.bytes, b"CNAM", b"A\0")
    );
}
