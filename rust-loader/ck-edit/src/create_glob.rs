use super::{Editor, Error, Revision};
use ck_fields::{
    build_glob_v131_group_candidate, inspect_plugin_source, GlobCandidateError, GlobGroupCandidate,
    TrustedPlanSnapshot, FOURCC_GLOB,
};
use ck_io::{ByteSource, MemorySource, SourceGeneration};
use ck_keys::{CompleteFormOccupancy, FreshFormError, KeyProfile, KeySession, StableFormKey};
use ck_masters::{
    resolve_standalone, MasterPolicy, PluginCatalog, PluginSelection, SourceRevision,
};
use ck_session::{Plugin, Progress};
use ck_store::{FormHandle, FormRegistry, GroupChildItem, PluginIngestState, PluginRecord};
use std::collections::HashMap;
use std::sync::Arc;
use CreateGlobError::*;

const MAX_BYTES: usize = 16 << 20;
const MAX_RECORDS: usize = 65536;
const GROUP_HEADER: usize = 24;

#[derive(Debug, PartialEq, Eq)]
pub enum CreateGlobError {
    Edit(Error),
    DraftNotClean,
    Reserved,
    SourceMismatch,
    UnsupportedPlugin,
    UnsupportedLayout,
    Binding,
    EditorIdCollision,
    FormIdCollision,
    Exhausted,
    Candidate(GlobCandidateError),
    Limit,
    Allocation,
    CounterExhausted,
    Verification,
    Session(ck_session::Error),
}

#[derive(Debug)]
pub struct GlobReservation<'a> {
    revision: Revision,
    lease: Arc<u64>,
    source: &'a MemorySource,
    source_revision: SourceRevision,
    candidate: GlobGroupCandidate,
    existing: Option<(usize, usize)>,
    count: u32,
}

impl GlobReservation<'_> {
    pub fn output_len(&self) -> usize {
        self.source.as_slice().len() + self.candidate.bytes.len()
            - if self.existing.is_some() {
                GROUP_HEADER
            } else {
                0
            }
    }

    pub fn key(&self) -> &StableFormKey {
        &self.candidate.key
    }
}

#[derive(Debug)]
pub struct CreatedGlob {
    pub key: StableFormKey,
    pub form: FormHandle,
    pub source: MemorySource,
    pub source_revision: SourceRevision,
    pub revision: Revision,
}

fn check_editor_ids(
    source: &MemorySource,
    span: ck_format::ByteSpan,
    edid: &str,
) -> Result<(), CreateGlobError> {
    let payload = span
        .slice(0, source.as_slice())
        .map_err(|_| UnsupportedLayout)?;
    for field in ck_format::SubrecordIter::new(payload, 0) {
        let field = field.map_err(|_| UnsupportedLayout)?;
        if field.tag == ck_fields::FOURCC_EDID {
            let raw = field
                .data_span
                .slice(0, payload)
                .map_err(|_| UnsupportedLayout)?;
            let text = raw.strip_suffix(&[0]).ok_or(UnsupportedLayout)?;
            if text.contains(&0) {
                return Err(UnsupportedLayout);
            }
            if text.eq_ignore_ascii_case(edid.as_bytes()) {
                return Err(EditorIdCollision);
            }
        }
    }
    Ok(())
}

fn inventory(
    source: &MemorySource,
    registry: &FormRegistry,
    plugin: &PluginRecord,
    edid: &str,
) -> Result<(Vec<StableFormKey>, Vec<StableFormKey>), CreateGlobError> {
    let header = plugin.tes4.as_ref().ok_or(UnsupportedLayout)?;
    check_editor_ids(source, header.payload_span, edid)?;
    let mut live = Vec::new();
    let mut deleted = Vec::new();
    for &handle in &plugin.versions {
        let v = registry.version(handle).map_err(|_| UnsupportedLayout)?;
        let form = registry
            .form(v.form_handle)
            .map_err(|_| UnsupportedLayout)?;
        if form.versions.as_slice() != [handle]
            || form.stable_key.namespace() != &plugin.key
            || form.stable_key.local().raw() != v.raw_form_id()
            || v.parent_group.is_none()
            || v.is_compressed
        {
            return Err(UnsupportedLayout);
        }
        check_editor_ids(source, v.payload_span, edid)?;
        let keys = if v.raw_flags().is_deleted() {
            &mut deleted
        } else {
            &mut live
        };
        keys.try_reserve(1).map_err(|_| Allocation)?;
        keys.push(form.stable_key.clone());
    }
    Ok((live, deleted))
}

