use super::*;
use crate::{plan_own_form, OwnFormPlan};
use ck_fields::{
    build_single_glob_esp, inspect_typed_record_from_memory_source, SingleGlobEspError,
    TypedInspectLimits, TypedRecordKind,
};
use ck_session::{Plugin, View};
use ck_store::{ContributionKind, FormHandle, VersionHandle};

#[path = "misc_value.rs"]
mod misc_value;
use misc_value::Replacement;
pub use misc_value::{build_misc_value_edit, MiscValueEdit};

const LIMIT: usize = 1024;

pub struct DeclaredGlobCopy {
    pub bytes: Vec<u8>,
    pub group: GlobGroupCandidate,
    pub raw: u32,
    pub published: u32,
    pub bits: u32,
    pub plan: OwnFormPlan,
}

struct Definition {
    form: FormHandle,
    name: String,
    bits: u32,
}

fn group(dest: &str, name: &str, bits: u32, raw: u32) -> Result<Vec<u8>, CreateGlobError> {
    let image =
        build_single_glob_esp(dest, name, f32::from_bits(bits), 362).map_err(|e| match e {
            SingleGlobEspError::Group(c) => Candidate(c),
            _ => UnsupportedLayout,
        })?;
    let mut bytes = image.bytes;
    bytes.drain(..42);
    bytes[36..40].copy_from_slice(&raw.to_le_bytes());
    Ok(bytes)
}

fn definition(
    reg: &FormRegistry,
    source: &MemorySource,
    id: VersionHandle,
    dest: &str,
) -> Result<Definition, CreateGlobError> {
    let v = reg.version(id).map_err(|_| UnsupportedLayout)?;
    if v.record_type() != FOURCC_GLOB
        || v.raw_flags().raw() != 0
        || v.raw_header.internal_version != 131
        || v.is_compressed
    {
        return Err(UnsupportedLayout);
    }
    let parent = reg
        .group(v.parent_group.ok_or(UnsupportedLayout)?)
        .map_err(|_| UnsupportedLayout)?;
    let info = inspect_typed_record_from_memory_source(
        source,
        v.record_seq,
        Some(parent.group_id),
        1,
        v.header_span,
        v.payload_span,
        v.raw_header,
        TypedInspectLimits {
            max_subrecords: 2,
            ..Default::default()
        },
    )
    .map_err(|_| UnsupportedLayout)?;
    let TypedRecordKind::GlobV131(fields) = info.fields else {
        return Err(UnsupportedLayout);
    };
    let edid = fields.edid.ok_or(UnsupportedLayout)?;
    let name = std::str::from_utf8(
        edid.raw_bytes()
            .strip_suffix(&[0])
            .ok_or(UnsupportedLayout)?,
    )
    .map_err(|_| UnsupportedLayout)?;
    let bits = fields.fltv.ok_or(UnsupportedLayout)?.raw_bits();
    let expected = group(dest, name, bits, v.raw_form_id())?;
    let start = usize::try_from(v.header_span.offset).map_err(|_| Limit)?;
    let end = usize::try_from(v.payload_span.checked_end().ok_or(Limit)?).map_err(|_| Limit)?;
    if source.as_slice().get(start..end) != Some(&expected[GROUP_HEADER..]) {
        return Err(UnsupportedLayout);
    }
    Ok(Definition {
        form: v.form_handle,
        name: name.to_owned(),
        bits,
    })
}

