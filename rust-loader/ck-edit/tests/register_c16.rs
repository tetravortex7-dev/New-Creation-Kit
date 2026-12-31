use ck_edit::{plan_own_form, prove_glob, Editor, Operation, OwnFormError};
use ck_io::{
    ByteSource, ImmutabilityGuarantee, MemorySource, SourceError, SourceGeneration, SourceIdentity,
    StaleReason,
};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn sub(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(bytes.len() as u16).to_le_bytes(), bytes].concat()
}

fn rec(tag: &[u8; 4], flags: u32, id: u32, bytes: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(bytes.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        bytes,
    ]
    .concat()
}

fn fixture(flags: u32, cursor: u32, masters: &[&str], locals: &[(u32, bool)]) -> Vec<u8> {
    let mut header = sub(
        b"HEDR",
        &[
            1f32.to_le_bytes(),
            (locals.len() as u32 + u32::from(!locals.is_empty())).to_le_bytes(),
            cursor.to_le_bytes(),
        ]
        .concat(),
    );
    for m in masters {
        header.extend(sub(b"MAST", &[m.as_bytes(), &[0]].concat()));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let mut out = rec(b"TES4", flags, 0, &header);
    if !locals.is_empty() {
        let mut group = Vec::new();
        for &(local, deleted) in locals {
            let body = if deleted {
                vec![]
            } else {
                [
                    sub(b"EDID", format!("Global{local:X}\0").as_bytes()),
                    sub(b"FLTV", &1f32.to_le_bytes()),
                ]
                .concat()
            };
            group.extend(rec(
                b"GLOB",
                if deleted { 0x20 } else { 0 },
                ((masters.len() as u32) << 24) | local,
                &body,
            ));
        }
        out.extend(
            [
                b"GRUP".as_slice(),
                &(24 + group.len() as u32).to_le_bytes(),
                b"GLOB",
                &[0; 12],
                &group,
            ]
            .concat(),
        );
    }
    out
}

struct CountingDriftSource {
    bytes: Vec<u8>,
    identity: SourceIdentity,
    coherent: AtomicBool,
    reads: AtomicUsize,
}

impl CountingDriftSource {
    fn new(bytes: Vec<u8>, generation: u64) -> Self {
        let len = bytes.len() as u64;
        Self {
            bytes,
            identity: SourceIdentity::custom(SourceGeneration::new(generation), len),
            coherent: AtomicBool::new(true),
            reads: AtomicUsize::new(0),
        }
    }
}

impl ByteSource for CountingDriftSource {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn identity(&self) -> &SourceIdentity {
        &self.identity
    }
    fn guarantee(&self) -> ImmutabilityGuarantee {
        ImmutabilityGuarantee::OwnedImmutableMemory
    }
    fn validate_publication_coherence(&self) -> Result<(), SourceError> {
        if self.coherent.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                generation: self.identity.generation(),
            })
        }
    }
    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let start = offset as usize;
        let available = self.bytes.len().saturating_sub(start);
        let n = dst.len().min(available);
        dst[..n].copy_from_slice(&self.bytes[start..start + n]);
        Ok(n)
    }
    fn validate_handle(&self) -> Result<(), SourceError> {
        Ok(())
    }
    fn validate_path_target(&self) -> Result<(), SourceError> {
        Ok(())
    }
}

