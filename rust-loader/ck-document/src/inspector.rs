use crate::command::Error;
use crate::read_model::{
    builtin_fallout4_namespace, form_type_summary, proven_edid_for_form, proven_edid_for_version,
    FormTypeSummary, ProvenEditorIdStatus, ResultBudget, SharedName,
};
use crate::selection::shared_plugin_name;
use crate::types::DocumentRevision;
use ck_edit::Change;
use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned, SpanSpace};
use ck_format::FourCc;
use ck_keys::FormNamespaceClass;
use ck_session::{Form, Slot, Target, View};
use ck_store::{
    ContributionKind, FormEntry, FormHandle, FormRegistry, RawRecordFlags, VersionHandle,
    VersionParseState, WinnerOutcome,
};
use ck_validate::{Scope, UsageEvidence};
use std::mem::size_of;

pub const DEFAULT_INSPECTOR_SLOT_LIMIT: usize = 256;
pub const MAX_INSPECTOR_SLOT_LIMIT: usize = 256;
pub const MAX_INSPECTOR_VERSIONS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotRange {
    pub offset: usize,
    pub limit: usize,
}

impl Default for SlotRange {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: DEFAULT_INSPECTOR_SLOT_LIMIT,
        }
    }
}

impl SlotRange {
    pub const fn new(offset: usize, limit: usize) -> Self {
        Self { offset, limit }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordFlagsDetail {
    pub raw: u32,
    pub deleted: bool,
    pub ignored: bool,
    pub initially_disabled: bool,
    pub quest_or_persistent: bool,
    pub compressed: bool,
    pub unknown_bits: u32,
}

impl RecordFlagsDetail {
    pub const fn from_raw(flags: RawRecordFlags) -> Self {
        Self {
            raw: flags.raw(),
            deleted: flags.is_deleted(),
            ignored: flags.is_ignored(),
            initially_disabled: flags.is_initially_disabled(),
            quest_or_persistent: flags.has_quest_or_persistent_bit(),
            compressed: flags.is_file_compressed_bit(),
            unknown_bits: flags.unknown_bits(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageEvidenceStatus {
    NotSupplied,
    NoIdentity,
    Unavailable,
    Partial,
    KnownRows(usize),
    Deleted,
    Destroyed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotTargetOrigin {
    Physical,
    Builtin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedListSlot {
    pub index: usize,
    pub original_raw: u32,
    pub effective_raw: u32,
    pub is_modified: bool,
    pub target_origin: SlotTargetOrigin,
    pub target_handle: Option<FormHandle>,
    pub target_namespace: SharedName,
    pub target_local_id: u32,
    pub target_type: FourCc,
    pub target_editor_id: ProvenEditorIdStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedFormListPage {
    pub total_slots: usize,
    pub offset: usize,
    pub limit: usize,
    pub slots: Vec<ProjectedListSlot>,
    pub has_more: bool,
    pub next_offset: Option<usize>,
    pub modified_slot_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectorProjection {
    PartialFormList(ProjectedFormListPage),
    NativeOnlyOpaque {
        record_type: FourCc,
        internal_version: u16,
        reason: &'static str,
    },
    Inactive {
        winner: WinnerOutcome,
        reason: &'static str,
    },
    Blocked {
        reason: &'static str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticUnsupportedReason {
    NativeOnlyOpaqueRecord,
    InactiveWinner,
    BlockedValidation,
    NoActivePlugin,
    NotActiveOwnDefinition,
    IncompleteSchemaOrFlags,
    NoSlotsToReplace,
    UsageNotRebuildable,
    UnsupportedRemap,
    IncompleteDependencies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticActionStatus {
    Supported,
    Unsupported(SemanticUnsupportedReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormCapabilities {
    pub inspect_projection: SemanticActionStatus,
    pub replace_list_slot: SemanticActionStatus,
    pub duplicate_form: SemanticActionStatus,
    pub delete_form: SemanticActionStatus,
    pub remove_override: SemanticActionStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInspection {
    pub handle: VersionHandle,
    pub plugin_name: SharedName,
    pub load_order_index: u32,
    pub is_active_plugin: bool,
    pub is_winner: bool,
    pub is_tombstone: bool,
    pub raw_form_id: u32,
    pub record_type: FourCc,
    pub internal_version: u16,
    pub flags: RecordFlagsDetail,
    pub contribution_kind: ContributionKind,
    pub parse_state: VersionParseState,
    pub is_compressed: bool,
    pub record_seq: u64,
    pub header_offset: u64,
    pub payload_len: u64,
    pub editor_id: ProvenEditorIdStatus,
}

#[derive(Debug, Clone)]
pub struct FormInspector {
    pub revision: DocumentRevision,
    pub canonical_row: usize,
    pub handle: FormHandle,
    pub namespace: SharedName,
    pub namespace_class: FormNamespaceClass,
    pub local_id: u32,
    pub defining_plugin: Option<SharedName>,
    pub form_type: FormTypeSummary,
    pub scope: Scope,
    pub usage: UsageEvidenceStatus,
    pub winner: WinnerOutcome,
    pub winner_source_plugin: Option<SharedName>,
    pub winner_plugin_index: Option<usize>,
    pub winner_raw_form_id: Option<u32>,
    pub winner_record_type: Option<FourCc>,
    pub winner_internal_version: Option<u16>,
    pub winner_flags: Option<RecordFlagsDetail>,
    pub winner_parse_state: Option<VersionParseState>,
    pub winner_is_compressed: Option<bool>,
    pub winner_record_seq: Option<u64>,
    pub winner_header_offset: Option<u64>,
    pub winner_payload_len: Option<u64>,
    pub editor_id: ProvenEditorIdStatus,
    pub total_versions: usize,
    pub versions_truncated: bool,
    pub versions: Vec<VersionInspection>,
    pub projection: InspectorProjection,
    pub capabilities: FormCapabilities,
    pub result_bytes: usize,
}

pub(crate) fn inspect_row(
    view: &View,
    plugin_names: &[SharedName],
    revision: DocumentRevision,
    changes: &[Change],
    canonical_row: usize,
    slot_range: SlotRange,
    budget_limit: usize,
) -> Result<FormInspector, Error> {
    if slot_range.limit == 0 || slot_range.limit > MAX_INSPECTOR_SLOT_LIMIT {
        return Err(Error::InvalidQuery(format!(
            "slot limit must be in 1..={MAX_INSPECTOR_SLOT_LIMIT}"
        )));
    }
    let mut budget = ResultBudget::new(budget_limit);
    budget.charge(size_of::<FormInspector>())?;
    let reg = view.registry();
    let form = view.forms().get(canonical_row).ok_or(Error::StaleHandle)?;
    let entry = reg.form(form.handle).map_err(|_| Error::StaleHandle)?;
    let base_slots = view.slots_at(canonical_row).ok_or(Error::StaleHandle)?;
    let projection = build_projection(
        reg,
        plugin_names,
        form,
        base_slots,
        changes,
        slot_range,
        &mut budget,
    )?;
    let capabilities = build_capabilities(reg, form, entry, base_slots);
    let structural_version = match form.winner {
        WinnerOutcome::ActiveWinner { version, .. } => reg.version(version).ok(),
        WinnerOutcome::Deleted { tombstone, .. } => reg.version(tombstone).ok(),
        WinnerOutcome::AllVersionsIgnored { .. }
        | WinnerOutcome::Ambiguous { .. }
        | WinnerOutcome::UnconfirmedPolicy { .. } => None,
    };
    let winner_source_plugin =
        structural_version.map(|v| shared_plugin_name(plugin_names, v.plugin_idx));
    let winner_plugin_index = structural_version
        .and_then(|v| reg.plugin(v.plugin_idx))
        .map(|p| p.plan_index);
    let defining_plugin = entry
        .defining_plugin_idx
        .map(|idx| shared_plugin_name(plugin_names, idx));
    let active_idx = reg.active_plugin_idx();
    let total_versions = entry.versions.len();
    let version_count = total_versions.min(MAX_INSPECTOR_VERSIONS);
    budget.charge(version_count * size_of::<VersionInspection>())?;
    let mut versions = Vec::with_capacity(version_count);
    for &vh in &entry.versions[..version_count] {
        let ver = reg.version(vh).map_err(|_| Error::StaleHandle)?;
        versions.push(inspect_version(
            ver,
            form.winner,
            plugin_names,
            active_idx,
            &mut budget,
        )?);
    }
    let form_type = form_type_summary(&entry.type_state, &mut budget)?;
    let editor_id = proven_edid_for_form(reg, form.winner, &mut budget)?;
    Ok(FormInspector {
        revision,
        canonical_row,
        handle: form.handle,
        namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
        namespace_class: entry.target_class,
        local_id: entry.stable_key.local().raw(),
        defining_plugin,
        form_type,
        scope: form.scope,
        usage: map_usage(&form.usage),
        winner: form.winner,
        winner_source_plugin,
        winner_plugin_index,
        winner_raw_form_id: structural_version.map(|v| v.raw_form_id()),
        winner_record_type: structural_version.map(|v| v.record_type()),
        winner_internal_version: structural_version.map(|v| v.raw_header.internal_version),
        winner_flags: structural_version.map(|v| RecordFlagsDetail::from_raw(v.raw_flags())),
        winner_parse_state: structural_version.map(|v| v.parse_state),
        winner_is_compressed: structural_version.map(|v| v.is_compressed),
        winner_record_seq: structural_version.map(|v| v.record_seq),
        winner_header_offset: structural_version.map(|v| v.header_span.offset),
        winner_payload_len: structural_version.map(|v| v.payload_span.len),
        editor_id,
        total_versions,
        versions_truncated: total_versions > version_count,
        versions,
        projection,
        capabilities,
        result_bytes: budget.used(),
    })
}

pub(crate) fn inspect_version(
    ver: &ck_store::VersionRecord,
    winner: WinnerOutcome,
    plugin_names: &[SharedName],
    active_idx: Option<ck_store::PluginIdx>,
    budget: &mut ResultBudget,
) -> Result<VersionInspection, Error> {
    let vh = ver.handle;
    let plugin_name = shared_plugin_name(plugin_names, ver.plugin_idx);
    let is_winner = winner.active_version() == Some(vh);
    let is_tombstone =
        matches!(winner, WinnerOutcome::Deleted { tombstone, .. } if tombstone == vh);
    let editor_id = proven_edid_for_version(ver, budget)?;
    Ok(VersionInspection {
        handle: vh,
        plugin_name,
        load_order_index: ver.load_order_index,
        is_active_plugin: active_idx == Some(ver.plugin_idx),
        is_winner,
        is_tombstone,
        raw_form_id: ver.raw_form_id(),
        record_type: ver.record_type(),
        internal_version: ver.raw_header.internal_version,
        flags: RecordFlagsDetail::from_raw(ver.raw_flags()),
        contribution_kind: ver.contribution_kind,
        parse_state: ver.parse_state,
        is_compressed: ver.is_compressed,
        record_seq: ver.record_seq,
        header_offset: ver.header_span.offset,
        payload_len: ver.payload_span.len,
        editor_id,
    })
}

fn build_projection(
    reg: &FormRegistry,
    plugin_names: &[SharedName],
    form: &Form,
    base_slots: &[Slot],
    changes: &[Change],
    slot_range: SlotRange,
    budget: &mut ResultBudget,
) -> Result<InspectorProjection, Error> {
    match form.scope {
        Scope::PartialFormList => {
            let total_slots = base_slots.len();
            if slot_range.offset > total_slots {
                return Err(Error::InvalidQuery(format!(
                    "slot offset {} exceeds total slot count {}",
                    slot_range.offset, total_slots
                )));
            }
            let end = slot_range
                .offset
                .saturating_add(slot_range.limit)
                .min(total_slots);
            let count = end.saturating_sub(slot_range.offset);
            budget.charge(count * size_of::<ProjectedListSlot>())?;
            let modified_slot_count = changes.iter().filter(|c| c.form == form.handle).count();
            let mut slots = Vec::with_capacity(count);
            for (rel_idx, &original) in base_slots[slot_range.offset..end].iter().enumerate() {
                let index = slot_range.offset + rel_idx;
                let pending = changes
                    .iter()
                    .find(|c| c.form == form.handle && c.index == index);
                let effective = pending.map_or(original, |c| c.after);
                let is_modified = pending.is_some();
                let (
                    target_origin,
                    target_handle,
                    target_namespace,
                    target_local_id,
                    target_type,
                    target_editor_id,
                ) = match effective.target {
                    Target::Physical(vh) => {
                        let ver = reg.version(vh).map_err(|_| Error::StaleHandle)?;
                        let target_form =
                            reg.form(ver.form_handle).map_err(|_| Error::StaleHandle)?;
                        (
                            SlotTargetOrigin::Physical,
                            Some(ver.form_handle),
                            shared_plugin_name(plugin_names, target_form.namespace_idx),
                            target_form.stable_key.local().raw(),
                            ver.record_type(),
                            proven_edid_for_version(ver, budget)?,
                        )
                    }
                    Target::Builtin(builtin) => (
                        SlotTargetOrigin::Builtin,
                        None,
                        builtin_fallout4_namespace(),
                        builtin.numeric_id(),
                        builtin.kind(),
                        ProvenEditorIdStatus::BuiltinProfile(builtin.editor_id()),
                    ),
                };
                slots.push(ProjectedListSlot {
                    index,
                    original_raw: original.raw,
                    effective_raw: effective.raw,
                    is_modified,
                    target_origin,
                    target_handle,
                    target_namespace,
                    target_local_id,
                    target_type,
                    target_editor_id,
                });
            }
            let has_more = end < total_slots;
            Ok(InspectorProjection::PartialFormList(
                ProjectedFormListPage {
                    total_slots,
                    offset: slot_range.offset,
                    limit: slot_range.limit,
                    slots,
                    has_more,
                    next_offset: has_more.then_some(end),
                    modified_slot_count,
                },
            ))
        }
        Scope::NativeOnly { kind, version } => {
            if slot_range.offset > 0 {
                return Err(Error::InvalidQuery(
                    "slot offset out of range for NativeOnly record".into(),
                ));
            }
            Ok(InspectorProjection::NativeOnlyOpaque {
                record_type: kind,
                internal_version: version,
                reason: "native_only_opaque_record_no_projected_fields",
            })
        }
        Scope::Inactive => {
            if slot_range.offset > 0 {
                return Err(Error::InvalidQuery(
                    "slot offset out of range for Inactive record".into(),
                ));
            }
            Ok(InspectorProjection::Inactive {
                winner: form.winner,
                reason: "no_active_winner_for_projection",
            })
        }
        Scope::Blocked => {
            if slot_range.offset > 0 {
                return Err(Error::InvalidQuery(
                    "slot offset out of range for Blocked record".into(),
                ));
            }
            Ok(InspectorProjection::Blocked {
                reason: "validation_blocked_projection",
            })
        }
    }
}

fn build_capabilities(
    reg: &FormRegistry,
    form: &Form,
    entry: &FormEntry,
    base_slots: &[Slot],
) -> FormCapabilities {
    let inspect_projection = match form.scope {
        Scope::PartialFormList => SemanticActionStatus::Supported,
        Scope::NativeOnly { .. } => {
            SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NativeOnlyOpaqueRecord)
        }
        Scope::Inactive => {
            SemanticActionStatus::Unsupported(SemanticUnsupportedReason::InactiveWinner)
        }
        Scope::Blocked => {
            SemanticActionStatus::Unsupported(SemanticUnsupportedReason::BlockedValidation)
        }
    };
    let replace_list_slot = evaluate_replace_list_slot_capability(reg, form, entry, base_slots);
    FormCapabilities {
        inspect_projection,
        replace_list_slot,
        duplicate_form: SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::UnsupportedRemap,
        ),
        delete_form: SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::IncompleteDependencies,
        ),
        remove_override: SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::IncompleteDependencies,
        ),
    }
}

fn evaluate_replace_list_slot_capability(
    reg: &FormRegistry,
    form: &Form,
    entry: &FormEntry,
    base_slots: &[Slot],
) -> SemanticActionStatus {
    match form.scope {
        Scope::NativeOnly { .. } => {
            return SemanticActionStatus::Unsupported(
                SemanticUnsupportedReason::NativeOnlyOpaqueRecord,
            );
        }
        Scope::Inactive => {
            return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::InactiveWinner);
        }
        Scope::Blocked => {
            return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::BlockedValidation);
        }
        Scope::PartialFormList => {}
    }
    let Some(active) = reg.active_plugin_idx() else {
        return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NoActivePlugin);
    };
    let Some(winner) = form.winner.active_version() else {
        return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::InactiveWinner);
    };
    let Ok(ver) = reg.version(winner) else {
        return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::InactiveWinner);
    };
    if ver.plugin_idx != active
        || ver.namespace_idx != active
        || ver.contribution_kind != ContributionKind::InitialOwnDefinition
        || entry.versions.as_slice() != [winner]
    {
        return SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::NotActiveOwnDefinition,
        );
    }
    if ver.is_compressed || ver.raw_flags().raw() != 0 {
        return SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::IncompleteSchemaOrFlags,
        );
    }
    if form.usage != UsageEvidence::NotSupplied {
        return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::UsageNotRebuildable);
    }
    let Some(facts) = ver.retained_fields.as_ref() else {
        return SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::IncompleteSchemaOrFlags,
        );
    };
    let RecordBodyOwned::Parsed { entries, .. } = &facts.body else {
        return SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::IncompleteSchemaOrFlags,
        );
    };
    if entries.len() != base_slots.len() {
        return SemanticActionStatus::Unsupported(
            SemanticUnsupportedReason::IncompleteSchemaOrFlags,
        );
    }
    if base_slots.is_empty() {
        return SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NoSlotsToReplace);
    }
    for (field_entry, slot) in entries.iter().zip(base_slots) {
        let FieldEntryOwned::Known {
            framing,
            value: FieldValueOwned::FormIdRef(id),
            ..
        } = field_entry
        else {
            return SemanticActionStatus::Unsupported(
                SemanticUnsupportedReason::IncompleteSchemaOrFlags,
            );
        };
        if framing.tag.0 != *b"LNAM"
            || framing.data_span.len != 4
            || id.raw.raw() != slot.raw
            || !matches!(framing.space, SpanSpace::SourceFile { .. })
            || framing.data_span.offset < ver.payload_span.offset
            || framing
                .data_span
                .checked_end()
                .zip(ver.payload_span.checked_end())
                .is_none_or(|(end, limit)| end > limit)
        {
            return SemanticActionStatus::Unsupported(
                SemanticUnsupportedReason::IncompleteSchemaOrFlags,
            );
        }
    }
    SemanticActionStatus::Supported
}

pub(crate) fn map_usage(usage: &UsageEvidence) -> UsageEvidenceStatus {
    match usage {
        UsageEvidence::NotSupplied => UsageEvidenceStatus::NotSupplied,
        UsageEvidence::NoIdentity => UsageEvidenceStatus::NoIdentity,
        UsageEvidence::Unavailable(_) => UsageEvidenceStatus::Unavailable,
        UsageEvidence::Partial(_) => UsageEvidenceStatus::Partial,
        UsageEvidence::KnownRows(count) => UsageEvidenceStatus::KnownRows(*count),
        UsageEvidence::Deleted => UsageEvidenceStatus::Deleted,
        UsageEvidence::Destroyed => UsageEvidenceStatus::Destroyed,
    }
}