fn parent(
    reg: &FormRegistry,
    p: &PluginRecord,
    source: &MemorySource,
    dest: &str,
    growing: bool,
) -> Result<Option<Definition>, CreateGlobError> {
    let bytes = source.as_slice();
    let h = p.tes4.as_ref().ok_or(UnsupportedLayout)?;
    if p.key.extension() != PluginExtension::Esm
        || p.role.slot_class != PluginSlotClass::Regular
        || !p.role.is_effective_master
        || p.role.is_active
        || p.file_localized
        || p.header_flags.raw != 1
        || h.header.internal_version != 131
        || h.header.form_id != 0
        || ![0.95f32.to_bits(), 1f32.to_bits()].contains(&p.hedr.version_bits)
    {
        return Err(UnsupportedPlugin);
    }
    if h.header.data_size != 18 || bytes.get(24..30) != Some(b"HEDR\x0c\0") {
        return Err(UnsupportedLayout);
    }
    if p.versions.is_empty() && bytes.len() == 42 && p.hedr.num_records == 0 {
        return Ok(None);
    }
    let [id] = p.versions.as_slice() else {
        return Err(UnsupportedLayout);
    };
    let v = reg.version(*id).map_err(|_| UnsupportedLayout)?;
    let f = reg.form(v.form_handle).map_err(|_| UnsupportedLayout)?;
    if v.contribution_kind != ContributionKind::InitialOwnDefinition
        || f.versions.as_slice().first() != Some(id)
        || f.defining_plugin_idx != Some(p.idx)
        || f.stable_key.namespace() != &p.key
        || v.raw_form_id() != f.stable_key.local().raw()
        || !(0x800..=0xffffff).contains(&v.raw_form_id())
        || !(108..=362).contains(&bytes.len())
    {
        return Err(UnsupportedLayout);
    }
    if (growing || p.hedr.num_records != 1)
        && insertion(source, reg, p, Scope::OwnOnly)? != Some((42, bytes.len()))
    {
        return Err(UnsupportedLayout);
    }
    let def = definition(reg, source, *id, dest)?;
    if bytes[42..] != group(dest, &def.name, def.bits, v.raw_form_id())? {
        return Err(UnsupportedLayout);
    }
    Ok(Some(def))
}

