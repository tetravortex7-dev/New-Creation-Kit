use crate::{
    creation::{Creation, StructuralKind},
    document::OpenState,
    edit_history::EditHistory,
    open::PinnedPlugin,
    selection::canonical_row_for_handle,
    CancelControl, CandidateDiagnostics, Document, DocumentRevision, Error, FormHandle, Phase,
};
use ck_edit::{
    build_flst_create, build_flst_insert, build_flst_remove, build_flst_set, FlstBuild,
    FlstEditError,
};
use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned};
use ck_io::{ByteSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::Progress;
use ck_store::{ContributionKind, FormRegistry};
use ck_validate::Scope;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlstEditResult {
    pub form: FormHandle,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub slot_count: usize,
    pub changed: bool,
}

enum FlstOp<'a> {
    Create(&'a [FormHandle]),
    Insert {
        form: FormHandle,
        index: usize,
        target: FormHandle,
    },
    Remove {
        form: FormHandle,
        index: usize,
    },
    Set {
        form: FormHandle,
        index: usize,
        target: FormHandle,
    },
}

fn verify_flst(
    state: &OpenState,
    created: &PinnedPlugin,
    reports: &[ck_validate::FormReport],
    reg: &FormRegistry,
    build: &FlstBuild,
    is_create: bool,
) -> Option<FormHandle> {
    let old = state.view.registry();
    if old.plugins().len() != reg.plugins().len()
        || old.forms_in_encounter_order().len() + usize::from(is_create)
            != reg.forms_in_encounter_order().len()
    {
        return None;
    }
    let old_active_idx = old.active_plugin_idx()?;
    let new_active_idx = reg.active_plugin_idx()?;
    if old_active_idx != new_active_idx {
        return None;
    }
    let mut report_index = HashMap::new();
    report_index.try_reserve(reports.len()).ok()?;
    for (idx, report) in reports.iter().enumerate() {
        if report_index.insert(report.form, idx).is_some() {
            return None;
        }
    }
    let mut target_form = None;
    for (p, q) in old.plugins().iter().zip(reg.plugins()) {
        let pin = state.pinned.iter().find(|x| x.name == p.key.raw_name())?;
        let active = p.role.is_active;
        let expected = if active { created } else { pin };
        if p.key != q.key
            || p.slot.slot_index() != q.slot.slot_index()
            || p.role != q.role
            || p.header_flags != q.header_flags
            || expected.source.identity() != &q.source_identity
            || q.revision != Some(expected.revision)
        {
            return None;
        }
        if !active {
            if p.hedr != q.hedr || p.versions.len() != q.versions.len() {
                return None;
            }
            for (&before, &after) in p.versions.iter().zip(&q.versions) {
                let a = old.version(before).ok()?;
                let b = reg.version(after).ok()?;
                if a.raw_header != b.raw_header
                    || a.header_span != b.header_span
                    || a.payload_span != b.payload_span
                    || a.contribution_kind != b.contribution_kind
                    || old.form(a.form_handle).ok()?.stable_key
                        != reg.form(b.form_handle).ok()?.stable_key
                    || a.payload_span.slice(0, pin.source.as_slice()).ok()?
                        != b.payload_span.slice(0, expected.source.as_slice()).ok()?
                {
                    return None;
                }
            }
            continue;
        }
        if q.versions.len() != p.versions.len() + usize::from(is_create) {
            return None;
        }
        if is_create {
            let expected_count =
                p.hedr
                    .num_records
                    .checked_add(if build.new_group { 2 } else { 1 })?;
            let expected_next = p.hedr.next_form_id.checked_add(1)?;
            if q.hedr.version_bits != p.hedr.version_bits
                || q.hedr.num_records != expected_count
                || q.hedr.next_form_id != expected_next
                || q.all_groups.len() != p.all_groups.len() + usize::from(build.new_group)
            {
                return None;
            }
        } else if q.hedr != p.hedr || q.all_groups.len() != p.all_groups.len() {
            return None;
        }
        let mut prior_iter = p.versions.iter().copied();
        for &after in &q.versions {
            let b = reg.version(after).ok()?;
            let fb = reg.form(b.form_handle).ok()?;
            let &report_idx = report_index.get(&b.form_handle)?;
            let report = reports.get(report_idx)?;
            if !report.diagnostics.is_empty() || report.winner.active_version() != Some(after) {
                return None;
            }
            if fb.stable_key == build.key {
                if target_form.is_some() {
                    return None;
                }
                if !is_create {
                    let before = prior_iter.next()?;
                    let a = old.version(before).ok()?;
                    if old.form(a.form_handle).ok()?.stable_key != build.key {
                        return None;
                    }
                }
                if fb.versions.as_slice() != [after]
                    || fb.defining_plugin_idx != Some(q.idx)
                    || b.raw_form_id() != build.raw_form_id
                    || (u32::from(q.slot.slot_index()) << 24 | fb.stable_key.local().raw())
                        != build.published_form_id
                    || b.record_type().0 != *b"FLST"
                    || b.raw_header.internal_version != 131
                    || b.raw_flags().raw() != 0
                    || b.is_compressed
                    || b.contribution_kind != ContributionKind::InitialOwnDefinition
                    || report.scope != Scope::PartialFormList
                {
                    return None;
                }
                let RecordBodyOwned::Parsed { entries, .. } = &b.retained_fields()?.body else {
                    return None;
                };
                if entries.len() != build.raw_slots.len() {
                    return None;
                }
                for (entry, &expected_raw) in entries.iter().zip(&build.raw_slots) {
                    let FieldEntryOwned::Known {
                        framing,
                        value: FieldValueOwned::FormIdRef(id),
                        ..
                    } = entry
                    else {
                        return None;
                    };
                    if framing.tag.0 != *b"LNAM"
                        || framing.data_span.len != 4
                        || id.raw.raw() != expected_raw
                    {
                        return None;
                    }
                }
                target_form = Some(fb.handle);
            } else {
                let before = prior_iter.next()?;
                let a = old.version(before).ok()?;
                if a.raw_header != b.raw_header
                    || a.contribution_kind != b.contribution_kind
                    || old.form(a.form_handle).ok()?.stable_key != fb.stable_key
                    || a.payload_span.slice(0, pin.source.as_slice()).ok()?
                        != b.payload_span.slice(0, expected.source.as_slice()).ok()?
                {
                    return None;
                }
            }
        }
        if prior_iter.next().is_some() {
            return None;
        }
    }
    target_form
}

impl Document {
    pub fn create_flst(
        &mut self,
        revision: &DocumentRevision,
        targets: &[FormHandle],
        cancel: CancelControl,
    ) -> Result<FlstEditResult, Error> {
        self.change_flst(revision, FlstOp::Create(targets), cancel)
    }

    pub fn insert_flst_slot(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        index: usize,
        target: FormHandle,
        cancel: CancelControl,
    ) -> Result<FlstEditResult, Error> {
        self.change_flst(
            revision,
            FlstOp::Insert {
                form,
                index,
                target,
            },
            cancel,
        )
    }

    pub fn remove_flst_slot(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        index: usize,
        cancel: CancelControl,
    ) -> Result<FlstEditResult, Error> {
        self.change_flst(revision, FlstOp::Remove { form, index }, cancel)
    }

    pub fn set_flst_slot(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        index: usize,
        target: FormHandle,
        cancel: CancelControl,
    ) -> Result<FlstEditResult, Error> {
        self.change_flst(
            revision,
            FlstOp::Set {
                form,
                index,
                target,
            },
            cancel,
        )
    }

    fn change_flst(
        &mut self,
        revision: &DocumentRevision,
        op: FlstOp<'_>,
        cancel: CancelControl,
    ) -> Result<FlstEditResult, Error> {
        self.check_open_revision(revision)?;
        if self.is_dirty() || self.undo_depth() != 0 {
            return Err(Error::FlstEdit(FlstEditError::DraftNotClean));
        }
        if self.config.history_limit == 0 {
            return Err(ck_edit::Error::HistoryLimit.into());
        }
        let state = self.state.as_ref().unwrap();
        if state.has_usage {
            return Err(ck_edit::Error::UsageNotRebuildable.into());
        }
        if state.pinned.iter().any(|p| {
            p.path.as_ref().is_some_and(|path| {
                path.file_name().and_then(|s| s.to_str()) != Some(p.name.as_str())
            })
        }) {
            return Err(Error::FlstEdit(FlstEditError::SourceMismatch));
        }
        match &op {
            FlstOp::Create(targets) => {
                for &target in *targets {
                    canonical_row_for_handle(&state.view, target)?;
                }
            }
            FlstOp::Insert { form, target, .. } | FlstOp::Set { form, target, .. } => {
                canonical_row_for_handle(&state.view, *form)?;
                canonical_row_for_handle(&state.view, *target)?;
            }
            FlstOp::Remove { form, .. } => {
                canonical_row_for_handle(&state.view, *form)?;
            }
        }
        let is_create = matches!(op, FlstOp::Create(_));
        let ticket = if is_create {
            Some(self.reserve_own_form(revision)?)
        } else {
            if self
                .own_reservation
                .is_live(&(revision.generation(), revision.edit_sequence()))
            {
                return Err(Error::FlstEdit(FlstEditError::Reserved));
            }
            state.verify_files()?;
            None
        };
        let state = self.state.as_ref().unwrap();
        let reg = state.view.registry();
        let active_pin_index = state
            .pinned
            .iter()
            .position(|p| p.active)
            .ok_or(Error::FlstEdit(FlstEditError::UnsupportedPlugin))?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(state.pinned.len())
            .map_err(|_| Error::FlstEdit(FlstEditError::Allocation))?;
        for p in reg.plugins() {
            let pin = state
                .pinned
                .iter()
                .find(|x| x.name == p.key.raw_name())
                .ok_or(Error::FlstEdit(FlstEditError::SourceMismatch))?;
            sources.push((&pin.source, pin.revision));
        }
        let remaining = self.config.source_budget.saturating_sub(
            state
                .pinned
                .iter()
                .map(|p| p.source.as_slice().len() as u64)
                .sum(),
        );
        let max_bytes = usize::try_from(remaining).unwrap_or(usize::MAX);
        let active_name = state.pinned[active_pin_index].name.clone();
        let map_build_err = |err: FlstEditError| match err {
            FlstEditError::Budget { required, .. } => Error::SourceBudgetExceeded {
                plugin: active_name.clone(),
                size: required as u64,
                remaining,
            },
            other => Error::FlstEdit(other),
        };
        let mut build = match op {
            FlstOp::Create(targets) => {
                let built = build_flst_create(&state.view, &sources, targets, max_bytes)
                    .map_err(map_build_err)?;
                let ticket = ticket
                    .as_ref()
                    .ok_or(Error::FlstEdit(FlstEditError::Binding))?;
                if built.plan.as_ref() != Some(ticket.plan()) {
                    return Err(Error::FlstEdit(FlstEditError::Binding));
                }
                self.validate_own_form(ticket)?;
                built
            }
            FlstOp::Insert {
                form,
                index,
                target,
            } => build_flst_insert(&state.view, &sources, form, index, target, max_bytes)
                .map_err(map_build_err)?,
            FlstOp::Remove { form, index } => {
                build_flst_remove(&state.view, &sources, form, index, max_bytes)
                    .map_err(map_build_err)?
            }
            FlstOp::Set {
                form,
                index,
                target,
            } => build_flst_set(&state.view, &sources, form, index, target, max_bytes)
                .map_err(map_build_err)?,
        };
        let Some(bytes) = build.bytes.take() else {
            if cancel.should_cancel(Phase::Publish) {
                return Err(Error::Cancelled {
                    phase: Phase::Publish,
                    diagnostics: CandidateDiagnostics {
                        cancelled_at: Some(Phase::Publish),
                        ..Default::default()
                    },
                });
            }
            let form = match op {
                FlstOp::Set { form, .. } => form,
                _ => unreachable!(),
            };
            return Ok(FlstEditResult {
                form,
                raw_form_id: build.raw_form_id,
                published_form_id: build.published_form_id,
                slot_count: build.raw_slots.len(),
                changed: false,
            });
        };
        if bytes.len() as u64 > remaining {
            return Err(Error::SourceBudgetExceeded {
                plugin: active_name,
                size: bytes.len() as u64,
                remaining,
            });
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
        let created = PinnedPlugin {
            name: active_name,
            source: MemorySource::from_vec(
                bytes,
                SourceGeneration::new(self.next_source_generation),
            ),
            revision: SourceRevision(self.next_source_revision),
            path: None,
            active: true,
        };
        let mut inputs: Vec<_> = state
            .pinned
            .iter()
            .map(PinnedPlugin::as_session_plugin)
            .collect();
        inputs[active_pin_index] = created.as_session_plugin();
        let mut diagnostics = CandidateDiagnostics::default();
        let mut target_handle = None;
        let mut failure = None;
        let view = self
            .session
            .load_observed(&inputs, None, None, |event| {
                match event {
                    Progress::Begin(phase) => {
                        diagnostics.phases_started.push(phase);
                        if cancel.should_cancel(phase) {
                            diagnostics.cancelled_at = Some(phase);
                            return false;
                        }
                        if phase == Phase::Publish {
                            if target_handle.is_none() {
                                failure = Some(Error::FlstEdit(FlstEditError::Verification));
                                return false;
                            }
                            if let Err(e) = state.verify_files() {
                                failure = Some(e);
                                return false;
                            }
                        }
                    }
                    Progress::Validated(reg, reports) => {
                        target_handle =
                            verify_flst(state, &created, reports, reg, &build, is_create);
                    }
                    _ => {}
                }
                true
            })
            .map_err(|e| match diagnostics.cancelled_at {
                Some(phase) => Error::Cancelled { phase, diagnostics },
                None => failure.unwrap_or(Error::FlstEdit(FlstEditError::Session(e))),
            })?;
        let slot_count = build.raw_slots.len();
        let owner = build.key.namespace().canonical_name().to_owned();
        let local = build.key.local().raw();
        let state = self.state.as_mut().unwrap();
        let alternate = std::mem::replace(&mut state.pinned[active_pin_index], created);
        state.history = EditHistory::new();
        state.history.creation = Some(Creation {
            owner,
            alternate,
            applied: true,
            kind: if is_create {
                StructuralKind::FlstCreate { slot_count }
            } else {
                StructuralKind::FlstEdit { slot_count }
            },
            second_local: None,
            local,
            bits: 0,
        });
        state.install_creation_view(view, sequence);
        self.next_source_generation = next_generation;
        self.next_source_revision = next_revision;
        Ok(FlstEditResult {
            form: target_handle.expect("verified before publication"),
            raw_form_id: build.raw_form_id,
            published_form_id: build.published_form_id,
            slot_count,
            changed: true,
        })
    }
}

#[test]
fn register_c32_revision_exhaustion_before_publication() {
    use crate::{OpenRequest, PluginInput};
    for field in 0..3 {
        let mut bytes = ck_fields::build_single_glob_esp("Flst.esp", "Seed", 1.0, 362)
            .unwrap()
            .bytes;
        bytes[34] = 2;
        bytes[38] = 1;
        let mut d = Document::new(Default::default());
        d.open(
            OpenRequest::new(vec![PluginInput::from_memory("Flst.esp", bytes, true)]),
            CancelControl::none(),
        )
        .unwrap();
        match field {
            0 => d.state.as_mut().unwrap().edit_sequence = u64::MAX,
            1 => d.next_source_revision = u64::MAX,
            _ => d.next_source_generation = u64::MAX,
        }
        let r = d.revision();
        let target = d.select_form(&r, "Flst.esp", 0x800).unwrap().handle();
        let before = d.status();
        assert!(matches!(
            d.create_flst(&r, &[target], CancelControl::none()),
            Err(Error::RevisionExhausted)
        ));
        assert_eq!(before, d.status());
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), target);
    }
}
