use crate::flst::{entry_data_offset, validate_flst_header, validate_flst_lnam_entries};
use crate::own_form::{active_keys, plan_own_form, OwnFormError, OwnFormPlan};
use ck_format::{
    parse_group_header, parse_record_header, FourCc, GroupHeader, RecordHeader, GROUP_HEADER_SIZE,
    RECORD_HEADER_SIZE,
};
use ck_io::{validate_for_publication, ByteSource, MemorySource};
use ck_keys::{FormNamespaceClass, FreshFormError, KeySession, RawFormContext, StableFormKey};
use ck_masters::{PluginExtension, PluginSlotClass, SourceRevision};
use ck_session::{Plugin, Slot, Target, View};
use ck_store::{
    ContributionKind, FormHandle, FormRegistry, GroupChildItem, PluginIngestState, PluginRecord,
    VersionHandle, VersionRecord,
};
use ck_validate::{Scope, UsageEvidence};
use std::collections::HashSet;

pub const MAX_FLST_SLOTS: usize = 256;
pub const MAX_FLST_IMAGE_BYTES: usize = 16 << 20;
const MAX_FLST_RECORDS: usize = 65536;
const FOURCC_FLST: FourCc = FourCc(*b"FLST");
const FOURCC_LNAM: FourCc = FourCc(*b"LNAM");

#[derive(Debug, PartialEq, Eq)]
pub enum FlstEditError {
    DraftNotClean,
    Reserved,
    SourceMismatch,
    UnsupportedPlugin,
    UnsupportedLayout,
    NotActiveOwnDefinition,
    Binding,
    InvalidIndex { index: usize, max: usize },
    EmptyList,
    DuplicateTarget,
    UnsupportedTarget,
    FormIdCollision,
    Exhausted,
    Budget { required: usize, limit: usize },
    Limit,
    Allocation,
    Verification,
    Session(ck_session::Error),
}

#[derive(Debug)]
pub struct FlstBuild {
    pub key: StableFormKey,
    pub raw_form_id: u32,
    pub published_form_id: u32,
    pub raw_slots: Vec<u32>,
    pub new_group: bool,
    pub bytes: Option<Vec<u8>>,
    pub plan: Option<OwnFormPlan>,
}

struct ActiveLayout<'a> {
    active: &'a PluginRecord,
    source: &'a MemorySource,
    flst_group: Option<(usize, usize)>,
}

struct ExistingFlst<'a> {
    active: &'a PluginRecord,
    source: &'a MemorySource,
    keys: KeySession,
    version: &'a VersionRecord,
    stable_key: &'a StableFormKey,
    slots: &'a [Slot],
    group_start: usize,
    group_end: usize,
    record_start: usize,
    payload_start: usize,
}

fn reserve_output(total: usize, max_bytes: usize) -> Result<Vec<u8>, FlstEditError> {
    use FlstEditError::*;
    if total > MAX_FLST_IMAGE_BYTES {
        return Err(Limit);
    }
    if total > max_bytes {
        return Err(Budget {
            required: total,
            limit: max_bytes,
        });
    }
    let cap = max_bytes.min(MAX_FLST_IMAGE_BYTES);
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|_| Allocation)?;
    if out.capacity() > cap {
        return Err(Limit);
    }
    Ok(out)
}

