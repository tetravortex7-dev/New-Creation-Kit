use crate::document::OpenState;
use crate::edit_history::EditHistory;
use crate::open::{summarize_plugins, PinnedPlugin};
use crate::{
    CancelControl, CommandOutput, Document, DocumentRevision, Error, FormHandle, HistoryStepReport,
    Phase, SaveAsReport, SaveAsRequest,
};
use ck_edit::{CreateGlobError, Editor};
use ck_session::View;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StructuralKind {
    GlobCreate,
    GlobEdid,
    KywdEdid,
    MiscEdid,
    MiscValue,
    FlstCreate { slot_count: usize },
    FlstEdit { slot_count: usize },
}

pub(crate) struct Creation {
    pub(crate) owner: String,
    pub(crate) alternate: PinnedPlugin,
    pub(crate) applied: bool,
    pub(crate) kind: StructuralKind,
    pub(crate) second_local: Option<u32>,
    pub(crate) local: u32,
    pub(crate) bits: u32,
}

impl EditHistory {
    pub(crate) fn has_kywd_edid(&self) -> bool {
        matches!(
            self.created().map(|c| c.kind),
            Some(StructuralKind::KywdEdid)
        )
    }

    pub(crate) fn has_misc_change(&self) -> bool {
        matches!(
            self.created().map(|c| c.kind),
            Some(StructuralKind::MiscEdid | StructuralKind::MiscValue)
        )
    }

    pub(crate) fn has_flst_structural(&self) -> bool {
        matches!(
            self.created().map(|c| c.kind),
            Some(StructuralKind::FlstCreate { .. } | StructuralKind::FlstEdit { .. })
        )
    }

    pub(crate) fn structural_changes(&self) -> usize {
        self.created()
            .map_or(0, |c| 1 + usize::from(c.second_local.is_some()))
    }
    pub(crate) fn created(&self) -> Option<&Creation> {
        self.creation.as_ref().filter(|c| c.applied)
    }
}

impl OpenState {
    pub(crate) fn install_creation_view(&mut self, view: View, sequence: u64) {
        self.plugins = summarize_plugins(&view, &self.pinned);
        self.view = view;
        self.edit_sequence = sequence;
        self.selected = None;
    }
}

impl Document {
    pub(crate) fn check_overlay_revision(&self, revision: &DocumentRevision) -> Result<(), Error> {
        self.check_open_revision(revision)?;
        if self.state.as_ref().unwrap().history.created().is_some() {
            return Err(Error::Creation(CreateGlobError::DraftNotClean));
        }
        Ok(())
    }

    pub fn create_glob(
        &mut self,
        revision: &DocumentRevision,
        edid: &str,
        fltv: f32,
    ) -> Result<FormHandle, Error> {
        self.check_overlay_revision(revision)?;
        if self
            .own_reservation
            .is_live(&(revision.generation(), revision.edit_sequence()))
        {
            return Err(Error::Creation(CreateGlobError::Reserved));
        }
        let state = self.state.as_mut().unwrap();
        if state.history.undo_depth() != 0 || state.history.is_dirty() {
            return Err(Error::Creation(CreateGlobError::DraftNotClean));
        }
        if self.config.history_limit == 0 {
            return Err(ck_edit::Error::HistoryLimit.into());
        }
        let [base] = state.pinned.as_slice() else {
            return Err(Error::Creation(CreateGlobError::UnsupportedPlugin));
        };
        if state.has_usage {
            return Err(ck_edit::Error::UsageNotRebuildable.into());
        }
        let sequence = state
            .edit_sequence
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        let next_generation = self
            .next_source_generation
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        let next_revision = self
            .next_source_revision
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        state.verify_files()?;
        let mut editor = Editor::new(&mut self.session, self.config.history_limit)?;
        let ticket = editor
            .reserve_glob(&editor.revision(), &base.source, base.revision, edid, fltv)
            .map_err(Error::Creation)?;
        let size = ticket.output_len() as u64;
        let remaining = self
            .config
            .source_budget
            .saturating_sub(base.source.as_slice().len() as u64);
        if size > remaining {
            return Err(Error::SourceBudgetExceeded {
                plugin: base.name.clone(),
                size,
                remaining,
            });
        }
        let name = base.name.clone();
        let result = editor
            .commit_glob_with_floor(
                ticket,
                ck_io::SourceGeneration::new(self.next_source_generation),
                ck_masters::SourceRevision(self.next_source_revision),
            )
            .map_err(Error::Creation)?;
        let created = PinnedPlugin {
            name,
            source: result.source,
            revision: result.source_revision,
            path: None,
            active: true,
        };
        let alternate = std::mem::replace(&mut state.pinned[0], created);
        state.history = EditHistory::new();
        state.history.creation = Some(Creation {
            owner: result.key.namespace().canonical_name().to_owned(),
            alternate,
            applied: true,
            kind: StructuralKind::GlobCreate,
            second_local: None,
            local: result.key.local().raw(),
            bits: fltv.to_bits(),
        });
        state.install_creation_view(editor.base().clone(), sequence);
        self.next_source_generation = next_generation;
        self.next_source_revision = next_revision;
        Ok(result.form)
    }

