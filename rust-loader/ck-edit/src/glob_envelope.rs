use crate::CreateGlobError::{self, *};
use ck_fields::{
    build_glob_v131_group_candidate, inspect_plugin_source, GlobCandidateError, GlobGroupCandidate,
    PluginSourceSnapshot, TrustedPlanSnapshot, FOURCC_GLOB,
};
use ck_io::{ByteSource, MemorySource};
use ck_keys::{CompleteFormOccupancy, FreshFormError, KeyProfile, KeySession, StableFormKey};
use ck_masters::{
    empty_esp::{EmptyEsp, Master},
    resolve_standalone, MasterPolicy, PluginCatalog, PluginExtension, PluginSelection,
    PluginSlotClass, SourceRevision,
};
use ck_store::{FormRegistry, GroupChildItem, PluginIngestState, PluginRecord};

pub(crate) const MAX_BYTES: usize = 16 << 20;
const MAX_RECORDS: usize = 65536;
pub(crate) const GROUP_HEADER: usize = ck_format::GROUP_HEADER_SIZE as usize;

#[derive(Debug)]
pub(crate) struct GlobEnvelope<'a> {
    source: &'a MemorySource,
    candidate: GlobGroupCandidate,
    existing: Option<(usize, usize)>,
    count: u32,
    next: u32,
    size: usize,
}