fn insertion(
    registry: &FormRegistry,
    plugin: &PluginRecord,
) -> Result<Option<(usize, usize)>, CreateGlobError> {
    let mut existing = None;
    for &handle in &plugin.root_groups {
        let g = registry.group(handle).map_err(|_| UnsupportedLayout)?;
        if g.header.group_type_raw != 0 {
            return Err(UnsupportedLayout);
        }
        for child in &g.children {
            let GroupChildItem::Version(id) = child else {
                return Err(UnsupportedLayout);
            };
            let v = registry.version(*id).map_err(|_| UnsupportedLayout)?;
            if v.record_type().0 != g.header.label {
                return Err(UnsupportedLayout);
            }
        }
        if g.header.label == FOURCC_GLOB.0 {
            if existing.is_some() {
                return Err(UnsupportedLayout);
            }
            let end = g.total_span.checked_end().ok_or(UnsupportedLayout)?;
            existing = Some((g.total_span.offset as usize, end as usize));
        }
    }
    Ok(existing)
}

impl Editor<'_> {
    pub fn reserve_glob<'a>(
        &mut self,
        revision: &Revision,
        source: &'a MemorySource,
        source_revision: SourceRevision,
        edid: &str,
        fltv: f32,
    ) -> Result<GlobReservation<'a>, CreateGlobError> {
        self.check(revision).map_err(Edit)?;
        if self.undo_depth() != 0 || self.change_count() != 0 {
            return Err(DraftNotClean);
        }
        if self
            .reservation
            .upgrade()
            .is_some_and(|lease| *lease == revision.sequence())
        {
            return Err(Reserved);
        }
        let reg = self.base.registry();
        let [p] = reg.plugins() else {
            return Err(UnsupportedPlugin);
        };
        if !self._writer.is_standalone_memory()
            || p.revision != Some(source_revision)
            || source.identity() != &p.source_identity
        {
            return Err(SourceMismatch);
        }
        if source.as_slice().len() > MAX_BYTES || p.versions.len() >= MAX_RECORDS {
            return Err(Limit);
        }
        let name = p.key.raw_name();
        let snapshot =
            inspect_plugin_source(source, name.as_bytes(), p.revision, Default::default())
                .map_err(|_| Binding)?;
        let meta = snapshot.metadata();
        if !meta.masters.is_empty()
            || p.header_flags.raw != 0
            || !p.role.is_active
            || p.role.is_effective_master
            || p.role.is_base_master
            || p.key.extension() != ck_masters::PluginExtension::Esp
        {
            return Err(UnsupportedPlugin);
        }
        if meta.header.internal_version != 131
            || meta.header.form_id != 0
            || meta.hedr_span.offset != 30
            || meta.hedr_span.len != 12
            || meta.hedr.version_bits != 1.0f32.to_bits()
            || meta.hedr != p.hedr
            || p.ingest_state != PluginIngestState::Completed
            || !p.unkeyed_records.is_empty()
            || p.root_groups.len() != p.all_groups.len()
            || p.hedr.num_records as usize != p.versions.len() + p.all_groups.len()
        {
            return Err(UnsupportedLayout);
        }
        let existing = insertion(reg, p)?;
        let (live, deleted) = inventory(source, reg, p, edid)?;
        let policy = MasterPolicy::default();
        let catalog =
            PluginCatalog::build(vec![snapshot.to_catalog_candidate()], policy.name_policy)
                .map_err(|_| Binding)?;
        let selection = PluginSelection::new(Vec::new()).with_active(name);
        let plan = resolve_standalone(&catalog, &selection, &policy).map_err(|_| Binding)?;
        let keys = KeySession::build(
            &plan,
            reg.session_generation(),
            KeyProfile::fallout4_candidate_conservative(),
        )
        .map_err(|_| Binding)?;
        let trusted = TrustedPlanSnapshot::build(&plan, &keys, policy.mast_nul_policy, &[snapshot])
            .map_err(|_| Binding)?;
        let context = trusted
            .bind_source(&keys, &p.key, source)
            .map_err(|_| Binding)?
            .context();
        let occupancy = CompleteFormOccupancy {
            active: &live,
            deleted: &deleted,
            reserved: &[],
        };
        let cursor = p.hedr.next_form_id;
        let candidate = build_glob_v131_group_candidate(context, cursor, occupancy, edid, fltv)
            .map_err(|e| match e {
                GlobCandidateError::Proposal(FreshFormError::Exhausted) => Exhausted,
                other => Candidate(other),
            })?;
        if candidate.key.local().raw() != cursor {
            return Err(FormIdCollision);
        }
        if cursor == 0x00ff_ffff {
            return Err(Exhausted);
        }
        let count = p
            .hedr
            .num_records
            .checked_add(if existing.is_some() { 1 } else { 2 })
            .ok_or(Limit)?;
        let lease = Arc::new(revision.sequence());
        self.reservation = Arc::downgrade(&lease);
        Ok(GlobReservation {
            revision: revision.clone(),
            lease,
            source,
            source_revision,
            candidate,
            existing,
            count,
        })
    }

    pub fn commit_glob(
        &mut self,
        ticket: GlobReservation<'_>,
    ) -> Result<CreatedGlob, CreateGlobError> {
        self.commit_glob_with_floor(ticket, SourceGeneration::new(0), SourceRevision(0))
    }

    pub fn commit_glob_with_floor(
        &mut self,
        ticket: GlobReservation<'_>,
        minimum_generation: SourceGeneration,
        minimum_revision: SourceRevision,
    ) -> Result<CreatedGlob, CreateGlobError> {
        self.check(&ticket.revision).map_err(Edit)?;
        if self.reservation.as_ptr() != Arc::as_ptr(&ticket.lease) {
            return Err(Edit(Error::StaleRevision));
        }
        let sequence = self.next().map_err(Edit)?;
        let generation = ticket
            .source
            .identity()
            .generation()
            .checked_next()
            .map_err(|_| CounterExhausted)?
            .max(minimum_generation);
        let source_revision = SourceRevision(
            ticket
                .source_revision
                .0
                .checked_add(1)
                .ok_or(CounterExhausted)?,
        )
        .max(minimum_revision);
        let source = MemorySource::from_vec(ticket.render()?, generation);
        let key = ticket.candidate.key;
        let plugin = Plugin {
            name: key.namespace().raw_name().as_bytes(),
            revision: Some(source_revision),
            active: true,
            source: &source,
        };
        let expected = self.base.forms().len() + 1;
        let mut rows = HashMap::new();
        rows.try_reserve(expected).map_err(|_| Allocation)?;
        let mut created = None;
        let mut failed = false;
        let view = self
            ._writer
            .load_observed(&[plugin], None, None, |event| {
                if matches!(event, Progress::Begin(ck_session::Phase::Publish)) && created.is_none()
                {
                    failed = true;
                    return false;
                }
                if let Progress::Validated(reg, reports) = event {
                    created = verify(
                        reg,
                        &key,
                        ticket.count,
                        &source,
                        &ticket.candidate.bytes[GROUP_HEADER..],
                    );
                    failed = reports.len() != expected
                        || !reports.iter().any(|r| {
                            Some(r.form) == created && r.winner.active_version().is_some()
                        });
                    if !failed {
                        rows.extend(reports.iter().enumerate().map(|(i, r)| (r.form, i)));
                        failed = rows.len() != expected;
                    }
                    return !failed;
                }
                true
            })
            .map_err(|e| if failed { Verification } else { Session(e) })?;
        self.rows = rows;
        self.base = view;
        self.revision.sequence = sequence;
        Ok(CreatedGlob {
            key,
            form: created.expect("validated before publication"),
            source,
            source_revision,
            revision: self.revision(),
        })
    }
}

