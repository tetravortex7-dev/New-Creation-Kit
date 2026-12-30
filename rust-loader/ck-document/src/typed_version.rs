use crate::command::Error;
use crate::document::Document;
use crate::document::OpenState;
use crate::inspector::{map_usage, RecordFlagsDetail};
use crate::read_model::{form_type_summary, ResultBudget, MAX_RESULT_ALLOCATION_BYTES};
use crate::selection::{shared_plugin_name, validate_selection_in_view, FormSelection};
use crate::typed_inspector::{decode_version_typed_output, TypedInspectionCoverage};
use crate::types::DocumentRevision;
use crate::version_compare::VersionSelector;
use ck_fields::{
    is_supported_typed_record_type, supported_internal_versions, TypedEditorId, TypedRecordKind,
    FALLOUT4_INTERNAL_VERSION,
};
use ck_format::FourCc;
use ck_session::Form;
use ck_store::{FormEntry, FormRegistry, VersionRecord, WinnerOutcome};
use ck_validate::Scope;
use std::mem::size_of;

mod types;
pub use types::{
    ActiFieldDiffs, ActiVersionDiff, AddnFieldDiffs, AddnVersionDiff, AvifV131FieldDiffs,
    ClasV131FieldDiffs, ContFieldDiffs, ContVersionDiff, DebrFieldDiffs, DebrVersionDiff,
    DoorFieldDiffs, FactFieldDiffs, FactV131FieldDiffs, FlorFieldDiffs, FlorVersionDiff,
    FurnFieldDiffs, FurnVersionDiff, GlobV131FieldDiffs, GmstV131FieldDiffs, GrasFieldDiffs,
    GrasVersionDiff, KywdV131FieldDiffs, MiscFieldDiffs, MiscV131FieldDiffs, MsttFieldDiffs,
    MsttVersionDiff, NpcFieldDiffs, NpcV131FieldDiffs, RaceV131FieldDiffs, ScolFieldDiffs,
    ScolVersionDiff, SndrFieldDiffs, SndrVersionDiff, SounFieldDiffs, SounVersionDiff,
    StatFieldDiffs, StatV131FieldDiffs, TreeFieldDiffs, TreeVersionDiff, TxstFieldDiffs,
    TxstVersionDiff, TypedFieldDifference, TypedVersionCompareCoverage, TypedVersionCompareOutcome,
    TypedVersionCompareUnavailable, TypedVersionComparison, TypedVersionInspector,
    TypedVersionMetadataDiffs, TypedVersionPayload, TypedVersionProvenance, TypedVersionSide,
    TypedVersionUnavailable,
};

impl Document {
    pub fn inspect_typed_version(
        &self,
        revision: &DocumentRevision,
        source: &FormSelection,
        selector: VersionSelector,
    ) -> Result<TypedVersionInspector, Error> {
        self.inspect_typed_version_with_budget(
            revision,
            source,
            selector,
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }

    pub(crate) fn inspect_typed_version_with_budget(
        &self,
        revision: &DocumentRevision,
        source: &FormSelection,
        selector: VersionSelector,
        budget_limit: usize,
    ) -> Result<TypedVersionInspector, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = validate_selection_in_view(&state.view, &current, source)?;
        let reg = state.view.registry();
        let form = state.view.forms().get(row).ok_or(Error::StaleHandle)?;
        let entry = reg.form(form.handle).map_err(|_| Error::StaleHandle)?;
        let (version_index, ver) = resolve_version(reg, entry, selector)?;

        let mut budget = ResultBudget::new(budget_limit);
        budget.charge(size_of::<TypedVersionInspector>())?;
        let form_type = form_type_summary(&entry.type_state, &mut budget)?;
        let version =
            inspect_version_side(state, form, ver, version_index, budget_limit, &mut budget)?;
        let defining_plugin = entry
            .defining_plugin_idx
            .map(|idx| shared_plugin_name(&state.plugin_names, idx));

        Ok(TypedVersionInspector {
            revision: current,
            canonical_row: row,
            handle: form.handle,
            namespace: shared_plugin_name(&state.plugin_names, entry.namespace_idx),
            namespace_class: entry.target_class,
            local_id: entry.stable_key.local().raw(),
            defining_plugin,
            form_type,
            scope: form.scope,
            usage: map_usage(&form.usage),
            winner: form.winner,
            total_versions: entry.versions.len(),
            read_only: true,
            version,
            result_bytes: budget.used(),
        })
    }