pub(crate) struct RenderedGlob {
    pub(crate) bytes: Vec<u8>,
    pub(crate) candidate: GlobGroupCandidate,
    pub(crate) count: u32,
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

#[derive(Clone, Copy)]
enum Scope {
    OwnOnly,
    DeclaredChild,
}

fn insertion(
    source: &MemorySource,
    registry: &FormRegistry,
    plugin: &PluginRecord,
    scope: Scope,
) -> Result<Option<(usize, usize)>, CreateGlobError> {
    let header = plugin.tes4.as_ref().ok_or(UnsupportedLayout)?;
    let bytes = source.as_slice();
    let physical = |span: ck_format::ByteSpan| span.slice(0, bytes).map_err(|_| UnsupportedLayout);
    if plugin.root_groups != plugin.all_groups
        || plugin.hedr.num_records as usize
            != plugin
                .versions
                .len()
                .checked_add(plugin.all_groups.len())
                .ok_or(Limit)?
        || header.header_span.offset != 0
        || header.header_span.len != ck_format::RECORD_HEADER_SIZE
        || header.payload_span.offset != ck_format::RECORD_HEADER_SIZE
        || header.payload_span.len != u64::from(header.header.data_size)
        || ck_format::parse_record_header(physical(header.header_span)?, 0)
            .map_err(|_| UnsupportedLayout)?
            != header.header
    {
        return Err(UnsupportedLayout);
    }
    let mut offset = header.payload_span.checked_end().ok_or(UnsupportedLayout)?;
    let mut versions = plugin.versions.iter();
    let mut labels = std::collections::HashSet::new();
    if !plugin.role.is_active {
        if plugin.root_groups.len() > MAX_RECORDS {
            return Err(Limit);
        }
        labels
            .try_reserve(plugin.root_groups.len())
            .map_err(|_| Allocation)?;
    }
    let mut existing = None;
    for &handle in &plugin.root_groups {
        let g = registry.group(handle).map_err(|_| UnsupportedLayout)?;
        if g.header.group_type_raw != 0
            || g.plugin_idx != plugin.idx
            || g.parent_group.is_some()
            || g.header_span.offset != offset
            || g.header_span.len != ck_format::GROUP_HEADER_SIZE
            || ck_format::parse_group_header(physical(g.header_span)?, offset)
                .map_err(|_| UnsupportedLayout)?
                != g.header
            || (!plugin.role.is_active && !labels.insert(g.header.label))
            || g.total_span.offset != offset
            || g.total_span.len != u64::from(g.header.size)
        {
            return Err(UnsupportedLayout);
        }
        let end = g.total_span.checked_end().ok_or(UnsupportedLayout)?;
        offset = offset
            .checked_add(ck_format::GROUP_HEADER_SIZE)
            .ok_or(Limit)?;
        for child in &g.children {
            let GroupChildItem::Version(id) = child else {
                return Err(UnsupportedLayout);
            };
            let v = registry.version(*id).map_err(|_| UnsupportedLayout)?;
            if v.record_type().0 != g.header.label
                || versions.next() != Some(id)
                || v.parent_group != Some(handle)
                || v.plugin_idx != plugin.idx
                || (matches!(scope, Scope::OwnOnly) && v.namespace_idx != plugin.idx)
                || ck_format::parse_record_header(physical(v.header_span)?, offset)
                    .map_err(|_| UnsupportedLayout)?
                    != v.raw_header
                || v.header_span.offset != offset
                || v.header_span.len != ck_format::RECORD_HEADER_SIZE
                || v.header_span.checked_end() != Some(v.payload_span.offset)
                || v.payload_span.len != u64::from(v.raw_header.data_size)
            {
                return Err(UnsupportedLayout);
            }
            offset = v.payload_span.checked_end().ok_or(UnsupportedLayout)?;
        }
        if offset != end {
            return Err(UnsupportedLayout);
        }
        if g.header.label == FOURCC_GLOB.0 {
            if existing.is_some() {
                return Err(UnsupportedLayout);
            }
            existing = Some((
                usize::try_from(g.total_span.offset).map_err(|_| Limit)?,
                usize::try_from(end).map_err(|_| Limit)?,
            ));
        }
    }
    if offset != source.len() || versions.next().is_some() {
        return Err(UnsupportedLayout);
    }
    Ok(existing)
}

fn verify_declared(
    reg: &FormRegistry,
    source: &MemorySource,
    active: &PluginRecord,
    records: &[PluginRecord],
    parents: &[(&MemorySource, SourceRevision)],
    edid: &str,
    snapshots: &mut Vec<PluginSourceSnapshot>,
) -> Result<(), CreateGlobError> {
    if !active.versions.is_empty() || !active.all_groups.is_empty() {
        return Err(UnsupportedLayout);
    }
    let mut declarations = Vec::new();
    declarations
        .try_reserve_exact(records.len())
        .map_err(|_| Allocation)?;
    for (p, &(parent, revision)) in records.iter().zip(parents) {
        if p.revision != Some(revision) || parent.identity() != &p.source_identity {
            return Err(SourceMismatch);
        }
        if parent.as_slice().len() > MAX_BYTES || p.versions.len() > MAX_RECORDS {
            return Err(Limit);
        }
        if p.key.extension() != PluginExtension::Esm
            || p.role.slot_class != PluginSlotClass::Regular
            || !p.role.is_effective_master
            || p.role.is_active
            || p.file_localized
            || p.header_flags.raw != 1
            || p.ingest_state != PluginIngestState::Completed
            || !p.unkeyed_records.is_empty()
        {
            return Err(UnsupportedPlugin);
        }
        let name = p.key.raw_name();
        let snapshot =
            inspect_plugin_source(parent, name.as_bytes(), p.revision, Default::default())
                .map_err(|_| Binding)?;
        let meta = snapshot.metadata();
        if meta.header.flags != 1
            || meta.header.internal_version != 131
            || meta.header.form_id != 0
            || !meta.masters.is_empty()
            || meta.hedr != p.hedr
            || ![0.95f32.to_bits(), 1f32.to_bits()].contains(&p.hedr.version_bits)
        {
            return Err(UnsupportedPlugin);
        }
        insertion(parent, reg, p, Scope::OwnOnly)?;
        inventory(parent, reg, p, edid)?;
        declarations.push(Master { name, data: 0 });
        snapshots.push(snapshot);
    }
    let expected = EmptyEsp {
        destination: active.key.raw_name(),
        internal_version: 131,
        version_bits: 1f32.to_bits(),
        next_form_id: 0x800,
        masters: &declarations,
    }
    .serialize(MAX_BYTES)
    .map_err(|_| UnsupportedLayout)?;
    if source.as_slice() != expected {
        return Err(UnsupportedLayout);
    }
    Ok(())
}

fn updated_count(count: u32, existing: bool) -> Result<u32, CreateGlobError> {
    count.checked_add(if existing { 1 } else { 2 }).ok_or(Limit)
}

fn reserve_output(size: usize, limit: usize) -> Result<Vec<u8>, CreateGlobError> {
    let cap = limit.min(MAX_BYTES);
    if size > cap {
        return Err(Limit);
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| Allocation)?;
    if bytes.capacity() > cap {
        return Err(Limit);
    }
    Ok(bytes)
}

fn output_size(original: usize, addition: usize) -> Result<usize, CreateGlobError> {
    original.checked_add(addition).ok_or(Limit)
}

fn grown_size(start: usize, end: usize, addition: usize) -> Result<u32, CreateGlobError> {
    let old = end
        .checked_sub(start)
        .filter(|&n| n >= GROUP_HEADER)
        .ok_or(UnsupportedLayout)?;
    u32::try_from(output_size(old, addition)?).map_err(|_| Limit)
}

impl<'a> GlobEnvelope<'a> {
    pub(crate) fn prepare(
        reg: &FormRegistry,
        source: &'a MemorySource,
        source_revision: SourceRevision,
        parents: &[(&MemorySource, SourceRevision)],
        edid: &str,
        fltv: f32,
    ) -> Result<Self, CreateGlobError> {
        let (p, records) = reg.plugins().split_last().ok_or(UnsupportedPlugin)?;
        if parents.len() > 2 || records.len() != parents.len() {
            return Err(UnsupportedPlugin);
        }
        if p.revision != Some(source_revision) || source.identity() != &p.source_identity {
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
        if meta.masters.len() != parents.len()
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
        {
            return Err(UnsupportedLayout);
        }
        let existing = insertion(source, reg, p, Scope::OwnOnly)?;
        let (live, deleted) = inventory(source, reg, p, edid)?;
        let mut snapshots = Vec::new();
        snapshots
            .try_reserve_exact(reg.plugins().len())
            .map_err(|_| Allocation)?;
        if !parents.is_empty() {
            verify_declared(reg, source, p, records, parents, edid, &mut snapshots)?;
        }
        snapshots.push(snapshot);
        let policy = MasterPolicy::default();
        let catalog = PluginCatalog::build(
            snapshots
                .iter()
                .map(PluginSourceSnapshot::to_catalog_candidate)
                .collect(),
            policy.name_policy,
        )
        .map_err(|_| Binding)?;
        let selection =
            PluginSelection::from_names(records.iter().map(|r| r.key.raw_name())).with_active(name);
        let plan = resolve_standalone(&catalog, &selection, &policy).map_err(|_| Binding)?;
        let keys = KeySession::build(
            &plan,
            reg.session_generation(),
            KeyProfile::fallout4_candidate_conservative(),
        )
        .map_err(|_| Binding)?;
        for record in reg.plugins() {
            let ns = keys
                .plugin_by_plan_index(record.plan_index)
                .ok_or(Binding)?;
            if ns.key != record.key
                || ns.revision != record.revision
                || ns.slot != record.slot
                || ns.hedr != record.hedr
            {
                return Err(Binding);
            }
        }
        let trusted = TrustedPlanSnapshot::build(&plan, &keys, policy.mast_nul_policy, &snapshots)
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
        let count = updated_count(p.hedr.num_records, existing.is_some())?;
        let next = cursor.checked_add(1).ok_or(Exhausted)?;
        let addition = candidate
            .bytes
            .len()
            .checked_sub(if existing.is_some() { GROUP_HEADER } else { 0 })
            .ok_or(UnsupportedLayout)?;
        let size = output_size(source.as_slice().len(), addition)?;
        Ok(Self {
            source,
            candidate,
            existing,
            count,
            next,
            size,
        })
    }

    pub(crate) fn output_len(&self) -> usize {
        self.size
    }

    pub(crate) fn key(&self) -> &StableFormKey {
        &self.candidate.key
    }

    pub(crate) fn source(&self) -> &MemorySource {
        self.source
    }

    pub(crate) fn render(self, limit: usize) -> Result<RenderedGlob, CreateGlobError> {
        let original = self.source.as_slice();
        let group = &self.candidate.bytes;
        let (at, addition) = match self.existing {
            Some((_, end)) => (end, group.get(GROUP_HEADER..).ok_or(UnsupportedLayout)?),
            None => (original.len(), group.as_slice()),
        };
        let (prefix, suffix) = original.split_at_checked(at).ok_or(UnsupportedLayout)?;
        let mut bytes = reserve_output(self.size, limit)?;
        bytes.extend_from_slice(prefix);
        bytes.extend_from_slice(addition);
        bytes.extend_from_slice(suffix);
        if let Some((start, end)) = self.existing {
            let len = grown_size(start, end, addition.len())?;
            let header = bytes.get_mut(start..end).ok_or(UnsupportedLayout)?;
            header[4..8].copy_from_slice(&len.to_le_bytes());
        }
        let fields = bytes.get_mut(34..42).ok_or(UnsupportedLayout)?;
        fields[..4].copy_from_slice(&self.count.to_le_bytes());
        fields[4..].copy_from_slice(&self.next.to_le_bytes());
        Ok(RenderedGlob {
            bytes,
            candidate: self.candidate,
            count: self.count,
        })
    }
}

#[cfg(test)]
#[path = "register_c19.rs"]
mod register_c19;

#[path = "declared_glob.rs"]
mod declared;
pub use declared::{
    build_declared_glob_copy, build_glob_edid_edit, build_glob_edid_pair, build_kywd_edid_edit,
    build_misc_edid_edit, build_misc_value_edit, DeclaredGlobCopy, GlobEdidEdit, GlobEdidPair,
    GlobEdidRow, KywdEdidEdit, MiscEdidEdit, MiscValueEdit,
};
