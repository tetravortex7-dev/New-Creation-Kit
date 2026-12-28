use super::{Editor, Error, Revision, UndoEntry};
use ck_fields::{
    inspect_typed_record_from_memory_source, GmstData, SpanSpace, TypedFieldOffset,
    TypedInspectLimits, TypedRecordKind, FOURCC_GMST,
};
use ck_io::{ByteSource, MemorySource};
use ck_keys::FormNamespaceClass;
use ck_masters::{PluginExtension, SourceRevision};
use ck_session::View;
use ck_store::{ContributionKind, FormHandle, VersionHandle};
use ck_validate::Scope;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GmstNumericKind {
    Float,
    IntegerI,
    IntegerU,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmstChange {
    pub form: FormHandle,
    pub version: VersionHandle,
    pub kind: GmstNumericKind,
    pub file_offset: u64,
    pub before: u32,
    pub after: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct GmstProof(pub(super) GmstChange);

impl GmstProof {
    pub fn form(self) -> FormHandle {
        self.0.form
    }
    pub fn kind(self) -> GmstNumericKind {
        self.0.kind
    }
    pub fn original(self) -> u32 {
        self.0.before
    }
    pub fn file_offset(self) -> u64 {
        self.0.file_offset
    }
}

pub fn prove_gmst(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<GmstProof, Error> {
    let reg = view.registry();
    let active = reg.active_plugin_idx().ok_or(Error::NoActiveFile)?;
    let plugin = reg.plugin(active).ok_or(Error::UnknownForm)?;
    let state = view
        .forms()
        .get(row)
        .filter(|s| s.handle == form)
        .ok_or(Error::UnknownForm)?;
    let version = state
        .winner
        .active_version()
        .ok_or(Error::NotActiveOwnDefinition)?;
    let v = reg.version(version).map_err(|_| Error::UnknownForm)?;
    let key = reg.form(form).map_err(|_| Error::UnknownForm)?;
    if v.form_handle != form
        || v.plugin_idx != active
        || v.namespace_idx != active
        || v.defining_plugin_idx != Some(active)
        || key.versions.as_slice() != [version]
        || key.defining_plugin_idx != Some(active)
        || v.contribution_kind != ContributionKind::InitialOwnDefinition
        || v.target_class != FormNamespaceClass::Regular
        || !plugin.role.is_active
        || plugin.role.is_base_master
        || plugin.role.is_effective_master
        || plugin.key.extension() != PluginExtension::Esp
        || plugin.header_flags.raw != 0
        || plugin.file_localized
    {
        return Err(Error::NotActiveOwnDefinition);
    }
    if !matches!(
        state.scope,
        Scope::NativeOnly {
            kind: FOURCC_GMST,
            version: 131
        }
    ) || v.record_type() != FOURCC_GMST
        || v.raw_header.internal_version != 131
        || v.is_compressed
        || v.raw_flags().raw() != 0
        || plugin.revision != Some(revision)
        || source.identity() != &plugin.source_identity
        || v.span_space
            != (SpanSpace::SourceFile {
                source_instance: source.identity().instance_id(),
                source_generation: source.identity().generation(),
            })
        || v.header_span.len != 24
        || v.header_span.checked_end() != Some(v.payload_span.offset)
    {
        return Err(Error::IncompleteSchema);
    }
    let (parent, depth) = match v.parent_group {
        Some(h) => {
            let g = reg.group(h).map_err(|_| Error::IncompleteSchema)?;
            (Some(g.group_id), g.depth.saturating_add(1))
        }
        None => (None, 0),
    };
    let decoded = inspect_typed_record_from_memory_source(
        source,
        v.record_seq,
        parent,
        depth,
        v.header_span,
        v.payload_span,
        v.raw_header,
        TypedInspectLimits {
            max_subrecords: 2,
            ..Default::default()
        },
    )
    .map_err(|_| Error::IncompleteSchema)?;
    let TypedRecordKind::GmstV131(fields) = decoded.fields else {
        return Err(Error::IncompleteSchema);
    };
    let edid = fields.edid.ok_or(Error::IncompleteSchema)?;
    let (kind, framing, raw) = match fields.data.ok_or(Error::IncompleteSchema)? {
        GmstData::Float(v) => (GmstNumericKind::Float, v.framing, v.raw_bits()),
        GmstData::IntegerI(v) => (GmstNumericKind::IntegerI, v.framing, v.raw_u32()),
        GmstData::IntegerU(v) => (GmstNumericKind::IntegerU, v.framing, v.raw_u32()),
        GmstData::LocalizedStringId(_) | GmstData::Unsupported { .. } => {
            return Err(Error::IncompleteSchema)
        }
    };
    let TypedFieldOffset::SourceFile(file_offset) = framing.offset else {
        return Err(Error::IncompleteSchema);
    };
    let edid_data_offset = v
        .payload_span
        .offset
        .checked_add(6)
        .ok_or(Error::IncompleteSchema)?;
    let edid_len = u64::try_from(edid.raw_bytes().len()).map_err(|_| Error::IncompleteSchema)?;
    let expected_data_offset = edid_data_offset
        .checked_add(edid_len)
        .and_then(|end| end.checked_add(6))
        .ok_or(Error::IncompleteSchema)?;
    if decoded.total_subrecords != 2
        || decoded.total_opaque_fields != 0
        || edid.framing.offset != TypedFieldOffset::SourceFile(edid_data_offset)
        || edid.framing.extended_size
        || edid.framing.subrecord_index != 0
        || !edid.nul_terminated()
        || edid.has_interior_nul()
        || edid.text_len() <= 1
        || !edid.text_bytes().is_ascii()
        || framing.extended_size
        || framing.subrecord_index != 1
        || framing.data_len != 4
        || file_offset != expected_data_offset
        || file_offset.checked_add(4) != v.payload_span.checked_end()
        || Some(v.payload_span.len) != edid_len.checked_add(16)
    {
        return Err(Error::IncompleteSchema);
    }
    Ok(GmstProof(GmstChange {
        form,
        version,
        kind,
        file_offset,
        before: raw,
        after: raw,
    }))
}

impl Editor<'_> {
    pub fn gmst_changes(&self) -> impl ExactSizeIterator<Item = &GmstChange> {
        self.gmsts.values()
    }
    pub(super) fn set_gmst(&mut self, proof: GmstProof, bits: u32) -> Result<Revision, Error> {
        let mut c = proof.0;
        let row = self.form_row(c.form)?;
        if self.base.forms()[row].winner.active_version() != Some(c.version) {
            return Err(Error::UnknownForm);
        }
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let prior = self.gmsts.get(&row).copied();
        if prior.map_or(c.before, |p| p.after) == bits {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        c.after = bits;
        self.restore_gmst(row, (bits != c.before).then_some(c));
        self.undo.push(UndoEntry::Gmst { row, prior });
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub(super) fn restore_gmst(&mut self, row: usize, prior: Option<GmstChange>) {
        if let Some(c) = prior {
            self.gmsts.insert(row, c);
        } else {
            self.gmsts.remove(&row);
        }
    }
}