    pub fn compare_typed_versions(
        &self,
        revision: &DocumentRevision,
        source: &FormSelection,
        selectors: [VersionSelector; 2],
    ) -> Result<TypedVersionComparison, Error> {
        self.compare_typed_versions_with_budget(
            revision,
            source,
            selectors,
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }

    pub(crate) fn compare_typed_versions_with_budget(
        &self,
        revision: &DocumentRevision,
        source: &FormSelection,
        selectors: [VersionSelector; 2],
        budget_limit: usize,
    ) -> Result<TypedVersionComparison, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = validate_selection_in_view(&state.view, &current, source)?;
        let reg = state.view.registry();
        let form = state.view.forms().get(row).ok_or(Error::StaleHandle)?;
        let entry = reg.form(form.handle).map_err(|_| Error::StaleHandle)?;
        let [left_sel, right_sel] = selectors;
        let (left_idx, left_ver) = resolve_version(reg, entry, left_sel)?;
        let (right_idx, right_ver) = resolve_version(reg, entry, right_sel)?;

        let mut budget = ResultBudget::new(budget_limit);
        budget.charge(size_of::<TypedVersionComparison>())?;
        let form_type = form_type_summary(&entry.type_state, &mut budget)?;
        let left =
            inspect_version_side(state, form, left_ver, left_idx, budget_limit, &mut budget)?;
        let right =
            inspect_version_side(state, form, right_ver, right_idx, budget_limit, &mut budget)?;
        let metadata_differences = build_metadata_diffs(&left.provenance, &right.provenance);
        let (coverage, outcome) = compare_with_budget(form.scope, &left, &right, &mut budget)?;
        let defining_plugin = entry
            .defining_plugin_idx
            .map(|idx| shared_plugin_name(&state.plugin_names, idx));

        Ok(TypedVersionComparison {
            revision: current,
            source: source.clone(),
            defining_plugin,
            form_type,
            scope: form.scope,
            usage: map_usage(&form.usage),
            winner: form.winner,
            total_versions: entry.versions.len(),
            read_only: true,
            full_record_equality_claimed: false,
            metadata_differences,
            coverage,
            outcome,
            sides: [left, right],
            result_bytes: budget.used(),
        })
    }
}

