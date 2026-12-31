use crate::edit_history::ReplayEdit;
use crate::history::build_replayed_editor;
use crate::{CommandOutput, Document, DocumentRevision, Error, FormHandle, SlotCopies};

pub const BATCH_REPLAY_BUDGET_BYTES: usize = 1 << 20;

impl Document {
    pub fn batch_copy_list_slots(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        copies: SlotCopies,
    ) -> Result<CommandOutput, Error> {
        self.check_overlay_revision(revision)?;
        let state = self.state.as_mut().unwrap();
        let ops = state.history.applied_ops();
        let mut editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            ops,
        )?;
        let (changed_destinations, next) = apply_slot_copies(
            &mut editor,
            form,
            &copies,
            ops,
            self.batch_replay_budget,
            state.edit_sequence,
        )?;
        if changed_destinations != 0 {
            let changes = crate::edit_history::Draft::capture(&editor);
            state
                .history
                .commit_edit(ReplayEdit::Batch { form, copies }, changes);
            state.edit_sequence = next;
            state.selected = None;
        }
        drop(editor);
        let change_count = state.history.change_count();
        let is_dirty = state.history.is_dirty();
        Ok(CommandOutput::BatchEdited {
            revision: self.revision(),
            changed_destinations,
            change_count,
            is_dirty,
        })
    }
}

pub(crate) fn check_replay_budget(
    ops: &[ReplayEdit],
    added: usize,
    budget_bytes: usize,
) -> Result<(), Error> {
    let requested_bytes = ops
        .iter()
        .fold(added, |n, op| n.saturating_add(op.replay_bytes()));
    if requested_bytes > budget_bytes {
        return Err(Error::BatchReplayBudgetExceeded {
            requested_bytes,
            budget_bytes,
        });
    }
    Ok(())
}

fn apply_slot_copies(
    editor: &mut ck_edit::Editor<'_>,
    form: FormHandle,
    copies: &SlotCopies,
    ops: &[ReplayEdit],
    replay_budget: usize,
    sequence: u64,
) -> Result<(usize, u64), Error> {
    let plan = editor.prepare_slot_copies(&editor.revision(), form, copies)?;
    let changed = plan.changed();
    if changed == 0 {
        return Ok((0, sequence));
    }
    check_replay_budget(ops, copies.replay_bytes(), replay_budget)?;
    let next = sequence.checked_add(1).ok_or(Error::RevisionExhausted)?;
    plan.commit();
    Ok((changed, next))
}

#[test]
fn exhausted_scalar_replay_budget_leaves_temporary_editor_untouched() {
    use crate::*;
    let mut doc = crate::typed_inspector_tests::open_doc(vec![PluginInput::from_memory(
        "Test.esp",
        crate::kywd_tests::mixed_plugin(),
        true,
    )]);
    let list = doc.find_form("Test.esp", 0x806).unwrap();
    let glob = doc.find_form("Test.esp", 0x805).unwrap();
    doc.batch_replay_budget = SCALAR_REPLAY_BYTES;
    doc.batch_set_scalars(
        &doc.revision(),
        &[ScalarEdit {
            target: ScalarTarget::Handle(glob),
            field: ScalarField::GlobFltv,
            bits: 1,
        }],
    )
    .unwrap();
    let rev = doc.revision();
    let copies = SlotCopies::new(&[(0, 1), (1, 1)]).unwrap();
    let exact = SCALAR_REPLAY_BYTES + copies.replay_bytes();
    let ops = doc.state.as_ref().unwrap().history.applied_ops();
    let mut editor = build_replayed_editor(
        &mut doc.session,
        64,
        SCALAR_HISTORY_BYTES + BATCH_HISTORY_SLOT_BYTES,
        ops,
    )
    .unwrap();
    let before = editor.revision().sequence();
    for limit in [SCALAR_REPLAY_BYTES, exact - 1] {
        assert!(
            matches!(apply_slot_copies(&mut editor,list,&copies,ops,limit,1),
            Err(Error::BatchReplayBudgetExceeded{requested_bytes,budget_bytes}) if requested_bytes==exact && budget_bytes==limit)
        );
        assert_eq!(editor.revision().sequence(), before);
        assert_eq!(editor.undo_depth(), 1);
        assert_eq!(editor.group_history_bytes(), SCALAR_HISTORY_BYTES);
        assert_eq!(editor.changes().len(), 0);
        assert_eq!(editor.glob_changes().next().unwrap().after, 1);
    }
    assert_eq!(
        apply_slot_copies(&mut editor, list, &copies, ops, exact, 1).unwrap(),
        (1, 2)
    );
    assert_eq!(editor.undo_depth(), 2);
    assert_eq!(
        editor.group_history_bytes(),
        SCALAR_HISTORY_BYTES + BATCH_HISTORY_SLOT_BYTES
    );
    drop(editor);
    doc.select_handle(&rev, list).unwrap();
    assert!(matches!(
        doc.batch_copy_list_slots(&rev, list, copies.clone()),
        Err(Error::BatchReplayBudgetExceeded { .. })
    ));
    assert!(matches!(
        doc.batch_copy_list_slots(&rev, list, SlotCopies::new(&[(0, 0)]).unwrap()),
        Ok(CommandOutput::BatchEdited {
            changed_destinations: 0,
            ..
        })
    ));
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), list);
    doc.batch_replay_budget = exact;
    doc.batch_copy_list_slots(&rev, list, copies).unwrap();
    assert_eq!((doc.undo_depth(), doc.changes().len()), (2, 1));
}
