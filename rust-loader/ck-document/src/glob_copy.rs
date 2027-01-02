use crate::{
    creation::{Creation, StructuralKind},
    document::OpenState,
    edit_history::EditHistory,
    open::PinnedPlugin,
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

#[derive(Debug)]
pub struct GlobEdidChange {
    pub form: FormHandle,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub bits: u32,
    pub changed: bool,
}

#[derive(Debug)]
pub struct MiscValueChange {
    pub form: FormHandle,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub value: i32,
    pub changed: bool,
}

#[derive(Debug)]
pub struct EdidChange {
    pub record_type: ck_format::FourCc,
    pub form: FormHandle,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub changed: bool,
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

fn verify_edit(
    state: &OpenState,
    created: &PinnedPlugin,
    reports: &[ck_validate::FormReport],
    reg: &FormRegistry,
    from: FormHandle,
    raw: u32,
    published: u32,
) -> Option<FormHandle> {
    let old = state.view.registry();
    let active = reg.plugin(reg.active_plugin_idx()?)?;
    let prior = old.plugin(old.active_plugin_idx()?)?;
    if active.key != prior.key
        || active.hedr != prior.hedr
        || active.source_identity != *created.source.identity()
        || active.revision != Some(created.revision)
        || active.versions.len() != prior.versions.len()
        || active.all_groups.len() != 1
        || old.forms_in_encounter_order().len() != reg.forms_in_encounter_order().len()
    {
        return None;
    }
    let mut result = None;
    for (&before, &after) in prior.versions.iter().zip(&active.versions) {
        let a = old.version(before).ok()?;
        let b = reg.version(after).ok()?;
        let f = reg.form(b.form_handle).ok()?;
        let report = reports.iter().find(|r| r.form == b.form_handle)?;
        if a.raw_form_id() != b.raw_form_id()
            || a.record_type() != b.record_type()
            || a.contribution_kind != b.contribution_kind
            || old.form(a.form_handle).ok()?.stable_key != f.stable_key
            || !report.diagnostics.is_empty()
            || report.winner.active_version() != Some(after)
        {
            return None;
        }
        if a.form_handle == from {
            if b.raw_form_id() != raw
                || f.versions.as_slice() != [after]
                || f.defining_plugin_idx != Some(active.idx)
                || (u32::from(active.slot.slot_index()) << 24 | f.stable_key.local().raw())
                    != published
            {
                return None;
            }
            result = Some(b.form_handle);
        }
    }
    result
}

enum Operation<'a> {
    Kywd(&'a str),
    Misc(&'a str),
    MiscValue(i32),
    Copy(Option<&'a str>),
    Edit(&'a str, Option<(FormHandle, &'a str)>),
}
impl GlobCopy {
    fn from_change(c: GlobEdidChange) -> Self {
        Self {
            form: c.form,
            raw_form_id: c.raw_form_id,
            published_form_id: c.published_form_id,
            bits: c.bits,
        }
    }
}
impl Document {
    pub fn duplicate_glob(
        &mut self,
        revision: &DocumentRevision,
        from: FormHandle,
        edid: &str,
        cancel: CancelControl,
    ) -> Result<GlobCopy, Error> {
        self.change_glob(revision, from, Operation::Copy(Some(edid)), cancel)
            .map(|r| GlobCopy::from_change(r.0))
    }
    pub fn override_glob(
        &mut self,
        revision: &DocumentRevision,
        from: FormHandle,
        cancel: CancelControl,
    ) -> Result<GlobCopy, Error> {
        self.change_glob(revision, from, Operation::Copy(None), cancel)
            .map(|r| GlobCopy::from_change(r.0))
    }
    pub fn set_misc_value(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        value: i32,
        cancel: CancelControl,
    ) -> Result<MiscValueChange, Error> {
        self.check_open_revision(revision)?;
        let source = self
            .state
            .as_ref()
            .unwrap()
            .view
            .registry()
            .form(form)
            .map_err(|_| Error::StaleHandle)?;
        if source.type_state.uniform_type() != Some(ck_fields::FOURCC_MISC) {
            return Err(Error::GlobEdid(Failure::UnsupportedLayout));
        }
        let (result, _) = self.change_glob(revision, form, Operation::MiscValue(value), cancel)?;
        Ok(MiscValueChange {
            form: result.form,
            raw_form_id: result.raw_form_id,
            published_form_id: result.published_form_id,
            value,
            changed: result.changed,
        })
    }
    pub fn set_edid(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        replacement: &str,
        cancel: CancelControl,
    ) -> Result<EdidChange, Error> {
        self.check_open_revision(revision)?;
        let record_type = self
            .state
            .as_ref()
            .unwrap()
            .view
            .registry()
            .form(form)
            .map_err(|_| Error::StaleHandle)?
            .type_state
            .uniform_type();
        let result = match record_type {
            Some(ck_fields::FOURCC_GLOB) => {
                self.set_glob_edid(revision, form, replacement, cancel)?
            }
            Some(ck_fields::FOURCC_KYWD) => {
                self.change_glob(revision, form, Operation::Kywd(replacement), cancel)?
                    .0
            }
            Some(ck_fields::FOURCC_MISC) => {
                self.change_glob(revision, form, Operation::Misc(replacement), cancel)?
                    .0
            }
            _ => return Err(Error::GlobEdid(Failure::UnsupportedLayout)),
        };
        Ok(EdidChange {
            record_type: record_type.unwrap(),
            form: result.form,
            raw_form_id: result.raw_form_id,
            published_form_id: result.published_form_id,
            changed: result.changed,
        })
    }

    pub fn set_glob_edid(
        &mut self,
        revision: &DocumentRevision,
        form: FormHandle,
        replacement: &str,
        cancel: CancelControl,
    ) -> Result<GlobEdidChange, Error> {
        self.change_glob(revision, form, Operation::Edit(replacement, None), cancel)
            .map(|r| r.0)
    }
    pub fn set_glob_edid_pair(
        &mut self,
        revision: &DocumentRevision,
        requests: [(FormHandle, &str); 2],
        cancel: CancelControl,
    ) -> Result<[GlobEdidChange; 2], Error> {
        let [(form, name), second] = requests;
        let (first, other) =
            self.change_glob(revision, form, Operation::Edit(name, Some(second)), cancel)?;
        Ok([first, other.expect("pair validated")])
    }
    fn change_glob(
        &mut self,
        revision: &DocumentRevision,
        from: FormHandle,
        op: Operation<'_>,
        cancel: CancelControl,
    ) -> Result<(GlobEdidChange, Option<GlobEdidChange>), Error> {
        let kywd = matches!(op, Operation::Kywd(_));
        let misc = matches!(op, Operation::Misc(_));
        let existing_edit = !matches!(op, Operation::Copy(_));
        let error = if existing_edit {
            Error::GlobEdid
        } else {
            Error::Creation
        };
        self.check_open_revision(revision)?;
        if self.is_dirty() || self.undo_depth() != 0 {
            return Err(error(Failure::DraftNotClean));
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
            return Err(error(Failure::Limit));
        }
        if state.pinned.iter().any(|p| {
            p.path.as_ref().is_some_and(|path| {
                path.file_name().and_then(|s| s.to_str()) != Some(p.name.as_str())
            })
        }) {
            return Err(error(Failure::SourceMismatch));
        }
        let ticket = if existing_edit {
            if self
                .own_reservation
                .is_live(&(revision.generation(), revision.edit_sequence()))
            {
                return Err(error(Failure::Reserved));
            }
            state.verify_files()?;
            None
        } else {
            Some(self.reserve_own_form(revision)?)
        };
        let state = self.state.as_ref().unwrap();
        let reg = state.view.registry();
        reg.form(from).map_err(|_| Error::StaleHandle)?;
        let index = state
            .pinned
            .iter()
            .position(|p| p.active)
            .ok_or_else(|| error(Failure::UnsupportedLayout))?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(state.pinned.len())
            .map_err(|_| error(Failure::Allocation))?;
        for p in reg.plugins() {
            if !p.role.is_active {
                crate::declared_esp::check_master(p)
                    .map_err(|_| error(Failure::UnsupportedPlugin))?;
            }
            let pin = state
                .pinned
                .iter()
                .find(|x| x.name == p.key.raw_name())
                .ok_or_else(|| error(Failure::UnsupportedLayout))?;
            sources.push((&pin.source, pin.revision));
        }
        let remaining = self.config.source_budget.saturating_sub(
            state
                .pinned
                .iter()
                .map(|p| p.source.as_slice().len() as u64)
                .sum(),
        );

        let mut second = None;
        let mut changed = true;
        let (bytes, raw, published, bits, owner, copy) = match op {
            Operation::Copy(rename) => {
                let ck_edit::DeclaredGlobCopy {
                    bytes,
                    raw,
                    published,
                    bits,
                    group,
                    plan,
                } = ck_edit::build_declared_glob_copy(&state.view, &sources, from, rename)
                    .map_err(error)?;
                let ticket = ticket.as_ref().ok_or_else(|| error(Failure::Binding))?;
                if &plan != ticket.plan() {
                    return Err(error(Failure::Binding));
                }
                self.validate_own_form(ticket)?;
                let owner = group.key.namespace().canonical_name().to_owned();
                (
                    bytes,
                    raw,
                    published,
                    bits,
                    owner,
                    Some((group, rename.is_some())),
                )
            }
            _ => {
                let limit = usize::try_from(remaining).unwrap_or(usize::MAX);
                let (bytes, raw, published, bits) = match op {
                    Operation::MiscValue(value) => {
                        let edit = ck_edit::build_misc_value_edit(
                            &state.view,
                            &sources,
                            from,
                            value,
                            limit,
                        )
                        .map_err(error)?;
                        (edit.bytes, edit.raw, edit.published, 0)
                    }
                    Operation::Kywd(name) => {
                        let edit =
                            ck_edit::build_kywd_edid_edit(&state.view, &sources, from, name, limit)
                                .map_err(error)?;
                        (edit.bytes, edit.raw, edit.published, 0)
                    }
                    Operation::Misc(name) => {
                        let edit =
                            ck_edit::build_misc_edid_edit(&state.view, &sources, from, name, limit)
                                .map_err(error)?;
                        (edit.bytes, edit.raw, edit.published, 0)
                    }
                    Operation::Edit(name, Some((handle, replacement))) => {
                        reg.form(handle).map_err(|_| Error::StaleHandle)?;
                        let pair = ck_edit::build_glob_edid_pair(
                            &state.view,
                            &sources,
                            [(from, name), (handle, replacement)],
                            limit,
                        )
                        .map_err(error)?;
                        let [a, b] = pair.rows;
                        changed = a.changed;
                        second = Some(GlobEdidChange {
                            form: handle,
                            raw_form_id: b.raw,
                            published_form_id: b.published,
                            bits: b.bits,
                            changed: b.changed,
                        });
                        (pair.bytes, a.raw, a.published, a.bits)
                    }
                    Operation::Edit(name, None) => {
                        let edit =
                            ck_edit::build_glob_edid_edit(&state.view, &sources, from, name, limit)
                                .map_err(error)?;
                        (edit.bytes, edit.raw, edit.published, edit.bits)
                    }
                    Operation::Copy(_) => unreachable!(),
                };
                let Some(bytes) = bytes else {
                    if cancel.should_cancel(Phase::Publish) {
                        return Err(Error::Cancelled {
                            phase: Phase::Publish,
                            diagnostics: CandidateDiagnostics {
                                cancelled_at: Some(Phase::Publish),
                                ..Default::default()
                            },
                        });
                    }
                    return Ok((
                        GlobEdidChange {
                            changed: false,
                            form: from,
                            raw_form_id: raw,
                            published_form_id: published,
                            bits,
                        },
                        second,
                    ));
                };
                let owner = reg
                    .form(from)
                    .map_err(|_| Error::StaleHandle)?
                    .stable_key
                    .namespace()
                    .canonical_name()
                    .to_owned();
                (bytes, raw, published, bits, owner, None)
            }
        };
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
        let mut second_target = None;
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
                            if target.is_none() || (second.is_some() && second_target.is_none()) {
                                failure = Some(error(Failure::Verification));
                                return false;
                            }
                            if let Err(e) = state.verify_files() {
                                failure = Some(e);
                                return false;
                            }
                        }
                    }
                    Progress::Validated(reg, reports) => {
                        target = match &copy {
                            Some((group, duplicate)) => verify(
                                state, &created, reports, reg, group, raw, published, *duplicate,
                            ),
                            None => {
                                second_target = second.as_ref().and_then(|b| {
                                    verify_edit(
                                        state,
                                        &created,
                                        reports,
                                        reg,
                                        b.form,
                                        b.raw_form_id,
                                        b.published_form_id,
                                    )
                                });
                                verify_edit(state, &created, reports, reg, from, raw, published)
                            }
                        };
                    }
                    _ => {}
                }
                true
            })
            .map_err(|e| match diagnostics.cancelled_at {
                Some(phase) => Error::Cancelled { phase, diagnostics },
                None => failure.unwrap_or(error(Failure::Session(e))),
            })?;
        let state = self.state.as_mut().unwrap();
        let alternate = std::mem::replace(&mut state.pinned[index], created);
        state.history = EditHistory::new();
        state.history.creation = Some(Creation {
            owner,
            alternate,
            applied: true,
            kind: if existing_edit {
                if kywd {
                    StructuralKind::KywdEdid
                } else if matches!(op, Operation::MiscValue(_)) {
                    StructuralKind::MiscValue
                } else if misc {
                    StructuralKind::MiscEdid
                } else {
                    StructuralKind::GlobEdid
                }
            } else {
                StructuralKind::GlobCreate
            },
            local: if changed {
                raw & 0xffffff
            } else {
                second.as_ref().expect("changed second").raw_form_id & 0xffffff
            },
            second_local: second
                .as_ref()
                .filter(|b| changed && b.changed)
                .map(|b| b.raw_form_id & 0xffffff),
            bits,
        });
        state.install_creation_view(view, sequence);
        self.next_source_generation = next_generation;
        self.next_source_revision = next_revision;
        if let Some(b) = &mut second {
            b.form = second_target.expect("verified before publication");
        }
        Ok((
            GlobEdidChange {
                changed,
                form: target.expect("verified before publication"),
                raw_form_id: raw,
                published_form_id: published,
                bits,
            },
            second,
        ))
    }
}