fn validate_active_layout<'a>(
    view: &'a View,
    sources: &[(&'a MemorySource, SourceRevision)],
) -> Result<ActiveLayout<'a>, FlstEditError> {
    use FlstEditError::*;
    if view
        .forms()
        .iter()
        .any(|f| f.usage != UsageEvidence::NotSupplied)
    {
        return Err(UnsupportedLayout);
    }
    let reg = view.registry();
    let active_idx = reg.active_plugin_idx().ok_or(UnsupportedPlugin)?;
    let active = reg.plugin(active_idx).ok_or(Binding)?;
    if !active.role.is_active
        || active.role.is_effective_master
        || active.role.is_base_master
        || active.role.slot_class != PluginSlotClass::Regular
        || active.key.extension() != PluginExtension::Esp
        || active.header_flags.raw != 0
        || active.file_localized
        || active.ingest_state != PluginIngestState::Completed
        || !active.unkeyed_records.is_empty()
    {
        return Err(UnsupportedPlugin);
    }
    if sources.len() != reg.plugins().len() {
        return Err(Binding);
    }
    for (p, &(source, revision)) in reg.plugins().iter().zip(sources) {
        if validate_for_publication(source).is_err()
            || p.revision != Some(revision)
            || &p.source_identity != source.identity()
        {
            return Err(SourceMismatch);
        }
        if p.ingest_state != PluginIngestState::Completed || !p.unkeyed_records.is_empty() {
            return Err(UnsupportedPlugin);
        }
    }
    let source = sources.get(active.idx.as_usize()).ok_or(Binding)?.0;
    let bytes = source.as_slice();
    if bytes.len() > MAX_FLST_IMAGE_BYTES || active.versions.len() > MAX_FLST_RECORDS {
        return Err(Limit);
    }
    let header = active.tes4.as_ref().ok_or(UnsupportedLayout)?;
    let physical = |span: ck_format::ByteSpan| span.slice(0, bytes).map_err(|_| UnsupportedLayout);
    if active.root_groups != active.all_groups
        || active.hedr.num_records as usize
            != active
                .versions
                .len()
                .checked_add(active.all_groups.len())
                .ok_or(Limit)?
        || header.header_span.offset != 0
        || header.header_span.len != RECORD_HEADER_SIZE
        || header.payload_span.offset != RECORD_HEADER_SIZE
        || header.payload_span.len != u64::from(header.header.data_size)
        || header.header.flags != 0
        || header.header.internal_version != 131
        || header.header.form_id != 0
        || header.hedr != Some(active.hedr)
        || active.hedr.version_bits != 1.0f32.to_bits()
        || parse_record_header(physical(header.header_span)?, 0).map_err(|_| UnsupportedLayout)?
            != header.header
        || bytes.get(24..30) != Some(b"HEDR\x0c\0")
        || bytes.get(30..34) != Some(&active.hedr.version_bits.to_le_bytes())
        || bytes.get(34..38) != Some(&active.hedr.num_records.to_le_bytes())
        || bytes.get(38..42) != Some(&active.hedr.next_form_id.to_le_bytes())
    {
        return Err(UnsupportedLayout);
    }
    let mut offset = header.payload_span.checked_end().ok_or(UnsupportedLayout)?;
    let mut versions = active.versions.iter();
    let mut flst_group = None;
    for &handle in &active.root_groups {
        let g = reg.group(handle).map_err(|_| UnsupportedLayout)?;
        if g.header.group_type_raw != 0
            || g.plugin_idx != active.idx
            || g.parent_group.is_some()
            || g.header_span.offset != offset
            || g.header_span.len != GROUP_HEADER_SIZE
            || parse_group_header(physical(g.header_span)?, offset)
                .map_err(|_| UnsupportedLayout)?
                != g.header
            || g.total_span.offset != offset
            || g.total_span.len != u64::from(g.header.size)
        {
            return Err(UnsupportedLayout);
        }
        let end = g.total_span.checked_end().ok_or(UnsupportedLayout)?;
        offset = offset.checked_add(GROUP_HEADER_SIZE).ok_or(Limit)?;
        for child in &g.children {
            let GroupChildItem::Version(id) = child else {
                return Err(UnsupportedLayout);
            };
            let v = reg.version(*id).map_err(|_| UnsupportedLayout)?;
            if v.record_type().0 != g.header.label
                || versions.next() != Some(id)
                || v.parent_group != Some(handle)
                || v.plugin_idx != active.idx
                || parse_record_header(physical(v.header_span)?, offset)
                    .map_err(|_| UnsupportedLayout)?
                    != v.raw_header
                || v.header_span.offset != offset
                || v.header_span.len != RECORD_HEADER_SIZE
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
        if g.header.label == FOURCC_FLST.0 {
            if flst_group.is_some() {
                return Err(UnsupportedLayout);
            }
            flst_group = Some((
                usize::try_from(g.total_span.offset).map_err(|_| Limit)?,
                usize::try_from(end).map_err(|_| Limit)?,
            ));
        }
    }
    if offset != source.len() || versions.next().is_some() {
        return Err(UnsupportedLayout);
    }
    Ok(ActiveLayout {
        active,
        source,
        flst_group,
    })
}

fn form_row(view: &View, target: FormHandle) -> Option<usize> {
    let reg = view.registry();
    let entry = reg.form(target).ok()?;
    let row = view
        .forms()
        .binary_search_by(|f| {
            reg.form(f.handle)
                .map(|e| e.stable_key.cmp(&entry.stable_key))
                .unwrap_or(std::cmp::Ordering::Less)
        })
        .ok()?;
    view.forms()
        .get(row)
        .is_some_and(|f| f.handle == target)
        .then_some(row)
}

fn encode_target(
    view: &View,
    active: &PluginRecord,
    keys: &KeySession,
    self_form: Option<FormHandle>,
    target: FormHandle,
    record_seq: Option<u64>,
) -> Result<Slot, FlstEditError> {
    use FlstEditError::*;
    let reg = view.registry();
    let row = form_row(view, target).ok_or(Binding)?;
    if self_form == Some(target) {
        return Err(UnsupportedTarget);
    }
    let state = &view.forms()[row];
    let winner = state.winner.active_version().ok_or(UnsupportedTarget)?;
    let version = reg.version(winner).map_err(|_| UnsupportedTarget)?;
    let key = reg.form(target).map_err(|_| Binding)?;
    let owner = reg.plugin(version.namespace_idx).ok_or(UnsupportedTarget)?;
    if matches!(state.scope, Scope::Blocked | Scope::Inactive)
        || key.versions.as_slice() != [winner]
        || version.contribution_kind != ContributionKind::InitialOwnDefinition
        || version.plugin_idx != owner.idx
        || key.defining_plugin_idx != Some(owner.idx)
        || version.target_class != FormNamespaceClass::Regular
        || owner.role.slot_class != PluginSlotClass::Regular
        || key.stable_key.namespace() != &owner.key
        || version.raw_flags().is_deleted()
    {
        return Err(UnsupportedTarget);
    }
    let context =
        RawFormContext::field_reference(Some(FOURCC_FLST), Some(FOURCC_LNAM), record_seq, None);
    let raw = keys
        .encode_raw(&active.key, &key.stable_key, context)
        .map_err(|_| UnsupportedTarget)?
        .raw();
    if raw >> 24 >= 0xfe || raw & 0x00ff_ffff == 0 {
        return Err(UnsupportedTarget);
    }
    Ok(Slot {
        raw,
        target: Target::Physical(winner),
    })
}

fn validate_existing_flst<'a>(
    view: &'a View,
    sources: &[(&'a MemorySource, SourceRevision)],
    form: FormHandle,
) -> Result<ExistingFlst<'a>, FlstEditError> {
    use FlstEditError::*;
    let layout = validate_active_layout(view, sources)?;
    let reg = view.registry();
    let row = form_row(view, form).ok_or(Binding)?;
    let (_, version) =
        validate_flst_header(view, layout.active.idx, row, form, false).map_err(|e| match e {
            crate::Error::UnknownForm => Binding,
            crate::Error::NotActiveOwnDefinition => NotActiveOwnDefinition,
            _ => UnsupportedLayout,
        })?;
    let Some((group_start, group_end)) = layout.flst_group else {
        return Err(UnsupportedLayout);
    };
    let group_handle = version.parent_group.ok_or(UnsupportedLayout)?;
    let group = reg.group(group_handle).map_err(|_| UnsupportedLayout)?;
    if group.parent_group.is_some()
        || group.header.group_type_raw != 0
        || group.header.label != FOURCC_FLST.0
        || group.total_span.offset != group_start as u64
        || group.total_span.checked_end() != Some(group_end as u64)
        || version.raw_header.internal_version != 131
        || version.record_type() != FOURCC_FLST
    {
        return Err(UnsupportedLayout);
    }
    let slots = view.slots_at(row).ok_or(UnsupportedLayout)?;
    if slots.is_empty() {
        return Err(EmptyList);
    }
    if slots.len() > MAX_FLST_SLOTS {
        return Err(Limit);
    }
    let entries = validate_flst_lnam_entries(version, slots).map_err(|_| UnsupportedLayout)?;
    let record_start = usize::try_from(version.header_span.offset).map_err(|_| Limit)?;
    let payload_start = usize::try_from(version.payload_span.offset).map_err(|_| Limit)?;
    let payload_end =
        usize::try_from(version.payload_span.checked_end().ok_or(Limit)?).map_err(|_| Limit)?;
    let body = layout
        .source
        .as_slice()
        .get(payload_start..payload_end)
        .ok_or(UnsupportedLayout)?;
    if slots.len().checked_mul(10) != Some(body.len()) {
        return Err(UnsupportedLayout);
    }
    let keys = active_keys(reg, layout.active).map_err(|_| Binding)?;
    let mut seen_raw = HashSet::new();
    let mut seen_target: HashSet<VersionHandle> = HashSet::new();
    seen_raw.try_reserve(slots.len()).map_err(|_| Allocation)?;
    seen_target
        .try_reserve(slots.len())
        .map_err(|_| Allocation)?;
    for (i, ((slot, entry), chunk)) in slots
        .iter()
        .zip(entries)
        .zip(body.chunks_exact(10))
        .enumerate()
    {
        if entry_data_offset(entry) != version.payload_span.offset + 10 * i as u64 + 6
            || chunk[..6] != *b"LNAM\x04\0"
            || chunk[6..] != slot.raw.to_le_bytes()
        {
            return Err(UnsupportedLayout);
        }
        let Some(phys) = slot.target.physical() else {
            return Err(UnsupportedLayout);
        };
        let target_version = reg.version(phys).map_err(|_| UnsupportedLayout)?;
        let encoded = encode_target(
            view,
            layout.active,
            &keys,
            Some(form),
            target_version.form_handle,
            Some(version.record_seq),
        )
        .map_err(|e| match e {
            UnsupportedTarget => UnsupportedTarget,
            _ => UnsupportedLayout,
        })?;
        if encoded != *slot || !seen_raw.insert(slot.raw) || !seen_target.insert(phys) {
            return Err(UnsupportedLayout);
        }
    }
    let stable_key = &reg.form(form).map_err(|_| Binding)?.stable_key;
    Ok(ExistingFlst {
        active: layout.active,
        source: layout.source,
        keys,
        version,
        stable_key,
        slots,
        group_start,
        group_end,
        record_start,
        payload_start,
    })
}

fn published_id(active: &PluginRecord, stable_key: &StableFormKey) -> u32 {
    u32::from(active.slot.slot_index()) << 24 | stable_key.local().raw()
}

fn map_own_error(err: OwnFormError) -> FlstEditError {
    match err {
        OwnFormError::UnsupportedPlugin => FlstEditError::UnsupportedPlugin,
        OwnFormError::SourceMismatch => FlstEditError::SourceMismatch,
        OwnFormError::IncompleteOccupancy => FlstEditError::UnsupportedLayout,
        OwnFormError::Allocation => FlstEditError::Allocation,
        OwnFormError::Proposal(FreshFormError::Exhausted) => FlstEditError::Exhausted,
        OwnFormError::Reserved => FlstEditError::Reserved,
        OwnFormError::StaleRevision | OwnFormError::Binding | OwnFormError::Proposal(_) => {
            FlstEditError::Binding
        }
    }
}

fn build_session_inputs<'a>(
    reg: &'a FormRegistry,
    sources: &[(&'a MemorySource, SourceRevision)],
) -> Result<Vec<Plugin<'a>>, FlstEditError> {
    let mut inputs = Vec::new();
    inputs
        .try_reserve_exact(sources.len())
        .map_err(|_| FlstEditError::Allocation)?;
    for (p, &(source, revision)) in reg.plugins().iter().zip(sources) {
        inputs.push(Plugin {
            name: p.key.raw_name().as_bytes(),
            revision: Some(revision),
            active: p.role.is_active,
            source,
        });
    }
    Ok(inputs)
}

pub fn build_flst_create(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    targets: &[FormHandle],
    max_bytes: usize,
) -> Result<FlstBuild, FlstEditError> {
    use FlstEditError::*;
    let layout = validate_active_layout(view, sources)?;
    let reg = view.registry();
    if layout.active.versions.len() >= MAX_FLST_RECORDS {
        return Err(Limit);
    }
    let inputs = build_session_inputs(reg, sources)?;
    let plan = plan_own_form(view, &inputs).map_err(map_own_error)?;
    if plan.key.local().raw() != plan.cursor {
        return Err(FormIdCollision);
    }
    if plan.cursor >= 0x00ff_ffff {
        return Err(Exhausted);
    }
    if targets.is_empty() {
        return Err(EmptyList);
    }
    if targets.len() > MAX_FLST_SLOTS {
        return Err(Limit);
    }
    let keys = active_keys(reg, layout.active).map_err(|_| Binding)?;
    let mut raw_slots = Vec::new();
    raw_slots
        .try_reserve_exact(targets.len())
        .map_err(|_| Allocation)?;
    let mut seen_raw = HashSet::new();
    let mut seen_target: HashSet<VersionHandle> = HashSet::new();
    seen_raw
        .try_reserve(targets.len())
        .map_err(|_| Allocation)?;
    seen_target
        .try_reserve(targets.len())
        .map_err(|_| Allocation)?;
    for &target in targets {
        let slot = encode_target(view, layout.active, &keys, None, target, None)?;
        let Some(phys) = slot.target.physical() else {
            return Err(UnsupportedTarget);
        };
        if !seen_raw.insert(slot.raw) || !seen_target.insert(phys) {
            return Err(DuplicateTarget);
        }
        raw_slots.push(slot.raw);
    }
    let payload_len = raw_slots.len().checked_mul(10).ok_or(Limit)?;
    let data_size = u32::try_from(payload_len).map_err(|_| Limit)?;
    let record_len = (RECORD_HEADER_SIZE as usize)
        .checked_add(payload_len)
        .ok_or(Limit)?;
    let new_group = layout.flst_group.is_none();
    let addition = if new_group {
        (GROUP_HEADER_SIZE as usize)
            .checked_add(record_len)
            .ok_or(Limit)?
    } else {
        record_len
    };
    let base = layout.source.as_slice();
    let total = base.len().checked_add(addition).ok_or(Limit)?;
    let count = layout
        .active
        .hedr
        .num_records
        .checked_add(if new_group { 2 } else { 1 })
        .ok_or(Limit)?;
    let next = plan.cursor.checked_add(1).ok_or(Exhausted)?;
    let grown_group = if let Some((g_start, g_end)) = layout.flst_group {
        let old = g_end
            .checked_sub(g_start)
            .filter(|&n| n >= GROUP_HEADER_SIZE as usize)
            .ok_or(UnsupportedLayout)?;
        Some((
            g_start,
            g_end,
            u32::try_from(old.checked_add(record_len).ok_or(Limit)?).map_err(|_| Limit)?,
        ))
    } else {
        None
    };
    let new_group_size = u32::try_from(addition).map_err(|_| Limit)?;
    let mut out = reserve_output(total, max_bytes)?;
    let write_record = |buf: &mut Vec<u8>| {
        RecordHeader {
            record_type: FOURCC_FLST,
            data_size,
            flags: 0,
            form_id: plan.raw_form_id,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        }
        .write_to(buf);
        for &raw in &raw_slots {
            buf.extend_from_slice(b"LNAM\x04\0");
            buf.extend_from_slice(&raw.to_le_bytes());
        }
    };
    if let Some((g_start, g_end, new_size)) = grown_group {
        let (prefix, suffix) = base.split_at_checked(g_end).ok_or(UnsupportedLayout)?;
        out.extend_from_slice(prefix);
        write_record(&mut out);
        out.extend_from_slice(suffix);
        out[g_start + 4..g_start + 8].copy_from_slice(&new_size.to_le_bytes());
    } else {
        out.extend_from_slice(base);
        GroupHeader {
            size: new_group_size,
            label: FOURCC_FLST.0,
            group_type_raw: 0,
            tail: [0; 8],
        }
        .write_to(&mut out);
        write_record(&mut out);
    }
    out[34..38].copy_from_slice(&count.to_le_bytes());
    out[38..42].copy_from_slice(&next.to_le_bytes());
    let key = plan.key.clone();
    let raw_form_id = plan.raw_form_id;
    let published_form_id = plan.published_form_id;
    Ok(FlstBuild {
        key,
        raw_form_id,
        published_form_id,
        raw_slots,
        new_group,
        bytes: Some(out),
        plan: Some(plan),
    })
}

pub fn build_flst_insert(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    form: FormHandle,
    index: usize,
    target: FormHandle,
    max_bytes: usize,
) -> Result<FlstBuild, FlstEditError> {
    use FlstEditError::*;
    let flst = validate_existing_flst(view, sources, form)?;
    if index > flst.slots.len() {
        return Err(InvalidIndex {
            index,
            max: flst.slots.len(),
        });
    }
    if flst.slots.len() >= MAX_FLST_SLOTS {
        return Err(Limit);
    }
    let slot = encode_target(
        view,
        flst.active,
        &flst.keys,
        Some(form),
        target,
        Some(flst.version.record_seq),
    )?;
    if flst
        .slots
        .iter()
        .any(|s| s.raw == slot.raw || s.target == slot.target)
    {
        return Err(DuplicateTarget);
    }
    let new_data_size = flst
        .version
        .raw_header
        .data_size
        .checked_add(10)
        .ok_or(Limit)?;
    let new_group_size = u32::try_from(
        flst.group_end
            .checked_sub(flst.group_start)
            .ok_or(UnsupportedLayout)?
            .checked_add(10)
            .ok_or(Limit)?,
    )
    .map_err(|_| Limit)?;
    let base = flst.source.as_slice();
    let total = base.len().checked_add(10).ok_or(Limit)?;
    let splice_at = flst
        .payload_start
        .checked_add(index.checked_mul(10).ok_or(Limit)?)
        .ok_or(Limit)?;
    let (prefix, suffix) = base.split_at_checked(splice_at).ok_or(UnsupportedLayout)?;
    let mut raw_slots = Vec::new();
    raw_slots
        .try_reserve_exact(flst.slots.len() + 1)
        .map_err(|_| Allocation)?;
    raw_slots.extend(flst.slots[..index].iter().map(|s| s.raw));
    raw_slots.push(slot.raw);
    raw_slots.extend(flst.slots[index..].iter().map(|s| s.raw));
    let mut out = reserve_output(total, max_bytes)?;
    out.extend_from_slice(prefix);
    out.extend_from_slice(b"LNAM\x04\0");
    out.extend_from_slice(&slot.raw.to_le_bytes());
    out.extend_from_slice(suffix);
    out[flst.record_start + 4..flst.record_start + 8].copy_from_slice(&new_data_size.to_le_bytes());
    out[flst.group_start + 4..flst.group_start + 8].copy_from_slice(&new_group_size.to_le_bytes());
    Ok(FlstBuild {
        key: flst.stable_key.clone(),
        raw_form_id: flst.version.raw_form_id(),
        published_form_id: published_id(flst.active, flst.stable_key),
        raw_slots,
        new_group: false,
        bytes: Some(out),
        plan: None,
    })
}

pub fn build_flst_remove(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    form: FormHandle,
    index: usize,
    max_bytes: usize,
) -> Result<FlstBuild, FlstEditError> {
    use FlstEditError::*;
    let flst = validate_existing_flst(view, sources, form)?;
    if index >= flst.slots.len() {
        return Err(InvalidIndex {
            index,
            max: flst.slots.len() - 1,
        });
    }
    if flst.slots.len() <= 1 {
        return Err(EmptyList);
    }
    let new_data_size = flst
        .version
        .raw_header
        .data_size
        .checked_sub(10)
        .ok_or(UnsupportedLayout)?;
    let new_group_size = u32::try_from(
        flst.group_end
            .checked_sub(flst.group_start)
            .and_then(|n| n.checked_sub(10))
            .ok_or(UnsupportedLayout)?,
    )
    .map_err(|_| Limit)?;
    let base = flst.source.as_slice();
    let total = base.len().checked_sub(10).ok_or(UnsupportedLayout)?;
    let remove_at = flst
        .payload_start
        .checked_add(index.checked_mul(10).ok_or(Limit)?)
        .ok_or(Limit)?;
    let after = remove_at.checked_add(10).ok_or(Limit)?;
    let prefix = base.get(..remove_at).ok_or(UnsupportedLayout)?;
    let suffix = base.get(after..).ok_or(UnsupportedLayout)?;
    let mut raw_slots = Vec::new();
    raw_slots
        .try_reserve_exact(flst.slots.len() - 1)
        .map_err(|_| Allocation)?;
    raw_slots.extend(flst.slots[..index].iter().map(|s| s.raw));
    raw_slots.extend(flst.slots[index + 1..].iter().map(|s| s.raw));
    let mut out = reserve_output(total, max_bytes)?;
    out.extend_from_slice(prefix);
    out.extend_from_slice(suffix);
    out[flst.record_start + 4..flst.record_start + 8].copy_from_slice(&new_data_size.to_le_bytes());
    out[flst.group_start + 4..flst.group_start + 8].copy_from_slice(&new_group_size.to_le_bytes());
    Ok(FlstBuild {
        key: flst.stable_key.clone(),
        raw_form_id: flst.version.raw_form_id(),
        published_form_id: published_id(flst.active, flst.stable_key),
        raw_slots,
        new_group: false,
        bytes: Some(out),
        plan: None,
    })
}

pub fn build_flst_set(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    form: FormHandle,
    index: usize,
    target: FormHandle,
    max_bytes: usize,
) -> Result<FlstBuild, FlstEditError> {
    use FlstEditError::*;
    let flst = validate_existing_flst(view, sources, form)?;
    if index >= flst.slots.len() {
        return Err(InvalidIndex {
            index,
            max: flst.slots.len() - 1,
        });
    }
    let slot = encode_target(
        view,
        flst.active,
        &flst.keys,
        Some(form),
        target,
        Some(flst.version.record_seq),
    )?;
    let mut raw_slots = Vec::new();
    raw_slots
        .try_reserve_exact(flst.slots.len())
        .map_err(|_| Allocation)?;
    raw_slots.extend(flst.slots.iter().map(|s| s.raw));
    if flst.slots[index] == slot {
        return Ok(FlstBuild {
            key: flst.stable_key.clone(),
            raw_form_id: flst.version.raw_form_id(),
            published_form_id: published_id(flst.active, flst.stable_key),
            raw_slots,
            new_group: false,
            bytes: None,
            plan: None,
        });
    }
    if flst
        .slots
        .iter()
        .enumerate()
        .any(|(i, s)| i != index && (s.raw == slot.raw || s.target == slot.target))
    {
        return Err(DuplicateTarget);
    }
    let base = flst.source.as_slice();
    let patch_at = flst
        .payload_start
        .checked_add(index.checked_mul(10).ok_or(Limit)?)
        .and_then(|n| n.checked_add(6))
        .ok_or(Limit)?;
    if patch_at.checked_add(4).is_none_or(|end| end > base.len()) {
        return Err(UnsupportedLayout);
    }
    raw_slots[index] = slot.raw;
    let mut out = reserve_output(base.len(), max_bytes)?;
    out.extend_from_slice(base);
    out[patch_at..patch_at + 4].copy_from_slice(&slot.raw.to_le_bytes());
    Ok(FlstBuild {
        key: flst.stable_key.clone(),
        raw_form_id: flst.version.raw_form_id(),
        published_form_id: published_id(flst.active, flst.stable_key),
        raw_slots,
        new_group: false,
        bytes: Some(out),
        plan: None,
    })
}
