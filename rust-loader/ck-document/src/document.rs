use crate::catalog::{query_catalog_page, CatalogCursor, CatalogPage, CatalogQuery};
use crate::command::{Command, CommandOutput, Error};
use crate::history::{build_replayed_editor, EditHistory};
use crate::inspector::{inspect_row, FormInspector, SlotRange};
use crate::open::{load_pinned_sources, run_candidate, PinnedPlugin};
use crate::read_model::{SharedName, MAX_RESULT_ALLOCATION_BYTES};
use crate::selection::{
    canonical_row_for_handle, lookup_handle_by_key, resolve_selection_by_handle,
    resolve_selection_by_key, validate_selection_in_view, FormSelection,
};
use crate::types::{
    CancelControl, DocumentConfig, DocumentRevision, DocumentStatus, FormSummary, OpenReport,
    OpenRequest, PluginInput, PluginSource, PluginSummary, SaveAsReport, SaveAsRequest,
    SaveReopenReport,
};
use ck_edit::{Change, Operation};
use ck_io::SourceGeneration;
use ck_masters::SourceRevision;
use ck_session::{Reader, Session, Slot, View};
use ck_store::{ContributionKind, FormHandle};
use std::sync::Arc;

pub(crate) struct IncomingContext<'a> {
    pub(crate) view: &'a View,
    pub(crate) plugin_names: &'a [SharedName],
    pub(crate) revision: DocumentRevision,
    pub(crate) changes: &'a [Change],
    pub(crate) selected: Option<&'a FormSelection>,
}

pub(crate) struct OpenState {
    pub(crate) view: View,
    pub(crate) plugin_names: Box<[SharedName]>,
    pub(crate) pinned: Vec<PinnedPlugin>,
    pub(crate) plugins: Vec<PluginSummary>,
    active_plugin: Option<String>,
    pub(crate) history: EditHistory,
    pub(crate) edit_sequence: u64,
    pub(crate) selected: Option<FormSelection>,
    pub(crate) has_usage: bool,
}

pub struct Document {
    owner: Arc<()>,
    pub(crate) config: DocumentConfig,
    pub(crate) group_history_budget: usize,
    pub(crate) batch_replay_budget: usize,
    pub(crate) session: Session,
    pub(crate) state: Option<OpenState>,
    closed_sequence: u64,
    pub(crate) next_source_generation: u64,
    pub(crate) next_source_revision: u64,
}

impl Document {
    pub fn new(config: DocumentConfig) -> Self {
        let session = Session::new(config.max_generations, config.session_budget)
            .with_stage_limits(config.stage_limits);
        Self {
            owner: Arc::new(()),
            config,
            group_history_budget: MAX_RESULT_ALLOCATION_BYTES,
            batch_replay_budget: crate::BATCH_REPLAY_BUDGET_BYTES,
            session,
            state: None,
            closed_sequence: 0,
            next_source_generation: 1,
            next_source_revision: 1,
        }
    }

    pub fn reader(&self) -> Reader {
        self.session.reader()
    }