    pub(crate) fn single_creation(
        &mut self,
        revision: &DocumentRevision,
        redo: bool,
    ) -> Result<CommandOutput, Error> {
        let available = if redo {
            self.redo_depth()
        } else {
            self.undo_depth()
        };
        if available == 0 {
            return Err(ck_edit::Error::NoHistory.into());
        }
        let report = self.step_creation(revision, 1, redo)?;
        Ok(CommandOutput::Edited {
            revision: report.revision,
            is_dirty: report.is_dirty,
            change_count: report.change_count,
        })
    }

    pub(crate) fn step_creation(
        &mut self,
        revision: &DocumentRevision,
        steps: usize,
        redo: bool,
    ) -> Result<HistoryStepReport, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_mut().unwrap();
        if steps == 0 {
            return Err(ck_edit::Error::InvalidStepCount { requested: steps }.into());
        }
        let available = if redo {
            state.history.redo_depth()
        } else {
            state.history.undo_depth()
        };
        if steps > available {
            return Err(ck_edit::Error::InsufficientHistory {
                requested: steps,
                available,
            }
            .into());
        }
        state
            .history
            .check_total_within_limit(self.config.history_limit)?;
        let sequence = state
            .edit_sequence
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        if state.pinned.len() > 1
            || state
                .history
                .creation
                .as_ref()
                .is_some_and(|c| !matches!(c.kind, StructuralKind::GlobCreate))
        {
            state.verify_files()?;
        }
        let creation = state.history.creation.as_mut().unwrap();
        let index = state
            .pinned
            .iter()
            .position(|p| p.active)
            .ok_or(ck_edit::Error::NoActiveFile)?;
        let mut inputs: Vec<_> = state
            .pinned
            .iter()
            .map(PinnedPlugin::as_session_plugin)
            .collect();
        inputs[index] = creation.alternate.as_session_plugin();
        let view = self
            .session
            .load(&inputs)
            .map_err(|e| Error::Creation(CreateGlobError::Session(e)))?;
        std::mem::swap(&mut state.pinned[index], &mut creation.alternate);
        creation.applied = redo;
        state.install_creation_view(view, sequence);
        Ok(HistoryStepReport {
            revision: self.revision(),
            applied_steps: 1,
            is_dirty: redo,
            change_count: self.status().change_count,
            undo_depth: self.undo_depth(),
            redo_depth: self.redo_depth(),
        })
    }

    pub fn save_as_cancellable(
        &mut self,
        revision: &DocumentRevision,
        request: &SaveAsRequest,
        cancel: CancelControl,
    ) -> Result<SaveAsReport, Error> {
        self.save_checked(revision, request, || !cancel.should_cancel(Phase::Publish))
    }
}

#[test]
fn register_c05_injected_link_collision_retains_pending_and_files() {
    use crate::{OpenRequest, PluginInput};
    use std::fs;
    let root = std::env::temp_dir().join(format!("nck-c05-link-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let original = ck_fields::build_single_glob_esp("Draft.esp", "C02_Probe", -13.25, 116)
        .unwrap()
        .bytes;
    let path = root.join("Draft.esp");
    fs::write(&path, &original).unwrap();
    #[cfg(windows)]
    let input = PluginInput::from_file(path.clone(), true).unwrap();
    #[cfg(not(windows))]
    let input = PluginInput::from_memory("Draft.esp", original.clone(), true);
    let mut doc = Document::new(Default::default());
    doc.open(OpenRequest::new(vec![input]), CancelControl::none())
        .unwrap();
    let form = doc.create_glob(&doc.revision(), "C05_Probe", 42.5).unwrap();
    let revision = doc.revision();
    doc.select_handle(&revision, form).unwrap();
    let before = doc.status();
    let prior = doc
        .save_as(&revision, &SaveAsRequest::new(root.clone(), "prior"))
        .unwrap();
    let prior_bytes = fs::read(&prior.output).unwrap();
    let dir = root.join("race");
    let dest = dir.join("Draft.esp");
    let temp = dir.join(".ck-save-part");
    let err = doc
        .save_checked(&revision, &SaveAsRequest::new(root.clone(), "race"), || {
            assert_eq!(fs::read(&temp).unwrap(), prior_bytes);
            fs::write(&dest, b"other writer").unwrap();
            true
        })
        .unwrap_err();
    assert!(
        matches!(err,Error::Save(ck_save::Error::Io(e)) if e.kind()==std::io::ErrorKind::AlreadyExists)
    );
    assert!(!temp.exists());
    assert_eq!(fs::read(dest).unwrap(), b"other writer");
    assert_eq!(fs::read(prior.output).unwrap(), prior_bytes);
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(doc.status(), before);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), form);
    assert_eq!(
        doc.projected_glob_fltv(&revision, form).unwrap(),
        42.5f32.to_bits()
    );
    doc.undo_steps(&revision, 1).unwrap();
    doc.redo_steps(&doc.revision(), 1).unwrap();
    assert_eq!(
        fs::read(
            doc.save_as(&doc.revision(), &SaveAsRequest::new(root.clone(), "retry"))
                .unwrap()
                .output
        )
        .unwrap(),
        prior_bytes
    );
    fs::remove_dir_all(root).unwrap();
}