fn unique(defs: &[Definition], name: &str) -> Result<(), CreateGlobError> {
    if defs.iter().any(|d| d.name.eq_ignore_ascii_case(name)) {
        Err(EditorIdCollision)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Family {
    Glob,
    Kywd,
    Misc,
}

fn verify_misc_tes4(
    active: &PluginRecord,
    base: &[u8],
    group_start: usize,
) -> Result<(), CreateGlobError> {
    let header = active.tes4.as_ref().ok_or(UnsupportedLayout)?;
    if header.header.record_type != ck_fields::FOURCC_TES4
        || header.header.flags != 0
        || header.header.internal_version != 131
        || header.header.form_id != 0
        || header.hedr != Some(active.hedr)
        || active.hedr.version_bits != 1f32.to_bits()
    {
        return Err(UnsupportedLayout);
    }
    let tes4_end =
        usize::try_from(header.payload_span.checked_end().ok_or(Limit)?).map_err(|_| Limit)?;
    if tes4_end != group_start
        || base.get(24..30) != Some(b"HEDR\x0c\0")
        || base.get(30..34) != Some(&active.hedr.version_bits.to_le_bytes())
        || base.get(34..38) != Some(&active.hedr.num_records.to_le_bytes())
        || base.get(38..42) != Some(&active.hedr.next_form_id.to_le_bytes())
    {
        return Err(UnsupportedLayout);
    }
    let body = base
        .get(ck_format::RECORD_HEADER_SIZE as usize..tes4_end)
        .ok_or(UnsupportedLayout)?;
    let mut fields = ck_format::SubrecordIter::new(body, ck_format::RECORD_HEADER_SIZE);
    let hedr = fields
        .next()
        .ok_or(UnsupportedLayout)?
        .map_err(|_| UnsupportedLayout)?;
    let cnam = fields
        .next()
        .ok_or(UnsupportedLayout)?
        .map_err(|_| UnsupportedLayout)?;
    let intv = fields
        .next()
        .ok_or(UnsupportedLayout)?
        .map_err(|_| UnsupportedLayout)?;
    if fields.next().is_some()
        || hedr.tag != ck_fields::FOURCC_HEDR
        || !matches!(hedr.size_kind, ck_format::SubrecordSizeKind::Short(12))
        || cnam.tag != ck_fields::FOURCC_CNAM
        || !matches!(cnam.size_kind, ck_format::SubrecordSizeKind::Short(n) if n >= 2)
        || intv.tag != ck_format::FourCc(*b"INTV")
        || !matches!(intv.size_kind, ck_format::SubrecordSizeKind::Short(4))
    {
        return Err(UnsupportedLayout);
    }
    let cnam_bytes = cnam
        .data_span
        .slice(0, base)
        .map_err(|_| UnsupportedLayout)?;
    let Some((&0, text)) = cnam_bytes.split_last() else {
        return Err(UnsupportedLayout);
    };
    if text.is_empty() || text.contains(&0) {
        return Err(UnsupportedLayout);
    }
    Ok(())
}

fn active_layout(
    reg: &FormRegistry,
    active: &PluginRecord,
    source: &MemorySource,
    masters: &[Master<'_>],
    defs: &mut Vec<Definition>,
    family: Family,
) -> Result<Option<(usize, usize)>, CreateGlobError> {
    let dest = active.key.raw_name();
    let base = source.as_slice();
    let existing = if matches!(family, Family::Kywd | Family::Misc) {
        if !masters.is_empty() || active.root_groups.len() != 1 {
            return Err(UnsupportedLayout);
        }
        insertion(source, reg, active, Scope::OwnOnly)?;
        let group = reg
            .group(active.root_groups[0])
            .map_err(|_| UnsupportedLayout)?;
        let expected_label = if family == Family::Kywd {
            *b"KYWD"
        } else {
            *b"MISC"
        };
        if group.header.label != expected_label {
            return Err(UnsupportedLayout);
        }
        Some((
            usize::try_from(group.total_span.offset).map_err(|_| Limit)?,
            base.len(),
        ))
    } else {
        insertion(source, reg, active, Scope::DeclaredChild)?
    };
    let mut header = if family == Family::Misc {
        Vec::new()
    } else {
        let mut h = EmptyEsp {
            destination: dest,
            internal_version: 131,
            version_bits: 1f32.to_bits(),
            next_form_id: 0x800,
            masters,
        }
        .serialize(LIMIT)
        .map_err(|_| UnsupportedLayout)?;
        h[22..24].copy_from_slice(base.get(22..24).ok_or(UnsupportedLayout)?);
        h
    };
    let mut cursor = 0x800u32;
    if active.versions.is_empty() {
        if family == Family::Misc || base != header {
            return Err(UnsupportedLayout);
        }
        return Ok(None);
    }
    if family == Family::Misc {
        let Some((group_start, end)) = existing else {
            return Err(UnsupportedLayout);
        };
        if end != base.len() || active.root_groups.len() != 1 {
            return Err(UnsupportedLayout);
        }
        verify_misc_tes4(active, base, group_start)?;
    } else if existing != Some((header.len(), base.len()))
        || active.root_groups.len() != 1
        || base.get(header.len() + 12..header.len() + 24) != Some(&[0; 12])
    {
        return Err(UnsupportedLayout);
    }
    for &id in &active.versions {
        let v = reg.version(id).map_err(|_| UnsupportedLayout)?;
        let f = reg.form(v.form_handle).map_err(|_| UnsupportedLayout)?;
        let ns = reg.plugin(f.namespace_idx).ok_or(Binding)?;
        let d = match family {
            Family::Glob => definition(reg, source, id, dest)?,
            Family::Kywd | Family::Misc => {
                if v.is_compressed {
                    return Err(Edid(ck_fields::GlobEdidError::UnsupportedHeader));
                }
                let start = usize::try_from(v.header_span.offset).map_err(|_| Limit)?;
                let end = usize::try_from(v.payload_span.checked_end().ok_or(Limit)?)
                    .map_err(|_| Limit)?;
                let record = base.get(start..end).ok_or(UnsupportedLayout)?;
                let name = if family == Family::Kywd {
                    ck_fields::kywd_v131_edid(record).map_err(Edid)?
                } else {
                    ck_fields::misc_v131_edid(record).map_err(Edid)?
                };
                Definition {
                    form: v.form_handle,
                    name: name.to_owned(),
                    bits: 0,
                }
            }
        };
        if f.stable_key.namespace() != &ns.key
            || f.defining_plugin_idx != Some(ns.idx)
            || v.namespace_idx != ns.idx
            || f.versions.as_slice().last() != Some(&id)
        {
            return Err(Binding);
        }
        let local = f.stable_key.local().raw();
        let ordinal = if ns.idx == active.idx {
            if f.versions.as_slice() != [id]
                || v.contribution_kind != ContributionKind::InitialOwnDefinition
                || local != cursor
            {
                return Err(UnsupportedLayout);
            }
            cursor = cursor.checked_add(1).ok_or(Limit)?;
            unique(defs, &d.name)?;
            defs.push(d);
            masters.len()
        } else {
            let original = defs.iter().find(|p| p.form == d.form).ok_or(Binding)?;
            if f.versions.len() != 2
                || v.contribution_kind != ContributionKind::OverrideOfOwnDefinition
                || original.name != d.name
                || original.bits != d.bits
            {
                return Err(UnsupportedLayout);
            }
            masters
                .iter()
                .position(|m| m.name == ns.key.raw_name())
                .ok_or(Binding)?
        };
        if v.raw_form_id() != ((ordinal as u32) << 24 | local) {
            return Err(Binding);
        }
    }
    if family == Family::Misc {
        if active.hedr.next_form_id != cursor {
            return Err(UnsupportedLayout);
        }
    } else {
        header[34..38].copy_from_slice(&active.hedr.num_records.to_le_bytes());
        header[38..42].copy_from_slice(&cursor.to_le_bytes());
        if !base.starts_with(&header) {
            return Err(UnsupportedLayout);
        }
    }
    Ok(existing)
}

pub fn build_declared_glob_copy(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    from: FormHandle,
    rename: Option<&str>,
) -> Result<DeclaredGlobCopy, CreateGlobError> {
    let reg = view.registry();
    let (active, parents) = reg.plugins().split_last().ok_or(UnsupportedPlugin)?;
    if sources.len() != reg.plugins().len() || !active.role.is_active {
        return Err(Binding);
    }
    if sources.len() > 4 || sources.iter().any(|(s, _)| s.len() > LIMIT as u64) {
        return Err(Limit);
    }
    let inputs: Vec<_> = reg
        .plugins()
        .iter()
        .zip(sources)
        .map(|(p, &(source, revision))| Plugin {
            name: p.key.raw_name().as_bytes(),
            revision: Some(revision),
            active: p.role.is_active,
            source,
        })
        .collect();
    let plan = plan_own_form(view, &inputs).map_err(|_| Binding)?;
    let resolved = crate::own_form::resolved_masters(reg, active).map_err(|_| Binding)?;
    if !(1..=2).contains(&resolved.len())
        || resolved
            .windows(2)
            .any(|w| w[0].target_plan_index >= w[1].target_plan_index)
    {
        return Err(Binding);
    }
    let masters: Vec<_> = resolved
        .iter()
        .map(|m| Master {
            name: m.target_key.raw_name(),
            data: 0,
        })
        .collect();
    let f = reg.form(from).map_err(|_| Binding)?;
    let owner = reg.plugin(f.namespace_idx).ok_or(Binding)?;
    let ordinal = masters
        .iter()
        .position(|m| m.name == owner.key.raw_name())
        .ok_or(Binding)?;
    let dest = active.key.raw_name();
    let mut defs = Vec::new();
    defs.try_reserve_exact(parents.len() + active.versions.len())
        .map_err(|_| Allocation)?;
    for (p, &(source, _)) in parents.iter().zip(sources) {
        if let Some(def) = parent(reg, p, source, dest, !active.versions.is_empty())? {
            unique(&defs, &def.name)?;
            defs.push(def);
        }
    }
    let source = sources.last().ok_or(Binding)?.0;
    let existing = active_layout(reg, active, source, &masters, &mut defs, Family::Glob)?;
    let def = defs
        .iter()
        .find(|d| d.form == from)
        .ok_or(UnsupportedLayout)?;
    if f.versions.len() != 1 || plan.key.local().raw() != plan.cursor {
        return Err(UnsupportedLayout);
    }
    let local = f.stable_key.local().raw();
    let (raw, published, key, next) = if let Some(name) = rename {
        unique(&defs, name)?;
        (
            plan.raw_form_id,
            plan.published_form_id,
            plan.key.clone(),
            plan.cursor.checked_add(1).ok_or(Limit)?,
        )
    } else {
        (
            (ordinal as u32) << 24 | local,
            u32::from(owner.slot.slot_index()) << 24 | local,
            f.stable_key.clone(),
            plan.cursor,
        )
    };
    let bytes = group(dest, rename.unwrap_or(&def.name), def.bits, raw)?;
    let addition = bytes
        .len()
        .checked_sub(if existing.is_some() { GROUP_HEADER } else { 0 })
        .ok_or(Limit)?;
    let rendered = GlobEnvelope {
        source,
        candidate: GlobGroupCandidate { key, bytes },
        existing,
        count: updated_count(active.hedr.num_records, existing.is_some())?,
        next,
        size: output_size(source.as_slice().len(), addition)?,
    }
    .render(LIMIT)?;
    Ok(DeclaredGlobCopy {
        bytes: rendered.bytes,
        group: rendered.candidate,
        raw,
        published,
        bits: def.bits,
        plan,
    })
}

#[derive(Debug)]
pub struct GlobEdidEdit {
    pub bytes: Option<Vec<u8>>,
    pub raw: u32,
    pub published: u32,
    pub bits: u32,
}

#[derive(Debug)]
pub struct KywdEdidEdit {
    pub bytes: Option<Vec<u8>>,
    pub raw: u32,
    pub published: u32,
}

#[derive(Debug)]
pub struct MiscEdidEdit {
    pub bytes: Option<Vec<u8>>,
    pub raw: u32,
    pub published: u32,
}

pub fn build_misc_edid_edit(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    target: FormHandle,
    replacement: &str,
    max_bytes: usize,
) -> Result<MiscEdidEdit, CreateGlobError> {
    let (bytes, [row]) = edit_records(
        view,
        sources,
        [(target, Replacement::Edid(replacement))],
        max_bytes,
        Family::Misc,
    )?;
    Ok(MiscEdidEdit {
        bytes,
        raw: row.raw,
        published: row.published,
    })
}

pub fn build_kywd_edid_edit(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    target: FormHandle,
    replacement: &str,
    max_bytes: usize,
) -> Result<KywdEdidEdit, CreateGlobError> {
    let (bytes, [row]) = edit_records(
        view,
        sources,
        [(target, Replacement::Edid(replacement))],
        max_bytes,
        Family::Kywd,
    )?;
    Ok(KywdEdidEdit {
        bytes,
        raw: row.raw,
        published: row.published,
    })
}

pub fn build_glob_edid_edit(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    target: FormHandle,
    replacement: &str,
    max_bytes: usize,
) -> Result<GlobEdidEdit, CreateGlobError> {
    let (bytes, [row]) = edit_records(
        view,
        sources,
        [(target, Replacement::Edid(replacement))],
        max_bytes,
        Family::Glob,
    )?;
    Ok(GlobEdidEdit {
        bytes,
        raw: row.raw,
        published: row.published,
        bits: row.bits,
    })
}

#[derive(Clone, Copy)]
pub struct GlobEdidRow {
    pub raw: u32,
    pub published: u32,
    pub bits: u32,
    pub changed: bool,
}

pub struct GlobEdidPair {
    pub bytes: Option<Vec<u8>>,
    pub rows: [GlobEdidRow; 2],
}

pub fn build_glob_edid_pair(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    requests: [(FormHandle, &str); 2],
    max_bytes: usize,
) -> Result<GlobEdidPair, CreateGlobError> {
    let [(a, x), (b, y)] = requests;
    let reg = view.registry();
    if reg.form(a).map_err(|_| Binding)?.stable_key == reg.form(b).map_err(|_| Binding)?.stable_key
    {
        return Err(Binding);
    }
    if x.len() <= ck_fields::MAX_GLOB_EDID_LEN && x.eq_ignore_ascii_case(y) {
        return Err(EditorIdCollision);
    }
    let (bytes, rows) = edit_records(
        view,
        sources,
        requests.map(|(h, name)| (h, Replacement::Edid(name))),
        max_bytes,
        Family::Glob,
    )?;
    Ok(GlobEdidPair { bytes, rows })
}

struct Patch {
    start: usize,
    after: usize,
    bytes: Vec<u8>,
    row: GlobEdidRow,
}

fn edit_records<const N: usize>(
    view: &View,
    sources: &[(&MemorySource, SourceRevision)],
    requests: [(FormHandle, Replacement<'_>); N],
    max_bytes: usize,
    family: Family,
) -> Result<(Option<Vec<u8>>, [GlobEdidRow; N]), CreateGlobError> {
    let reg = view.registry();
    let (active, parents) = reg.plugins().split_last().ok_or(UnsupportedPlugin)?;
    if !active.role.is_active
        || active.role.is_effective_master
        || active.role.is_base_master
        || active.role.slot_class != PluginSlotClass::Regular
        || active.key.extension() != PluginExtension::Esp
        || active.header_flags.raw != 0
        || active.file_localized
    {
        return Err(UnsupportedPlugin);
    }
    if sources.len() != reg.plugins().len() {
        return Err(Binding);
    }
    if sources.len() > 4 || sources.iter().any(|(s, _)| s.len() > LIMIT as u64) {
        return Err(Limit);
    }
    for (p, &(s, r)) in reg.plugins().iter().zip(sources) {
        if ck_io::validate_for_publication(s).is_err()
            || p.revision != Some(r)
            || &p.source_identity != s.identity()
            || p.ingest_state != PluginIngestState::Completed
            || !p.unkeyed_records.is_empty()
        {
            return Err(Binding);
        }
    }
    let resolve = |target| {
        let f = reg.form(target).map_err(|_| Binding)?;
        let [id] = f.versions.as_slice() else {
            return Err(Binding);
        };
        if f.namespace_idx != active.idx || f.defining_plugin_idx != Some(active.idx) {
            return Err(Binding);
        }
        let v = reg.version(*id).map_err(|_| Binding)?;
        Ok((f, v))
    };
    for (target, _) in requests {
        resolve(target)?;
    }
    let resolved = crate::own_form::resolved_masters(reg, active).map_err(|_| Binding)?;
    if (matches!(family, Family::Kywd | Family::Misc)
        && (!parents.is_empty() || !resolved.is_empty()))
        || resolved.len() > 2
        || resolved
            .windows(2)
            .any(|w| w[0].target_plan_index >= w[1].target_plan_index)
        || (resolved.is_empty() && !parents.is_empty())
    {
        return Err(Binding);
    }
    if family == Family::Misc
        && view
            .forms()
            .iter()
            .any(|f| f.usage != ck_validate::UsageEvidence::NotSupplied)
    {
        return Err(UnsupportedLayout);
    }
    let masters: Vec<_> = resolved
        .iter()
        .map(|m| Master {
            name: m.target_key.raw_name(),
            data: 0,
        })
        .collect();
    let mut defs = Vec::new();
    defs.try_reserve_exact(parents.len() + active.versions.len())
        .map_err(|_| Allocation)?;
    for (p, &(s, _)) in parents.iter().zip(sources) {
        if let Some(d) = parent(reg, p, s, active.key.raw_name(), true)? {
            unique(&defs, &d.name)?;
            defs.push(d);
        }
    }
    let source = sources.last().ok_or(Binding)?.0;
    let (group_start, end) = active_layout(reg, active, source, &masters, &mut defs, family)?
        .ok_or(UnsupportedLayout)?;
    let base = source.as_slice();
    let mut patches = Vec::new();
    patches.try_reserve_exact(N).map_err(|_| Allocation)?;
    for (target, replacement) in requests {
        let (f, v) = resolve(target)?;
        let original = defs.iter().find(|d| d.form == target).ok_or(Binding)?;
        let start = usize::try_from(v.header_span.offset).map_err(|_| Limit)?;
        let after =
            usize::try_from(v.payload_span.checked_end().ok_or(Limit)?).map_err(|_| Limit)?;

        let record = base.get(start..after).ok_or(UnsupportedLayout)?;
        let candidate = match replacement {
            Replacement::MiscValue(value) => misc_value::candidate(record, value)?,
            Replacement::Edid(replacement) => {
                let candidate = match family {
                    Family::Glob => {
                        ck_fields::build_glob_v131_edid_candidate(record, replacement, 296)
                    }
                    Family::Kywd => {
                        ck_fields::build_kywd_v131_edid_candidate(record, replacement, 306)
                    }
                    Family::Misc => {
                        ck_fields::build_misc_v131_edid_candidate(record, replacement, LIMIT)
                    }
                }
                .map_err(Edid)?;
                if defs
                    .iter()
                    .any(|d| d.form != target && d.name.eq_ignore_ascii_case(replacement))
                {
                    return Err(EditorIdCollision);
                }

                candidate
            }
        };
        patches.push(Patch {
            start,
            after,
            row: GlobEdidRow {
                raw: v.raw_form_id(),
                published: u32::from(active.slot.slot_index()) << 24 | f.stable_key.local().raw(),
                bits: original.bits,
                changed: candidate != record,
            },
            bytes: candidate,
        });
    }
    let rows = std::array::from_fn(|i| patches[i].row);
    if !rows.iter().any(|r| r.changed) {
        return Ok((None, rows));
    }
    patches.sort_unstable_by_key(|p| p.start);
    let mut total = end;
    let mut cursor = group_start.checked_add(24).ok_or(Limit)?;
    for p in &patches {
        if p.start < cursor || p.after > end {
            return Err(UnsupportedLayout);
        }
        cursor = p.after;
        total = total
            .checked_sub(p.after - p.start)
            .and_then(|n| n.checked_add(p.bytes.len()))
            .ok_or(Limit)?;
    }
    let limit = max_bytes.min(LIMIT);
    if total > limit {
        return Err(Limit);
    }
    let size = u32::try_from(total.checked_sub(group_start).ok_or(Limit)?).map_err(|_| Limit)?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|_| Allocation)?;
    if out.capacity() > limit {
        return Err(Limit);
    }

    let mut cursor = 0;
    for p in patches {
        out.extend_from_slice(&base[cursor..p.start]);
        out.extend_from_slice(&p.bytes);
        cursor = p.after;
    }
    out.extend_from_slice(&base[cursor..]);
    out[group_start + 4..group_start + 8].copy_from_slice(&size.to_le_bytes());
    Ok((Some(out), rows))
}
