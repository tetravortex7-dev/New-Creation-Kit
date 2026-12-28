use super::{Editor, Error, Revision, UndoEntry};
use ck_fields::{
    inspect_typed_record_from_memory_source, SpanSpace, TypedFieldOffset, TypedInspectLimits,
    TypedRawU32, TypedRecordKind, FOURCC_KYWD,
};
use ck_io::{ByteSource, MemorySource};
use ck_keys::FormNamespaceClass;
use ck_masters::{PluginExtension, SourceRevision};
use ck_session::View;
use ck_store::{ContributionKind, FormHandle, VersionHandle};
use ck_validate::Scope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KywdField {
    Cnam,
    Tnam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KywdChange {
    pub form: FormHandle,
    pub version: VersionHandle,
    pub field: KywdField,
    pub file_offset: u64,
    pub before: u32,
    pub after: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct KywdProof(pub(super) KywdChange);

impl KywdProof {
    pub fn form(self) -> FormHandle {
        self.0.form
    }
    pub fn field(self) -> KywdField {
        self.0.field
    }
    pub fn original(self) -> u32 {
        self.0.before
    }
    pub fn file_offset(self) -> u64 {
        self.0.file_offset
    }
}

#[derive(Debug, Clone, Copy)]
pub struct KywdFormProof {
    form: FormHandle,
    version: VersionHandle,
}

struct VerifiedKywd {
    version: VersionHandle,
    cnam: Option<(u64, u32)>,
    tnam: Option<(u64, u32)>,
}

fn check_field(
    field: TypedRawU32,
    index: usize,
    expected_offset: u64,
) -> Result<(u64, u32), Error> {
    let TypedFieldOffset::SourceFile(file_offset) = field.framing.offset else {
        return Err(Error::IncompleteSchema);
    };
    if field.framing.extended_size
        || field.framing.subrecord_index != index
        || field.framing.data_len != 4
        || file_offset != expected_offset
    {
        return Err(Error::IncompleteSchema);
    }
    Ok((file_offset, field.raw_u32()))
}

fn verify_kywd_record(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<VerifiedKywd, Error> {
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
            kind: FOURCC_KYWD,
            version: 131
        }
    ) || v.record_type() != FOURCC_KYWD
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
            max_subrecords: 3,
            ..Default::default()
        },
    )
    .map_err(|_| Error::IncompleteSchema)?;
    let TypedRecordKind::KywdV131(fields) = decoded.fields else {
        return Err(Error::IncompleteSchema);
    };
    let edid = fields.edid.ok_or(Error::IncompleteSchema)?;
    let edid_data_offset = v
        .payload_span
        .offset
        .checked_add(6)
        .ok_or(Error::IncompleteSchema)?;
    let edid_len = u64::try_from(edid.raw_bytes().len()).map_err(|_| Error::IncompleteSchema)?;
    let edid_end = edid_data_offset
        .checked_add(edid_len)
        .ok_or(Error::IncompleteSchema)?;
    if decoded.total_opaque_fields != 0
        || edid.framing.offset != TypedFieldOffset::SourceFile(edid_data_offset)
        || edid.framing.extended_size
        || edid.framing.subrecord_index != 0
        || edid.is_empty_text()
        || !edid.nul_terminated()
        || edid.has_interior_nul()
    {
        return Err(Error::IncompleteSchema);
    }
    let payload_end = v
        .payload_span
        .checked_end()
        .ok_or(Error::IncompleteSchema)?;
    let (cnam, tnam) = match (fields.cnam, fields.tnam) {
        (Some(c), Some(t)) => {
            let c_off = edid_end.checked_add(6).ok_or(Error::IncompleteSchema)?;
            let t_off = edid_end.checked_add(16).ok_or(Error::IncompleteSchema)?;
            if decoded.total_subrecords != 3
                || edid_end.checked_add(20) != Some(payload_end)
                || Some(v.payload_span.len) != edid_len.checked_add(26)
            {
                return Err(Error::IncompleteSchema);
            }
            (
                Some(check_field(c, 1, c_off)?),
                Some(check_field(t, 2, t_off)?),
            )
        }
        (Some(c), None) => {
            let c_off = edid_end.checked_add(6).ok_or(Error::IncompleteSchema)?;
            if decoded.total_subrecords != 2
                || edid_end.checked_add(10) != Some(payload_end)
                || Some(v.payload_span.len) != edid_len.checked_add(16)
            {
                return Err(Error::IncompleteSchema);
            }
            (Some(check_field(c, 1, c_off)?), None)
        }
        (None, Some(t)) => {
            let t_off = edid_end.checked_add(6).ok_or(Error::IncompleteSchema)?;
            if decoded.total_subrecords != 2
                || edid_end.checked_add(10) != Some(payload_end)
                || Some(v.payload_span.len) != edid_len.checked_add(16)
            {
                return Err(Error::IncompleteSchema);
            }
            (None, Some(check_field(t, 1, t_off)?))
        }
        (None, None) => return Err(Error::IncompleteSchema),
    };
    Ok(VerifiedKywd {
        version,
        cnam,
        tnam,
    })
}

