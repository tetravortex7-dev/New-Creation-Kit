use super::Error;
use ck_fields::{inspect_typed_record_from_memory_source, SpanSpace, TypedInspectLimits};
use ck_io::{ByteSource, MemorySource};
use ck_keys::FormNamespaceClass;
use ck_masters::{PluginExtension, SourceRevision};
use ck_session::View;
use ck_store::{ContributionKind, FormHandle, VersionHandle};
use ck_validate::Scope;
pub(super) fn inspect_scalar_record(
    view: &View,
    row: usize,
    form: FormHandle,
    source: &MemorySource,
    revision: SourceRevision,
    kind: [u8; 4],
    max_subrecords: usize,
) -> Result<(VersionHandle, ck_fields::TypedRecordInspectOutput), Error> {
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
    if !matches!(state.scope, Scope::NativeOnly { kind: actual, version: 131 } if actual.0 == kind)
        || v.record_type().0 != kind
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
            max_subrecords,
            ..Default::default()
        },
    )
    .map_err(|_| Error::IncompleteSchema)?;
    Ok((version, decoded))
}
