use crate::{
    creation::Creation, document::OpenState, edit_history::EditHistory, open::PinnedPlugin,
    CancelControl, CandidateDiagnostics, Document, DocumentRevision, Error, FormHandle, Phase,
};
use ck_edit::CreateGlobError as Failure;
use ck_fields::{build_single_glob_esp, SingleGlobEspError};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::{
    empty_esp::{EmptyEsp, Master},
    SourceRevision,
};
use ck_session::Progress;
use ck_store::{ContributionKind, FormRegistry, PluginRecord};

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

fn group(name: &str, edid: &str, bits: u32, raw: u32) -> Result<Vec<u8>, Error> {
    let candidate =
        build_single_glob_esp(name, edid, f32::from_bits(bits), 362).map_err(|e| match e {
            SingleGlobEspError::Group(c) => Error::Creation(Failure::Candidate(c)),
            _ => layout(),
        })?;
    let mut bytes = candidate.bytes;
    let mut group = bytes.split_off(42);
    group[36..40].copy_from_slice(&raw.to_le_bytes());
    Ok(group)
}

fn parent(
    doc: &Document,
    reg: &FormRegistry,
    p: &PluginRecord,
    pin: &PinnedPlugin,
    dest: &str,
) -> Result<Option<(FormHandle, String, u32)>, Error> {
    crate::declared_esp::check_master(p)
        .map_err(|_| Error::Creation(Failure::UnsupportedPlugin))?;
    let bytes = pin.source.as_slice();
    if p.tes4.as_ref().ok_or_else(layout)?.header.data_size != 18
        || bytes.get(24..30) != Some(b"HEDR\x0c\0")
    {
        return Err(layout());
    }
    if p.versions.is_empty() && bytes.len() == 42 {
        return Ok(None);
    }
    let [id] = p.versions.as_slice() else {
        return Err(layout());
    };
    let v = reg.version(*id).map_err(|_| layout())?;
    let f = reg.form(v.form_handle).map_err(|_| layout())?;
    if v.contribution_kind != ContributionKind::InitialOwnDefinition
        || f.versions.as_slice() != [*id]
        || f.defining_plugin_idx != Some(p.idx)
        || f.stable_key.namespace() != &p.key
        || v.raw_form_id() != f.stable_key.local().raw()
        || !(0x800..=0xffffff).contains(&v.raw_form_id())
        || !(108..=362).contains(&bytes.len())
    {
        return Err(layout());
    }
    let info = doc.inspect_typed_form(&doc.revision(), f.handle)?;
    let crate::TypedInspectionPayload::GlobV131 { fields, .. } = info.payload else {
        return Err(layout());
    };
    let edid = fields.edid.ok_or_else(layout)?;
    let text = std::str::from_utf8(edid.raw_bytes().strip_suffix(&[0]).ok_or_else(layout)?)
        .map_err(|_| layout())?;
    let bits = fields.fltv.ok_or_else(layout)?.raw_bits();
    if bytes[42..] != group(dest, text, bits, v.raw_form_id())? {
        return Err(layout());
    }
    Ok(Some((f.handle, text.to_owned(), bits)))
}

struct Candidate {
    index: usize,
    bytes: Vec<u8>,
    raw: u32,
    published: u32,
    bits: u32,
    owner: String,
}