#[test]
fn register_c24_revision_exhaustion_before_publication() {
    use crate::{OpenRequest, PluginInput};
    for field in 0..3 {
        let mut bytes = ck_fields::build_single_glob_esp("Pair.esp", "One", 1.0, 362)
            .unwrap()
            .bytes;
        let mut other = ck_fields::build_single_glob_esp("Pair.esp", "Two", 2.0, 362)
            .unwrap()
            .bytes;
        other[78] = 1;
        bytes.extend_from_slice(&other[66..]);
        bytes[34] = 3;
        bytes[38] = 2;
        bytes[46] = (bytes.len() - 42) as u8;
        let mut d = Document::new(Default::default());
        d.open(
            OpenRequest::new(vec![PluginInput::from_memory("Pair.esp", bytes, true)]),
            CancelControl::none(),
        )
        .unwrap();
        match field {
            0 => d.state.as_mut().unwrap().edit_sequence = u64::MAX,
            1 => d.next_source_revision = u64::MAX,
            _ => d.next_source_generation = u64::MAX,
        }
        let r = d.revision();
        let a = d.select_form(&r, "Pair.esp", 0x800).unwrap().handle();
        let b = d.find_form("Pair.esp", 0x801).unwrap();
        let before = d.status();
        assert!(matches!(
            d.set_glob_edid_pair(&r, [(a, "Other"), (b, "B")], CancelControl::none()),
            Err(Error::RevisionExhausted)
        ));
        assert_eq!(before, d.status());
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), a);
    }
}