impl GlobReservation<'_> {
    fn render(&self) -> Result<Vec<u8>, CreateGlobError> {
        let original = self.source.as_slice();
        let group = &self.candidate.bytes;
        let (at, addition) = match self.existing {
            Some((_, end)) => (end, &group[GROUP_HEADER..]),
            None => (original.len(), group.as_slice()),
        };
        let size = original
            .len()
            .checked_add(addition.len())
            .filter(|&n| n <= MAX_BYTES)
            .ok_or(Limit)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Allocation)?;
        bytes.extend_from_slice(&original[..at]);
        bytes.extend_from_slice(addition);
        bytes.extend_from_slice(&original[at..]);
        if let Some((start, end)) = self.existing {
            let len = u32::try_from(end - start + addition.len()).map_err(|_| Limit)?;
            bytes[start + 4..start + 8].copy_from_slice(&len.to_le_bytes());
        }
        bytes[34..38].copy_from_slice(&self.count.to_le_bytes());
        bytes[38..42].copy_from_slice(&(self.key().local().raw() + 1).to_le_bytes());
        Ok(bytes)
    }
}

fn verify(
    reg: &FormRegistry,
    key: &StableFormKey,
    count: u32,
    source: &MemorySource,
    record: &[u8],
) -> Option<FormHandle> {
    let [p] = reg.plugins() else { return None };
    let f = reg.form_by_stable_key(key)?;
    let [id] = f.versions.as_slice() else {
        return None;
    };
    let v = reg.version(*id).ok()?;
    let group = reg.group(v.parent_group?).ok()?;
    let raw = source
        .as_slice()
        .get(v.header_span.offset as usize..v.payload_span.checked_end()? as usize)?;
    (p.hedr.num_records == count
        && p.hedr.next_form_id == key.local().raw() + 1
        && p.versions.len() + p.all_groups.len() == count as usize
        && group.header.label == FOURCC_GLOB.0
        && group.header.group_type_raw == 0
        && v.record_type() == FOURCC_GLOB
        && raw == record)
        .then_some(f.handle)
}