fn candidate(
    doc: &Document,
    state: &OpenState,
    masters: &[&str],
    from: FormHandle,
    rename: Option<&str>,
    plan: &ck_edit::OwnFormPlan,
) -> Result<Candidate, Error> {
    let reg = state.view.registry();
    let active = reg
        .plugin(reg.active_plugin_idx().ok_or_else(layout)?)
        .ok_or_else(layout)?;
    let index = state
        .pinned
        .iter()
        .position(|p| p.active)
        .ok_or_else(layout)?;
    let base = state.pinned[index].source.as_slice();
    let dest = active.key.raw_name();
    if masters.is_empty()
        || masters.len() > 2
        || reg.plugins().len() > 4
        || !active.versions.is_empty()
        || active.hedr.next_form_id != 0x800
        || plan.cursor != 0x800
        || plan.key.local().raw() != 0x800
    {
        return Err(layout());
    }
    let mut ordered = reg.plugins().iter().take(active.plan_index);
    for name in masters {
        if !ordered.any(|p| p.key.raw_name() == *name) {
            return Err(Error::Creation(Failure::Binding));
        }
    }
    let declarations: Vec<_> = masters
        .iter()
        .map(|name| Master { name, data: 0 })
        .collect();
    let mut bytes = EmptyEsp {
        destination: dest,
        internal_version: 131,
        version_bits: 1f32.to_bits(),
        next_form_id: 0x800,
        masters: &declarations,
    }
    .serialize(1024)
    .map_err(|_| layout())?;
    bytes[22..24].copy_from_slice(base.get(22..24).ok_or_else(layout)?);
    if bytes != base {
        return Err(layout());
    }
    let f = reg.form(from).map_err(|_| Error::StaleHandle)?;
    let owner = reg.plugin(f.namespace_idx).ok_or_else(layout)?;
    let ordinal = masters
        .iter()
        .position(|&name| name == owner.key.raw_name())
        .ok_or(Error::Creation(Failure::Binding))?;
    let mut source = None;
    let mut seen: Vec<String> = Vec::new();
    for p in reg.plugins().iter().filter(|p| p.idx != active.idx) {
        let pin = state
            .pinned
            .iter()
            .find(|pin| pin.name == p.key.raw_name())
            .ok_or_else(layout)?;
        if let Some((handle, id, bits)) = parent(doc, reg, p, pin, dest)? {
            if rename.is_some_and(|s| s.eq_ignore_ascii_case(&id))
                || seen.iter().any(|s| id.eq_ignore_ascii_case(s))
            {
                return Err(Error::Creation(Failure::EditorIdCollision));
            }
            seen.push(id.clone());
            if handle == from {
                source = Some((id, bits));
            }
        }
    }
    let (id, bits) = source.ok_or_else(layout)?;
    let local = f.stable_key.local().raw();
    let (raw, published, namespace, next) = if rename.is_some() {
        (
            plan.raw_form_id,
            plan.published_form_id,
            &active.key,
            plan.key.local().raw() + 1,
        )
    } else {
        (
            (ordinal as u32) << 24 | local,
            u32::from(owner.slot.slot_index()) << 24 | local,
            &owner.key,
            plan.cursor,
        )
    };
    bytes[34..38].copy_from_slice(&2u32.to_le_bytes());
    bytes[38..42].copy_from_slice(&next.to_le_bytes());
    bytes.extend(group(dest, rename.unwrap_or(&id), bits, raw)?);
    Ok(Candidate {
        index,
        bytes,
        raw,
        published,
        bits,
        owner: namespace.canonical_name().to_owned(),
    })
}

fn verify(
    reg: &FormRegistry,
    owner: &str,
    raw: u32,
    published: u32,
    duplicate: bool,
) -> Option<FormHandle> {
    let active = reg.plugin(reg.active_plugin_idx()?)?;
    let [id] = active.versions.as_slice() else {
        return None;
    };
    let version = reg.version(*id).ok()?;
    let form = reg.form(version.form_handle).ok()?;
    let namespace = reg.plugin(form.namespace_idx)?;
    let kind = if duplicate {
        ContributionKind::InitialOwnDefinition
    } else {
        ContributionKind::OverrideOfOwnDefinition
    };
    (form.stable_key.namespace().canonical_name() == owner
        && form.stable_key.local().raw() == raw & 0xffffff
        && form.defining_plugin_idx == Some(namespace.idx)
        && version.raw_form_id() == raw
        && version.contribution_kind == kind
        && form.versions.len() == if duplicate { 1 } else { 2 }
        && (u32::from(namespace.slot.slot_index()) << 24 | form.stable_key.local().raw())
            == published
        && active.hedr.num_records == 2
        && active.hedr.next_form_id == 0x800 + u32::from(duplicate))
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
        let list = self.active_master_list(revision)?;
        let state = self.state.as_ref().unwrap();
        let Candidate {
            index,
            bytes,
            raw,
            published,
            bits,
            owner,
        } = candidate(
            self,
            state,
            &list.declared_masters,
            from,
            rename,
            ticket.plan(),
        )?;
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
                        target =
                            verify(reg, &owner, raw, published, rename.is_some()).filter(|&form| {
                                reports.iter().any(|r| {
                                    r.form == form
                                        && r.diagnostics.is_empty()
                                        && r.winner.active_version().is_some()
                                })
                            });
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