    pub fn config(&self) -> DocumentConfig {
        self.config
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.history.is_dirty())
    }

    pub fn changes(&self) -> &[Change] {
        self.state.as_ref().map_or(&[], |s| s.history.changes())
    }

    pub fn undo_depth(&self) -> usize {
        self.state.as_ref().map_or(0, |s| s.history.undo_depth())
    }

    pub fn redo_depth(&self) -> usize {
        self.state.as_ref().map_or(0, |s| s.history.redo_depth())
    }

    pub fn generation(&self) -> u64 {
        self.state.as_ref().map_or(0, |s| s.view.generation())
    }

    pub fn revision(&self) -> DocumentRevision {
        match &self.state {
            Some(state) => DocumentRevision::new(
                Arc::clone(&self.owner),
                state.view.generation(),
                state.edit_sequence,
            ),
            None => DocumentRevision::new(Arc::clone(&self.owner), 0, self.closed_sequence),
        }
    }

    pub fn revision_for_coordinates(
        &self,
        generation: u64,
        edit_sequence: u64,
    ) -> DocumentRevision {
        DocumentRevision::new(Arc::clone(&self.owner), generation, edit_sequence)
    }

    pub fn view(&self) -> Option<&View> {
        self.state.as_ref().map(|s| &s.view)
    }

    pub fn load_order(&self) -> &[PluginSummary] {
        self.state.as_ref().map_or(&[], |s| s.plugins.as_slice())
    }

    pub fn active_plugin(&self) -> Option<&str> {
        self.state.as_ref().and_then(|s| s.active_plugin.as_deref())
    }

    pub fn status(&self) -> DocumentStatus {
        match &self.state {
            Some(state) => DocumentStatus {
                is_open: true,
                generation: state.view.generation(),
                edit_sequence: state.edit_sequence,
                is_dirty: state.history.is_dirty(),
                change_count: state.history.change_count(),
                undo_depth: state.history.undo_depth(),
                redo_depth: state.history.redo_depth(),
                active_plugin: state.active_plugin.clone(),
                plugin_count: state.plugins.len(),
                form_count: state.view.forms().len(),
            },
            None => DocumentStatus {
                is_open: false,
                generation: 0,
                edit_sequence: self.closed_sequence,
                is_dirty: false,
                change_count: 0,
                undo_depth: 0,
                redo_depth: 0,
                active_plugin: None,
                plugin_count: 0,
                form_count: 0,
            },
        }
    }

    pub fn forms(&self) -> Vec<FormSummary> {
        let Some(state) = &self.state else {
            return Vec::new();
        };
        let reg = state.view.registry();
        let active_idx = reg.active_plugin_idx();
        state
            .view
            .forms()
            .iter()
            .enumerate()
            .filter_map(|(row, form)| {
                let entry = reg.form(form.handle).ok()?;
                let is_active_own = active_idx.is_some_and(|active| {
                    form.winner
                        .active_version()
                        .and_then(|v| reg.version(v).ok())
                        .is_some_and(|v| {
                            v.plugin_idx == active
                                && v.namespace_idx == active
                                && v.contribution_kind == ContributionKind::InitialOwnDefinition
                                && entry.versions.len() == 1
                        })
                });
                Some(FormSummary {
                    handle: form.handle,
                    namespace: entry.stable_key.namespace().canonical_name().to_owned(),
                    local_id: entry.stable_key.local().raw(),
                    scope: form.scope,
                    slot_count: state.view.slots_at(row).map_or(0, |s| s.len()),
                    is_active_own,
                })
            })
            .collect()
    }

    pub fn find_form(&self, namespace: &str, local_id: u32) -> Option<FormHandle> {
        let state = self.state.as_ref()?;
        lookup_handle_by_key(state.view.registry(), namespace, local_id)
            .ok()
            .flatten()
            .map(|(handle, _, _)| handle)
    }

    pub fn catalog_page(
        &self,
        revision: &DocumentRevision,
        query: &CatalogQuery,
        cursor: Option<&CatalogCursor>,
    ) -> Result<CatalogPage, Error> {
        self.catalog_page_with_budget(revision, query, cursor, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub(crate) fn catalog_page_with_budget(
        &self,
        revision: &DocumentRevision,
        query: &CatalogQuery,
        cursor: Option<&CatalogCursor>,
        budget_limit: usize,
    ) -> Result<CatalogPage, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        query_catalog_page(
            &state.view,
            &state.plugin_names,
            self.revision(),
            query,
            cursor,
            budget_limit,
        )
    }

    pub fn resolve_selection_by_key(
        &self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
    ) -> Result<FormSelection, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        resolve_selection_by_key(
            &state.view,
            &state.plugin_names,
            self.revision(),
            namespace,
            local_id,
        )
    }

    pub fn resolve_selection_by_handle(
        &self,
        revision: &DocumentRevision,
        handle: FormHandle,
    ) -> Result<FormSelection, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        resolve_selection_by_handle(&state.view, &state.plugin_names, self.revision(), handle)
    }

    pub fn select_form(
        &mut self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
    ) -> Result<FormSelection, Error> {
        let selection = self.resolve_selection_by_key(revision, namespace, local_id)?;
        if let Some(state) = self.state.as_mut() {
            state.selected = Some(selection.clone());
        }
        Ok(selection)
    }

    pub fn select_handle(
        &mut self,
        revision: &DocumentRevision,
        handle: FormHandle,
    ) -> Result<FormSelection, Error> {
        let selection = self.resolve_selection_by_handle(revision, handle)?;
        if let Some(state) = self.state.as_mut() {
            state.selected = Some(selection.clone());
        }
        Ok(selection)
    }

    pub fn clear_selection(&mut self, revision: &DocumentRevision) -> Result<(), Error> {
        self.check_open_revision(revision)?;
        if let Some(state) = self.state.as_mut() {
            state.selected = None;
        }
        Ok(())
    }

    pub fn current_selection(&self) -> Result<Option<&FormSelection>, Error> {
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        Ok(state.selected.as_ref())
    }

    pub fn inspect_form(
        &self,
        revision: &DocumentRevision,
        handle: FormHandle,
        slot_range: SlotRange,
    ) -> Result<FormInspector, Error> {
        self.inspect_form_with_budget(revision, handle, slot_range, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub(crate) fn inspect_form_with_budget(
        &self,
        revision: &DocumentRevision,
        handle: FormHandle,
        slot_range: SlotRange,
        budget_limit: usize,
    ) -> Result<FormInspector, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = canonical_row_for_handle(&state.view, handle)?;
        inspect_row(
            &state.view,
            &state.plugin_names,
            self.revision(),
            state.history.changes(),
            row,
            slot_range,
            budget_limit,
        )
    }

    pub fn inspect_selection(
        &self,
        revision: &DocumentRevision,
        selection: &FormSelection,
        slot_range: SlotRange,
    ) -> Result<FormInspector, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = validate_selection_in_view(&state.view, &current, selection)?;
        inspect_row(
            &state.view,
            &state.plugin_names,
            current,
            state.history.changes(),
            row,
            slot_range,
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }

    pub fn inspect_selected(
        &self,
        revision: &DocumentRevision,
        slot_range: SlotRange,
    ) -> Result<FormInspector, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let selection = state.selected.as_ref().ok_or(Error::NoSelection)?;
        let row = validate_selection_in_view(&state.view, &current, selection)?;
        inspect_row(
            &state.view,
            &state.plugin_names,
            current,
            state.history.changes(),
            row,
            slot_range,
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }

    pub(crate) fn incoming_context(
        &self,
        revision: &DocumentRevision,
    ) -> Result<IncomingContext<'_>, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        Ok(IncomingContext {
            view: &state.view,
            plugin_names: &state.plugin_names,
            revision: self.revision(),
            changes: state.history.changes(),
            selected: state.selected.as_ref(),
        })
    }

    pub fn projected_slots(&mut self, form: FormHandle) -> Result<Vec<Slot>, Error> {
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = canonical_row_for_handle(&state.view, form)
            .map_err(|_| Error::Edit(ck_edit::Error::UnknownForm))?;
        let base_slots = state
            .view
            .slots_at(row)
            .ok_or(Error::Edit(ck_edit::Error::UnknownForm))?;
        let mut out = Vec::with_capacity(base_slots.len());
        for (index, &original) in base_slots.iter().enumerate() {
            let value = state
                .history
                .changes()
                .iter()
                .find(|c| c.form == form && c.index == index)
                .map_or(original, |c| c.after);
            out.push(value);
        }
        Ok(out)
    }

    pub fn projected_incoming(
        &mut self,
        target: FormHandle,
    ) -> Result<Vec<(FormHandle, usize)>, Error> {
        let ops = self
            .state
            .as_ref()
            .ok_or(Error::NoDocument)?
            .history
            .applied_ops();
        let editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            ops,
        )?;
        Ok(editor.projected_incoming(target)?)
    }

    pub fn open(
        &mut self,
        request: OpenRequest,
        cancel: CancelControl,
    ) -> Result<OpenReport, Error> {
        self.open_candidate(request, cancel, false)
    }
    fn open_candidate(
        &mut self,
        request: OpenRequest,
        cancel: CancelControl,
        verify_saved: bool,
    ) -> Result<OpenReport, Error> {
        if self.is_dirty() && !request.discard_unsaved {
            return Err(Error::UnsavedChanges);
        }
        let mut next_gen = self.next_source_generation;
        let mut next_rev = self.next_source_revision;
        let pinned = load_pinned_sources(
            &request.plugins,
            self.config.source_budget,
            &mut || {
                let current = next_gen;
                next_gen = current.checked_add(1).ok_or(Error::RevisionExhausted)?;
                Ok(SourceGeneration::new(current))
            },
            &mut || {
                let current = next_rev;
                next_rev = current.checked_add(1).ok_or(Error::RevisionExhausted)?;
                Ok(SourceRevision(current))
            },
        )?;
        if verify_saved {
            self.state
                .as_ref()
                .ok_or(Error::NoDocument)?
                .verify_reopen(&pinned)?;
        }
        self.next_source_generation = next_gen;
        self.next_source_revision = next_rev;
        let outcome = run_candidate(&mut self.session, pinned, &cancel)?;
        let generation = outcome.view.generation();
        let active_plugin = outcome
            .plugins
            .iter()
            .find(|p| p.is_active)
            .map(|p| p.raw_name.clone());
        let form_count = outcome.view.forms().len();
        let retained_bytes = outcome.view.retained_charge();
        let plugins = outcome.plugins.clone();
        let plugin_names: Box<[SharedName]> = outcome
            .view
            .registry()
            .plugins()
            .iter()
            .map(|p| SharedName::from_str(p.key.canonical_name()))
            .collect();
        self.state = Some(OpenState {
            view: outcome.view,
            plugin_names,
            pinned: outcome.pinned,
            plugins: outcome.plugins,
            active_plugin: active_plugin.clone(),
            history: EditHistory::new(),
            edit_sequence: 0,
            selected: None,
            has_usage: outcome.has_usage,
        });
        Ok(OpenReport {
            revision: self.revision(),
            generation,
            plugins,
            active_plugin,
            form_count,
            retained_bytes,
            diagnostics: outcome.diagnostics,
        })
    }

    pub fn close(&mut self, discard_unsaved: bool) -> Result<DocumentRevision, Error> {
        if self.state.is_none() {
            return Err(Error::NoDocument);
        }
        if self.is_dirty() && !discard_unsaved {
            return Err(Error::UnsavedChanges);
        }
        let next = self
            .closed_sequence
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        self.state = None;
        self.session.unpublish();
        self.closed_sequence = next;
        Ok(self.revision())
    }

    pub fn execute(&mut self, command: Command) -> Result<CommandOutput, Error> {
        match command {
            Command::Open { request, cancel } => {
                Ok(CommandOutput::Opened(self.open(request, cancel)?))
            }
            Command::Close { discard_unsaved } => {
                Ok(CommandOutput::Closed(self.close(discard_unsaved)?))
            }
            Command::ReplaceListSlot {
                revision,
                form,
                index,
                original_value_from,
            } => self.apply_edit(
                &revision,
                Operation::ReplaceListSlot {
                    form,
                    index,
                    original_value_from,
                },
            ),
            Command::SwapListSlots {
                revision,
                form,
                index_a,
                index_b,
            } => self.swap_list_slots(&revision, form, index_a, index_b),
            Command::BatchCopyListSlots {
                revision,
                form,
                copies,
            } => self.batch_copy_list_slots(&revision, form, copies),
            Command::BatchSetScalars { revision, entries } => {
                self.batch_set_scalars(&revision, &entries)
            }
            Command::SetGlobFltv {
                revision,
                form,
                bits,
            } => {
                let proof = self.glob_proof(&revision, form)?;
                self.apply_edit(&revision, Operation::SetGlobFltv(proof, bits))
            }
            Command::SetGmstData {
                revision,
                form,
                bits,
            } => self
                .set_gmst_data(&revision, form, bits)
                .map(|(output, _)| output),
            Command::SetFactData {
                revision,
                form,
                value,
            } => self.set_fact_data(&revision, form, value),
            Command::SetAvifScalar {
                revision,
                form,
                field,
                value,
            } => self.set_avif_scalar(&revision, form, field, value),
            Command::SetKywdScalar {
                revision,
                form,
                field,
                value,
            } => {
                let proof = self.kywd_proof(&revision, form, field)?;
                self.apply_edit(&revision, Operation::SetKywdScalar(proof, value))
            }
            Command::CopyCurrentListSlot {
                revision,
                form,
                from_index,
                to_index,
            } => self.copy_current_list_slot(&revision, form, from_index, to_index),
            Command::MoveListSlot {
                revision,
                form,
                from_index,
                to_index,
            } => self.move_list_slot(&revision, form, from_index, to_index),
            Command::RevertFormChanges { revision, form } => {
                self.revert_form_changes(&revision, form)
            }
            Command::RevertAllChanges { revision } => self.revert_all_changes(&revision),
            Command::Undo { revision } => self.undo(&revision),
            Command::Redo { revision } => self.redo(&revision),
            Command::UndoSteps { revision, steps } => Ok(CommandOutput::HistoryStepped(
                self.undo_steps(&revision, steps)?,
            )),
            Command::RedoSteps { revision, steps } => Ok(CommandOutput::HistoryStepped(
                self.redo_steps(&revision, steps)?,
            )),
            Command::CreateForm { revision } => self.apply_edit(&revision, Operation::CreateForm),
            Command::DuplicateForm { revision, form } => {
                self.apply_edit(&revision, Operation::DuplicateForm(form))
            }
            Command::DeleteForm { revision, form } => {
                self.apply_edit(&revision, Operation::DeleteForm(form))
            }
            Command::RemoveOverride { revision, form } => {
                self.apply_edit(&revision, Operation::RemoveOverride(form))
            }
            Command::SaveAs { revision, request } => {
                Ok(CommandOutput::Saved(self.save_as(&revision, &request)?))
            }
            Command::SaveAsAndReopen {
                revision,
                request,
                cancel,
            } => Ok(CommandOutput::SavedAndReopened(
                self.save_as_and_reopen(&revision, &request, cancel)?,
            )),
            Command::Unsupported(feature) => Err(Error::Unsupported(feature)),
        }
    }

    pub fn check_revision(&self, revision: &DocumentRevision) -> Result<(), Error> {
        self.check_open_revision(revision)
    }

    pub(crate) fn check_open_revision(&self, revision: &DocumentRevision) -> Result<(), Error> {
        if self.state.is_none() {
            return Err(Error::NoDocument);
        }
        if !self.revision().matches(revision) {
            return Err(Error::StaleRevision);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn set_edit_sequence_for_test(&mut self, edit_sequence: u64) {
        if let Some(state) = self.state.as_mut() {
            state.edit_sequence = edit_sequence;
        }
    }

    #[cfg(test)]
    pub(crate) fn set_group_history_budget_for_test(&mut self, budget_bytes: usize) {
        self.group_history_budget = budget_bytes;
    }

    #[cfg(test)]
    pub(crate) fn set_has_usage_for_test(&mut self, has_usage: bool) {
        if let Some(state) = self.state.as_mut() {
            state.has_usage = has_usage;
        }
    }

    pub fn save_as(
        &mut self,
        revision: &DocumentRevision,
        request: &SaveAsRequest,
    ) -> Result<SaveAsReport, Error> {
        self.save_checked(revision, request, || true)
    }

    pub(crate) fn save_checked(
        &mut self,
        revision: &DocumentRevision,
        request: &SaveAsRequest,
        check: impl FnOnce() -> bool,
    ) -> Result<SaveAsReport, Error> {
        self.check_open_revision(revision)?;
        let (ops, edit_sequence) = {
            let state = self.state.as_ref().unwrap();
            (state.history.applied_ops(), state.edit_sequence)
        };
        let editor = build_replayed_editor(
            &mut self.session,
            self.config.history_limit,
            self.group_history_budget,
            ops,
        )?;
        let state = self.state.as_ref().unwrap();
        let inputs: Vec<_> = state
            .pinned
            .iter()
            .map(PinnedPlugin::as_save_input)
            .collect();
        let byte_limit = request.byte_limit.unwrap_or(self.config.save_byte_limit);
        if state.history.is_dirty() {
            state.verify_files()?;
        }
        let report = ck_save::save_copy_checked(
            &editor,
            &inputs,
            &request.workspace,
            &request.directory,
            byte_limit,
            self.config.save_verifier_session_budget(),
            check,
        )?;
        Ok(SaveAsReport {
            output: report.output,
            bytes: report.bytes,
            changed_slots: report.changed_slots,
            changed_globs: report.changed_globs + usize::from(state.history.created().is_some()),
            changed_avifs: report.changed_avifs,
            changed_facts: report.changed_facts,
            changed_kywds: report.changed_kywds,
            changed_gmsts: report.changed_gmsts,
            edit_sequence,
        })
    }

    pub fn save_as_and_reopen(
        &mut self,
        revision: &DocumentRevision,
        request: &SaveAsRequest,
        cancel: CancelControl,
    ) -> Result<SaveReopenReport, Error> {
        let save = self.save_as(revision, request)?;
        let reopen_plugins = {
            let state = self.state.as_ref().unwrap();
            state
                .pinned
                .iter()
                .map(|plugin| {
                    if plugin.active {
                        PluginInput {
                            name: plugin.name.clone(),
                            source: PluginSource::File(save.output.clone()),
                            active: true,
                        }
                    } else if let Some(path) = &plugin.path {
                        PluginInput {
                            name: plugin.name.clone(),
                            source: PluginSource::File(path.clone()),
                            active: false,
                        }
                    } else {
                        PluginInput {
                            name: plugin.name.clone(),
                            source: PluginSource::Memory(plugin.source.as_slice().to_vec()),
                            active: false,
                        }
                    }
                })
                .collect()
        };
        let open_request = OpenRequest {
            plugins: reopen_plugins,
            discard_unsaved: true,
        };
        match self.open_candidate(
            open_request,
            cancel,
            save.changed_slots != 0
                || save.changed_globs != 0
                || save.changed_avifs != 0
                || save.changed_facts != 0
                || save.changed_kywds != 0
                || save.changed_gmsts != 0,
        ) {
            Ok(open) => Ok(SaveReopenReport { save, open }),
            Err(error) => Err(Error::ReopenFailedAfterSave {
                saved: save,
                source: Box::new(error),
            }),
        }
    }
}
