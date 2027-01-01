use crate::{
    creation::Creation, document::OpenState, edit_history::EditHistory, open::PinnedPlugin,
    CancelControl, CandidateDiagnostics, Document, DocumentRevision, Error, FormHandle, Phase,
};
use ck_edit::CreateGlobError as Failure;
use ck_io::{ByteSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::Progress;
use ck_store::{ContributionKind, FormRegistry};

#[derive(Debug)]
pub struct GlobCopy {
    pub form: FormHandle,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub bits: u32,
}

fn layout() -> Error {
    Error::Creation(Failure::UnsupportedLayout)
}

fn verify_prior(
    state: &OpenState,
    created: &PinnedPlugin,
    reg: &FormRegistry,
    duplicate: bool,
) -> Option<()> {
    let old = state.view.registry();
    if old.plugins().len() != reg.plugins().len()
        || old.forms_in_encounter_order().len() + usize::from(duplicate)
            != reg.forms_in_encounter_order().len()
    {
        return None;
    }
    for (p, q) in old.plugins().iter().zip(reg.plugins()) {
        let pin = state.pinned.iter().find(|x| x.name == p.key.raw_name())?;
        let active = p.role.is_active;
        let expected = if active { created } else { pin };
        if p.key != q.key
            || p.slot.slot_index() != q.slot.slot_index()
            || p.role != q.role
            || expected.source.identity() != &q.source_identity
            || q.revision != Some(expected.revision)
            || q.versions.len() != p.versions.len() + usize::from(active)
        {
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
    }
    Some(())
}

fn verify(
    state: &OpenState,
    created: &PinnedPlugin,
    reports: &[ck_validate::FormReport],
    reg: &FormRegistry,
    group: &ck_fields::GlobGroupCandidate,
    raw: u32,
    published: u32,
    duplicate: bool,
) -> Option<FormHandle> {
    let active = reg.plugin(reg.active_plugin_idx()?)?;
    verify_prior(state, created, reg, duplicate)?;
    let old = state.view.registry();
    let prior = old.plugin(old.active_plugin_idx()?)?;
    let id = *active.versions.last()?;
    for &handle in &active.versions {
        let v = reg.version(handle).ok()?;
        let report = reports.iter().find(|r| r.form == v.form_handle)?;
        if !report.diagnostics.is_empty() || report.winner.active_version() != Some(handle) {
            return None;
        }
    }
    let version = reg.version(id).ok()?;
    let [g] = active.all_groups.as_slice() else {
        return None;
    };
    let node = reg.group(*g).ok()?;
    if version.parent_group != Some(*g)
        || node.header.label != *b"GLOB"
        || node.header.group_type_raw != 0
        || node.total_span.checked_end() != Some(created.source.len())
        || version.payload_span.checked_end() != Some(created.source.len())
        || created
            .source
            .as_slice()
            .get(version.header_span.offset as usize..)?
            != group.bytes.get(24..)?
    {
        return None;
    }
    let form = reg.form(version.form_handle).ok()?;
    let namespace = reg.plugin(form.namespace_idx)?;
    let kind = if duplicate {
        ContributionKind::InitialOwnDefinition
    } else {
        ContributionKind::OverrideOfOwnDefinition
    };
    (form.stable_key == group.key
        && form.stable_key.local().raw() == raw & 0xffffff
        && form.defining_plugin_idx == Some(namespace.idx)
        && version.raw_form_id() == raw
        && version.contribution_kind == kind
        && form.versions.len() == if duplicate { 1 } else { 2 }
        && (u32::from(namespace.slot.slot_index()) << 24 | form.stable_key.local().raw())
            == published
        && active.root_groups.len() == 1
        && active.hedr.num_records as usize == active.versions.len() + 1
        && active.hedr.next_form_id == prior.hedr.next_form_id.checked_add(u32::from(duplicate))?)
    .then_some(form.handle)
}

impl Document {
    pub fn duplicate_glob(
        &mut self,
        revision: &DocumentRevision,
        from: FormHandle,
        edid: &str,
        cancel: CancelControl,
    ) -> Result<GlobCopy, Error> {
        self.copy_glob(revision, from, Some(edid), cancel)
    }
    pub fn override_glob(
        &mut self,
        revision: &DocumentRevision,
        from: FormHandle,
        cancel: CancelControl,
    ) -> Result<GlobCopy, Error> {
        self.copy_glob(revision, from, None, cancel)
    }
    fn copy_glob(
        &mut self,
        revision: &DocumentRevision,
        from: FormHandle,
        rename: Option<&str>,
        cancel: CancelControl,
    ) -> Result<GlobCopy, Error> {
        self.check_overlay_revision(revision)?;
        if self.is_dirty() || self.undo_depth() != 0 {
            return Err(Error::Creation(Failure::DraftNotClean));
        }
        if self.config.history_limit == 0 {
            return Err(ck_edit::Error::HistoryLimit.into());
        }
        let state = self.state.as_ref().unwrap();
        if state.has_usage {
            return Err(ck_edit::Error::UsageNotRebuildable.into());
        }
        if state.pinned.len() > 4
            || state
                .pinned
                .iter()
                .any(|p| p.source.as_slice().len() > 1024)
        {
            return Err(Error::Creation(Failure::Limit));
        }
        if state.pinned.iter().any(|p| {
            p.path.as_ref().is_some_and(|path| {
                path.file_name().and_then(|s| s.to_str()) != Some(p.name.as_str())
            })
        }) {
            return Err(Error::Creation(Failure::SourceMismatch));
        }
        let ticket = self.reserve_own_form(revision)?;
        let state = self.state.as_ref().unwrap();
        let reg = state.view.registry();
        reg.form(from).map_err(|_| Error::StaleHandle)?;
        let index = state
            .pinned
            .iter()
            .position(|p| p.active)
            .ok_or_else(layout)?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(state.pinned.len())
            .map_err(|_| Error::Creation(Failure::Allocation))?;
        for p in reg.plugins() {
            if !p.role.is_active {
                crate::declared_esp::check_master(p)
                    .map_err(|_| Error::Creation(Failure::UnsupportedPlugin))?;
            }
            let pin = state
                .pinned
                .iter()
                .find(|x| x.name == p.key.raw_name())
                .ok_or_else(layout)?;
            sources.push((&pin.source, pin.revision));
        }
        let ck_edit::DeclaredGlobCopy {
            bytes,
            raw,
            published,
            bits,
            group,
            plan,
        } = ck_edit::build_declared_glob_copy(&state.view, &sources, from, rename)
            .map_err(Error::Creation)?;
        if &plan != ticket.plan() {
            return Err(Error::Creation(Failure::Binding));
        }
        let owner = group.key.namespace().canonical_name().to_owned();
        let remaining = self.config.source_budget.saturating_sub(
            state
                .pinned
                .iter()
                .map(|p| p.source.as_slice().len() as u64)
                .sum(),
        );
        let name = state.pinned[index].name.clone();
        if bytes.len() as u64 > remaining {
            return Err(Error::SourceBudgetExceeded {
                plugin: name,
                size: bytes.len() as u64,
                remaining,
            });
        }
        let created = PinnedPlugin {
            name,
            source: MemorySource::from_vec(
                bytes,
                SourceGeneration::new(self.next_source_generation),
            ),
            revision: SourceRevision(self.next_source_revision),
            path: None,
            active: true,
        };
        self.validate_own_form(&ticket)?;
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
        let mut inputs: Vec<_> = state
            .pinned
            .iter()
            .map(PinnedPlugin::as_session_plugin)
            .collect();
        inputs[index] = created.as_session_plugin();
        let mut diagnostics = CandidateDiagnostics::default();
        let mut target = None;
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
                            if target.is_none() {
                                failure = Some(Error::Creation(Failure::Verification));
                                return false;
                            }
                            if let Err(e) = state.verify_files() {
                                failure = Some(e);
                                return false;
                            }
                        }
                    }
                    Progress::Validated(reg, reports) => {
                        target = verify(
                            state,
                            &created,
                            reports,
                            reg,
                            &group,
                            raw,
                            published,
                            rename.is_some(),
                        );
                    }
                    _ => {}
                }
                true
            })
            .map_err(|e| match diagnostics.cancelled_at {
                Some(phase) => Error::Cancelled { phase, diagnostics },
                None => failure.unwrap_or(Error::Creation(Failure::Session(e))),
            })?;
        let state = self.state.as_mut().unwrap();
        let alternate = std::mem::replace(&mut state.pinned[index], created);
        state.history = EditHistory::new();
        state.history.creation = Some(Creation {
            owner,
            alternate,
            applied: true,
            local: raw & 0xffffff,
            bits,
        });
        state.install_creation_view(view, sequence);
        self.next_source_generation = next_generation;
        self.next_source_revision = next_revision;
        Ok(GlobCopy {
            form: target.expect("verified before publication"),
            raw_form_id: raw,
            published_form_id: published,
            bits,
        })
    }
}