pub fn prove_kywd(
    view: &View,
    row: usize,
    form: FormHandle,
    field: KywdField,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<KywdProof, Error> {
    let verified = verify_kywd_record(view, row, form, source, revision)?;
    let (file_offset, raw) = match field {
        KywdField::Cnam => verified.cnam.ok_or(Error::IncompleteSchema)?,
        KywdField::Tnam => verified.tnam.ok_or(Error::IncompleteSchema)?,
    };
    Ok(KywdProof(KywdChange {
        form,
        version: verified.version,
        field,
        file_offset,
        before: raw,
        after: raw,
    }))
}

pub fn prove_kywd_form(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
) -> Result<KywdFormProof, Error> {
    let verified = verify_kywd_record(view, row, form, source, revision)?;
    Ok(KywdFormProof {
        form,
        version: verified.version,
    })
}

impl Editor<'_> {
    pub fn kywd_changes(&self) -> impl ExactSizeIterator<Item = &KywdChange> {
        self.kywds.values()
    }
    pub(super) fn set_kywd(&mut self, proof: KywdProof, value: u32) -> Result<Revision, Error> {
        let mut c = proof.0;
        let row = self.form_row(c.form)?;
        if self.base.forms()[row].winner.active_version() != Some(c.version) {
            return Err(Error::UnknownForm);
        }
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let key = (row, c.field);
        let prior = self.kywds.get(&key).copied();
        if prior.map_or(c.before, |p| p.after) == value {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        c.after = value;
        self.restore_kywd(row, c.field, (value != c.before).then_some(c));
        self.undo.push(UndoEntry::Kywd {
            row,
            field: c.field,
            prior,
        });
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub(super) fn revert_kywd_form(&mut self, proof: KywdFormProof) -> Result<Revision, Error> {
        let row = self.form_row(proof.form)?;
        if self.base.forms()[row].winner.active_version() != Some(proof.version) {
            return Err(Error::UnknownForm);
        }
        if self.has_usage {
            return Err(Error::UsageNotRebuildable);
        }
        let prior_cnam = self.kywds.get(&(row, KywdField::Cnam)).copied();
        let prior_tnam = self.kywds.get(&(row, KywdField::Tnam)).copied();
        if prior_cnam.is_none() && prior_tnam.is_none() {
            return Ok(self.revision());
        }
        let next = self.next()?;
        if self.undo.len() >= self.history_limit {
            return Err(Error::HistoryLimit);
        }
        self.kywds.remove(&(row, KywdField::Cnam));
        self.kywds.remove(&(row, KywdField::Tnam));
        self.undo.push(UndoEntry::KywdForm {
            row,
            prior: [prior_cnam, prior_tnam],
        });
        self.revision.sequence = next;
        Ok(self.revision())
    }
    pub(super) fn restore_kywd(&mut self, row: usize, field: KywdField, prior: Option<KywdChange>) {
        if let Some(c) = prior {
            self.kywds.insert((row, field), c);
        } else {
            self.kywds.remove(&(row, field));
        }
    }
}