#[test]
fn register_c33_revision_exhaustion_before_publication() {
    use crate::{OpenRequest, PluginInput};
    let native: &[u8; 185] = b"\
        TES4\x2a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\x00\x00\x00\
        HEDR\x0c\x00\x00\x00\x80\x3f\x02\x00\x00\x00\x01\x08\x00\x00\
        CNAM\x08\x00DEFAULT\x00\
        INTV\x04\x00\x01\x00\x00\x00\
        GRUP\x77\x00\x00\x00MISC\x00\x00\x00\x00\x22\x36\x00\x00\x00\x00\x00\x00\
        MISC\x47\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x22\x36\x00\x00\x83\x00\x00\x00\
        EDID\x0f\x00NckC33Original\x00\
        OBND\x0c\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
        FULL\x0c\x00NCK Control\x00\
        DATA\x08\x00\x11\x00\x00\x00\x00\x00\xa0\x3f";
    for field in 0..3 {
        let mut d = Document::new(Default::default());
        d.open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "NckC33Native.esp",
                native.to_vec(),
                true,
            )]),
            CancelControl::none(),
        )
        .unwrap();
        match field {
            0 => d.state.as_mut().unwrap().edit_sequence = u64::MAX,
            1 => d.next_source_revision = u64::MAX,
            _ => d.next_source_generation = u64::MAX,
        }
        let r = d.revision();
        let a = d
            .select_form(&r, "NckC33Native.esp", 0x800)
            .unwrap()
            .handle();
        let before = d.status();
        assert!(matches!(
            d.set_edid(&r, a, "NckC33RenamedLonger", CancelControl::none()),
            Err(Error::RevisionExhausted)
        ));
        assert_eq!(before, d.status());
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), a);
    }
}