#[test]
fn editor_commit_glob_and_dirty_overlay_advance_own_form() {
    let plugin = |rev, source| {
        [Plugin {
            name: b"Draft.esp",
            revision: Some(rev),
            active: true,
            source,
        }]
    };
    let src = MemorySource::from_vec(fixture(0, 0x800, &[], &[]), SourceGeneration::new(1));
    let mut session = Session::new(3, 1 << 26);
    session.load(&plugin(SourceRevision(1), &src)).unwrap();
    let mut editor = Editor::new(&mut session, 64).unwrap();
    let old_rev = editor.revision();
    let glob_ticket = editor
        .reserve_glob(&old_rev, &src, SourceRevision(1), "FirstGlob", 1.5)
        .unwrap();
    let created = editor.commit_glob(glob_ticket).unwrap();
    assert_eq!(created.key.local().raw(), 0x800);
    let old_input = plugin(SourceRevision(1), &src);
    let new_input = plugin(created.source_revision, &created.source);
    assert_eq!(
        editor.reserve_own_form(&old_rev, &new_input).unwrap_err(),
        OwnFormError::StaleRevision
    );
    assert_eq!(
        editor
            .reserve_own_form(&created.revision, &old_input)
            .unwrap_err(),
        OwnFormError::SourceMismatch
    );
    let ticket = editor
        .reserve_own_form(&created.revision, &new_input)
        .unwrap();
    assert_eq!(
        (
            ticket.plan().cursor,
            ticket.plan().key.local().raw(),
            ticket.plan().raw_form_id,
            ticket.plan().published_form_id
        ),
        (0x801, 0x801, 0x00000801, 0x00000801)
    );
    let row = editor.form_row(created.form).unwrap();
    let proof = prove_glob(
        editor.base(),
        row,
        created.form,
        &created.source,
        created.source_revision,
    )
    .unwrap();
    let dirty_rev = editor
        .apply(
            &created.revision,
            Operation::SetGlobFltv(proof, 3f32.to_bits()),
        )
        .unwrap();
    assert_eq!((editor.change_count(), editor.undo_depth()), (1, 1));
    assert_eq!(
        editor.validate_own_form(&ticket).unwrap_err(),
        OwnFormError::StaleRevision
    );
    let (err, ticket) = editor.cancel_own_form(ticket).unwrap_err();
    assert_eq!(err, OwnFormError::StaleRevision);
    drop(ticket);
    let dirty_ticket = editor.reserve_own_form(&dirty_rev, &new_input).unwrap();
    assert_eq!(dirty_ticket.plan().key.local().raw(), 0x801);
    assert_eq!((editor.change_count(), editor.undo_depth()), (1, 1));
    editor.cancel_own_form(dirty_ticket).unwrap();
}

#[test]
fn editor_cancel_refusals_preserve_ticket_and_avoid_source_reread() {
    let bytes = fixture(0, 0x800, &[], &[(0x800, false)]);
    let src_a = CountingDriftSource::new(bytes.clone(), 1);
    let src_b = CountingDriftSource::new(bytes, 2);
    let plugin_a = [Plugin {
        name: b"Draft.esp",
        revision: Some(SourceRevision(1)),
        active: true,
        source: &src_a,
    }];
    let plugin_b = [Plugin {
        name: b"Draft.esp",
        revision: Some(SourceRevision(1)),
        active: true,
        source: &src_b,
    }];
    let mut session_a = Session::new(2, 1 << 26);
    let view_a = session_a.load(&plugin_a).unwrap();
    let mut session_b = Session::new(2, 1 << 26);
    session_b.load(&plugin_b).unwrap();
    src_a.reads.store(0, Ordering::SeqCst);
    let planned = plan_own_form(&view_a, &plugin_a).unwrap();
    assert_eq!(planned.key.local().raw(), 0x801);
    assert_eq!(src_a.reads.load(Ordering::SeqCst), 0);
    let mut editor_a = Editor::new(&mut session_a, 64).unwrap();
    let editor_b = Editor::new(&mut session_b, 64).unwrap();
    let rev_a = editor_a.revision();
    let ticket = editor_a.reserve_own_form(&rev_a, &plugin_a).unwrap();
    assert_eq!(src_a.reads.load(Ordering::SeqCst), 0);
    let (err, ticket) = editor_b.cancel_own_form(ticket).unwrap_err();
    assert_eq!(err, OwnFormError::StaleRevision);
    assert_eq!(
        editor_a.reserve_own_form(&rev_a, &plugin_a).unwrap_err(),
        OwnFormError::Reserved
    );
    assert!(editor_a.validate_own_form(&ticket).is_ok());
    src_a.coherent.store(false, Ordering::SeqCst);
    assert_eq!(
        editor_a.validate_own_form(&ticket).unwrap_err(),
        OwnFormError::SourceMismatch
    );
    let (err, ticket) = editor_a.cancel_own_form(ticket).unwrap_err();
    assert_eq!(err, OwnFormError::SourceMismatch);
    assert_eq!(
        editor_a.reserve_own_form(&rev_a, &plugin_a).unwrap_err(),
        OwnFormError::Reserved
    );
    src_a.coherent.store(true, Ordering::SeqCst);
    editor_a.cancel_own_form(ticket).unwrap();
    let retry = editor_a.reserve_own_form(&rev_a, &plugin_a).unwrap();
    assert_eq!(retry.plan().key.local().raw(), 0x801);
    assert_eq!(src_a.reads.load(Ordering::SeqCst), 0);
    editor_a.cancel_own_form(retry).unwrap();
}