fn resolve_version<'a>(
    reg: &'a FormRegistry,
    form: &FormEntry,
    selector: VersionSelector,
) -> Result<(usize, &'a VersionRecord), Error> {
    match selector {
        VersionSelector::Index(n) => {
            let &handle = form.versions.get(n).ok_or_else(|| {
                Error::InvalidSelection(format!(
                    "version index {n} outside form's {} contributions",
                    form.versions.len()
                ))
            })?;
            let ver = reg.version(handle).map_err(|_| Error::StaleHandle)?;
            if ver.form_handle != form.handle {
                return Err(Error::InvalidSelection(
                    "version belongs to another form".into(),
                ));
            }
            Ok((n, ver))
        }
        VersionSelector::Handle(handle) => {
            let ver = reg.version(handle).map_err(|_| Error::StaleHandle)?;
            if ver.form_handle != form.handle {
                return Err(Error::InvalidSelection(
                    "version belongs to another form".into(),
                ));
            }
            let version_index = form
                .versions
                .iter()
                .position(|&vh| vh == handle)
                .ok_or(Error::StaleHandle)?;
            Ok((version_index, ver))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect_version_side(
    state: &OpenState,
    form: &Form,
    ver: &VersionRecord,
    version_index: usize,
    budget_limit: usize,
    budget: &mut ResultBudget,
) -> Result<TypedVersionSide, Error> {
    let reg = state.view.registry();
    let plugin_names = &state.plugin_names;
    let plugin_record = reg.plugin(ver.plugin_idx).ok_or(Error::StaleHandle)?;
    let flags = RecordFlagsDetail::from_raw(ver.raw_flags());
    let is_winner = form.winner.active_version() == Some(ver.handle);
    let is_tombstone =
        matches!(form.winner, WinnerOutcome::Deleted { tombstone, .. } if tombstone == ver.handle);
    let provenance = TypedVersionProvenance {
        version_index,
        handle: ver.handle,
        plugin_name: shared_plugin_name(plugin_names, ver.plugin_idx),
        plugin_index: plugin_record.plan_index,
        load_order_index: ver.load_order_index,
        is_active_plugin: reg.active_plugin_idx() == Some(ver.plugin_idx),
        plugin_localized: plugin_record.file_localized,
        is_winner,
        is_tombstone,
        contribution_kind: ver.contribution_kind,
        raw_form_id: ver.raw_form_id(),
        record_type: ver.record_type(),
        internal_version: ver.raw_header.internal_version,
        flags,
        parse_state: ver.parse_state,
        is_compressed: ver.is_compressed,
        record_seq: ver.record_seq,
        header_offset: ver.header_span.offset,
        payload_len: ver.payload_span.len,
    };

    if let Some(reason) = version_availability_unavailable(
        form.scope,
        flags,
        is_tombstone,
        ver.record_type(),
        ver.raw_header.internal_version,
    ) {
        return Ok(TypedVersionSide {
            provenance,
            coverage: TypedInspectionCoverage::Unavailable,
            payload: TypedVersionPayload::Unavailable(reason),
        });
    }

    let output = decode_version_typed_output(
        state,
        ver,
        budget_limit,
        budget,
        "pinned immutable source missing for version plugin",
    )?;
    let payload = match output.fields {
        TypedRecordKind::SndrV131(fields) => TypedVersionPayload::SndrV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::SndrLegacy(fields) => TypedVersionPayload::SndrLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::SounV131(fields) => TypedVersionPayload::SounV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::SounLegacy(fields) => TypedVersionPayload::SounLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::AddnV131(fields) => TypedVersionPayload::AddnV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::AddnLegacy(fields) => TypedVersionPayload::AddnLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::TxstV131(fields) => TypedVersionPayload::TxstV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::TxstLegacy(fields) => TypedVersionPayload::TxstLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::TreeV126(fields) => TypedVersionPayload::TreeV126 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::DebrV131(fields) => TypedVersionPayload::DebrV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FlorV131(fields) => TypedVersionPayload::FlorV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::MsttV131(fields) => TypedVersionPayload::MsttV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::MsttLegacy(fields) => TypedVersionPayload::MsttLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ScolV131(fields) => TypedVersionPayload::ScolV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ScolLegacy(fields) => TypedVersionPayload::ScolLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::GrasV131(fields) => TypedVersionPayload::GrasV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FurnV131(fields) => TypedVersionPayload::FurnV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FurnLegacy(fields) => TypedVersionPayload::FurnLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ContV131(fields) => TypedVersionPayload::ContV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ContLegacy(fields) => TypedVersionPayload::ContLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ActiV131(fields) => TypedVersionPayload::ActiV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ActiLegacy(fields) => TypedVersionPayload::ActiLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::DoorV131(fields) => TypedVersionPayload::DoorV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::DoorLegacy(fields) => TypedVersionPayload::DoorLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::StatV131(fields) => TypedVersionPayload::StatV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::StatLegacy(fields) => TypedVersionPayload::StatLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::MiscV131(fields) => TypedVersionPayload::MiscV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::MiscLegacy(fields) => TypedVersionPayload::MiscLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::NpcV131(fields) => TypedVersionPayload::NpcV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::NpcLegacy(fields) => TypedVersionPayload::NpcLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ClasV131(fields) => TypedVersionPayload::ClasV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::RaceV131(fields) => TypedVersionPayload::RaceV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::DobjV131(fields) => TypedVersionPayload::DobjV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::GmstV131(fields) => TypedVersionPayload::GmstV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::GlobV131(fields) => TypedVersionPayload::GlobV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FactV131(fields) => TypedVersionPayload::FactV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FactLegacy(fields) => TypedVersionPayload::FactLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::AvifV131(fields) => TypedVersionPayload::AvifV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::KywdV131(fields) => TypedVersionPayload::KywdV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
    };
    Ok(TypedVersionSide {
        provenance,
        coverage: TypedInspectionCoverage::PartialObservedFraming,
        payload,
    })
}

pub(crate) fn version_availability_unavailable(
    scope: Scope,
    flags: RecordFlagsDetail,
    is_tombstone: bool,
    record_type: FourCc,
    internal_version: u16,
) -> Option<TypedVersionUnavailable> {
    if scope == Scope::Blocked {
        return Some(TypedVersionUnavailable::Blocked {
            reason: "validation_blocked_typed_version_inspection",
        });
    }
    if flags.ignored {
        return Some(TypedVersionUnavailable::IgnoredVersion {
            reason: "ignored_version_not_decoded_for_typed_inspection",
        });
    }
    if flags.deleted || is_tombstone {
        return Some(TypedVersionUnavailable::DeletedVersion {
            is_tombstone,
            reason: "deleted_version_not_decoded_for_typed_inspection",
        });
    }
    if !is_supported_typed_record_type(record_type) {
        return Some(TypedVersionUnavailable::UnsupportedRecordType {
            record_type,
            internal_version,
            reason: crate::typed_inspector::UNSUPPORTED_TYPE_REASON,
        });
    }
    if let Some(reason) = ck_fields::unsupported_version_reason(record_type, internal_version) {
        return Some(TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type,
            internal_version,
            supported_version: if record_type == ck_fields::FOURCC_TREE {
                126
            } else {
                FALLOUT4_INTERNAL_VERSION
            },
            supported_versions: supported_internal_versions(record_type),
            reason,
        });
    }
    None
}

fn build_metadata_diffs(
    left: &TypedVersionProvenance,
    right: &TypedVersionProvenance,
) -> TypedVersionMetadataDiffs {
    TypedVersionMetadataDiffs {
        same_version_handle: left.handle == right.handle,
        contributing_plugin: left.plugin_index != right.plugin_index,
        record_type: left.record_type != right.record_type,
        internal_version: left.internal_version != right.internal_version,
        flags: left.flags.raw != right.flags.raw,
        compression: left.is_compressed != right.is_compressed,
        parse_state: left.parse_state != right.parse_state,
    }
}

mod compare;
mod diffs;
mod flor;
mod model_data;
#[cfg(test)]
pub(crate) use compare::compare_sides;
use compare::compare_with_budget;