#[test]
fn plan_own_form_enforces_exact_published_order_and_source_binding() {
    let master = |g| {
        MemorySource::from_vec(
            fixture(1, 0x800, &[], &[(0x800, false)]),
            SourceGeneration::new(g),
        )
    };
    let (z_src, extra_src, a_src) = (master(1), master(2), master(3));
    let draft_src = MemorySource::from_vec(
        fixture(
            0,
            0x800,
            &["A.esm", "Z.esm"],
            &[(0x800, false), (0x801, true)],
        ),
        SourceGeneration::new(4),
    );
    let plugin = |name, rev, active, source| Plugin {
        name,
        revision: Some(SourceRevision(rev)),
        active,
        source,
    };
    let ordered = [
        plugin(b"Z.esm", 1, false, &z_src),
        plugin(b"Extra.esm", 2, false, &extra_src),
        plugin(b"A.esm", 3, false, &a_src),
        plugin(b"Draft.esp", 4, true, &draft_src),
    ];
    let mut session = Session::new(2, 1 << 26);
    let view = session.load(&ordered).unwrap();
    let plan = plan_own_form(&view, &ordered).unwrap();
    assert_eq!(plan.raw_form_id, 0x02000802);
    assert_eq!(plan.published_form_id, 0x03000802);
    let swapped = [
        plugin(b"A.esm", 3, false, &a_src),
        plugin(b"Extra.esm", 2, false, &extra_src),
        plugin(b"Z.esm", 1, false, &z_src),
        plugin(b"Draft.esp", 4, true, &draft_src),
    ];
    let bad_sets = [
        swapped.as_slice(),
        &ordered[..3],
        &[
            plugin(b"Z.esm", 1, false, &z_src),
            plugin(b"Extra.esm", 2, false, &extra_src),
            plugin(b"A.esm", 3, false, &a_src),
            plugin(b"draft.esp", 4, true, &draft_src),
        ],
        &[
            plugin(b"Z.esm", 1, false, &z_src),
            plugin(b"Extra.esm", 2, false, &extra_src),
            plugin(b"A.esm", 3, false, &a_src),
            plugin(b"Draft.esp", 99, true, &draft_src),
        ],
        &[
            plugin(b"Z.esm", 1, false, &z_src),
            plugin(b"Extra.esm", 2, false, &extra_src),
            plugin(b"A.esm", 3, false, &a_src),
            plugin(b"Draft.esp", 4, false, &draft_src),
        ],
    ];
    for bad in bad_sets {
        assert_eq!(
            plan_own_form(&view, bad).unwrap_err(),
            OwnFormError::SourceMismatch
        );
    }
    let mut editor = Editor::new(&mut session, 64).unwrap();
    let rev = editor.revision();
    assert_eq!(
        editor.reserve_own_form(&rev, &swapped).unwrap_err(),
        OwnFormError::SourceMismatch
    );
}
