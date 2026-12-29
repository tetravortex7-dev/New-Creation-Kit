use crate::command::Error;
use crate::document::Document;
use crate::document::OpenState;
use crate::inspector::{map_usage, RecordFlagsDetail, UsageEvidenceStatus};
use crate::read_model::{
    form_type_summary, FormTypeSummary, ResultBudget, SharedName, MAX_RESULT_ALLOCATION_BYTES,
};
use crate::selection::{
    canonical_row_for_handle, resolve_selection_by_key, shared_plugin_name,
    validate_selection_in_view, FormSelection,
};
use crate::types::DocumentRevision;
use ck_fields::{
    inspect_typed_record_in_plugin, is_supported_typed_record_type, supported_internal_versions,
    AvifV131Fields, ClasV131Fields, DobjV131Fields, FactV131Fields, GlobV131Fields, GmstV131Fields,
    KywdV131Fields, NpcFields, NpcV131Fields, RaceV131Fields, TypedInspectError,
    TypedInspectErrorKind, TypedInspectLimits, TypedOpaqueField, TypedRecordInspectOutput,
    TypedRecordKind, FALLOUT4_INTERNAL_VERSION, FOURCC_RACE, MAX_TYPED_BODY_BYTES,
    MAX_TYPED_EDID_BYTES, MAX_TYPED_OPAQUE_FIELDS, MAX_TYPED_RACE_BODY_BYTES,
    MAX_TYPED_RACE_SUBRECORDS, MAX_TYPED_SUBRECORDS,
};
use ck_format::FourCc;
use ck_io::ByteSource;
use ck_keys::FormNamespaceClass;
use ck_store::{FormHandle, VersionHandle, VersionParseState, VersionRecord, WinnerOutcome};
use ck_validate::Scope;
use std::mem::size_of;

pub(crate) const UNSUPPORTED_TYPE_REASON: &str =
    "typed_inspection_supports_only_glob_kywd_gmst_dobj_avif_and_fact_v131";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedRecordErrorKind {
    UnsupportedNpcLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedClasLayout {
        tag: FourCc,
        subrecord_index: Option<usize>,
        offset: Option<u64>,
        reason: &'static str,
    },
    UnsupportedFactLayout {
        internal_version: u16,
        tag: FourCc,
        missing: bool,
    },
    SourceBindingMismatch,
    DecodeFailed {
        offset: u64,
    },
    MalformedSubrecordFraming {
        offset: u64,
    },
    DuplicateField {
        tag: FourCc,
        subrecord_index: usize,
        offset: u64,
    },
    WrongFieldWidth {
        tag: FourCc,
        subrecord_index: usize,
        expected: u64,
        actual: u64,
        offset: u64,
    },
    SubrecordCountLimitExceeded {
        limit: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedRecordError {
    pub record_type: FourCc,
    pub internal_version: u16,
    pub plugin: SharedName,
    pub record_seq: u64,
    pub header_offset: u64,
    pub kind: TypedRecordErrorKind,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedInspectionCoverage {
    PartialObservedFraming,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedInspectionUnavailable {
    Inactive {
        winner: WinnerOutcome,
        reason: &'static str,
    },
    Blocked {
        reason: &'static str,
    },
    UnsupportedRecordType {
        record_type: FourCc,
        internal_version: u16,
        reason: &'static str,
    },
    UnsupportedInternalVersion {
        record_type: FourCc,
        internal_version: u16,
        supported_version: u16,
        supported_versions: &'static [u16],
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedInspectionPayload {
    NpcV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: NpcV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    NpcLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: NpcFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    ClasV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ClasV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    RaceV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: RaceV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    DobjV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: DobjV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    GmstV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: GmstV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    GlobV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: GlobV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FactV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: FactV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    FactLegacy {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: ck_fields::FactFields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    AvifV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: AvifV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    KywdV131 {
        decoded_body_bytes: u64,
        total_subrecords: usize,
        fields: KywdV131Fields,
        opaque_fields: Vec<TypedOpaqueField>,
        total_opaque_fields: usize,
        opaque_fields_truncated: bool,
    },
    Unavailable(TypedInspectionUnavailable),
}

#[derive(Debug, Clone)]
pub struct TypedFormInspector {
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
    pub winner_version: Option<VersionHandle>,
    pub winner_source_plugin: Option<SharedName>,
    pub winner_plugin_index: Option<usize>,
    pub winner_plugin_localized: Option<bool>,
    pub winner_raw_form_id: Option<u32>,
    pub winner_record_type: Option<FourCc>,
    pub winner_internal_version: Option<u16>,
    pub winner_flags: Option<RecordFlagsDetail>,
    pub winner_parse_state: Option<VersionParseState>,
    pub winner_is_compressed: Option<bool>,
    pub winner_record_seq: Option<u64>,
    pub winner_header_offset: Option<u64>,
    pub winner_payload_len: Option<u64>,
    pub total_versions: usize,
    pub read_only: bool,
    pub coverage: TypedInspectionCoverage,
    pub payload: TypedInspectionPayload,
    pub result_bytes: usize,
}

impl Document {
    pub fn inspect_typed_form(
        &self,
        revision: &DocumentRevision,
        handle: FormHandle,
    ) -> Result<TypedFormInspector, Error> {
        self.inspect_typed_form_with_budget(revision, handle, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub(crate) fn inspect_typed_form_with_budget(
        &self,
        revision: &DocumentRevision,
        handle: FormHandle,
        budget_limit: usize,
    ) -> Result<TypedFormInspector, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = canonical_row_for_handle(&state.view, handle)?;
        inspect_typed_row(state, self.revision(), row, budget_limit)
    }

    pub fn inspect_typed_selection(
        &self,
        revision: &DocumentRevision,
        selection: &FormSelection,
    ) -> Result<TypedFormInspector, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let row = validate_selection_in_view(&state.view, &current, selection)?;
        inspect_typed_row(state, current, row, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub fn inspect_typed_selected(
        &self,
        revision: &DocumentRevision,
    ) -> Result<TypedFormInspector, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let selection = state.selected.as_ref().ok_or(Error::NoSelection)?;
        let row = validate_selection_in_view(&state.view, &current, selection)?;
        inspect_typed_row(state, current, row, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub fn inspect_typed_by_key(
        &self,
        revision: &DocumentRevision,
        namespace: &str,
        local_id: u32,
    ) -> Result<TypedFormInspector, Error> {
        self.check_open_revision(revision)?;
        let current = self.revision();
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let selection = resolve_selection_by_key(
            &state.view,
            &state.plugin_names,
            current.clone(),
            namespace,
            local_id,
        )?;
        inspect_typed_row(
            state,
            current,
            selection.canonical_row(),
            MAX_RESULT_ALLOCATION_BYTES,
        )
    }
}

fn inspect_typed_row(
    state: &OpenState,
    revision: DocumentRevision,
    canonical_row: usize,
    budget_limit: usize,
) -> Result<TypedFormInspector, Error> {
    let mut budget = ResultBudget::new(budget_limit);
    budget.charge(size_of::<TypedFormInspector>())?;
    let reg = state.view.registry();
    let plugin_names = &state.plugin_names;
    let form = state
        .view
        .forms()
        .get(canonical_row)
        .ok_or(Error::StaleHandle)?;
    let entry = reg.form(form.handle).map_err(|_| Error::StaleHandle)?;
    let form_type = form_type_summary(&entry.type_state, &mut budget)?;

    let structural_version = match form.winner {
        WinnerOutcome::ActiveWinner { version, .. } => reg.version(version).ok(),
        WinnerOutcome::Deleted { tombstone, .. } => reg.version(tombstone).ok(),
        WinnerOutcome::AllVersionsIgnored { .. }
        | WinnerOutcome::Ambiguous { .. }
        | WinnerOutcome::UnconfirmedPolicy { .. } => None,
    };
    let winner_plugin_record = structural_version.and_then(|v| reg.plugin(v.plugin_idx));
    let winner_source_plugin =
        structural_version.map(|v| shared_plugin_name(plugin_names, v.plugin_idx));
    let winner_plugin_index = winner_plugin_record.map(|p| p.plan_index);
    let winner_plugin_localized = winner_plugin_record.map(|p| p.file_localized);
    let defining_plugin = entry
        .defining_plugin_idx
        .map(|idx| shared_plugin_name(plugin_names, idx));

    let (coverage, payload) = match form.scope {
        Scope::Inactive => (
            TypedInspectionCoverage::Unavailable,
            TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Inactive {
                winner: form.winner,
                reason: "no_active_winner_for_typed_inspection",
            }),
        ),
        Scope::Blocked => (
            TypedInspectionCoverage::Unavailable,
            TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::Blocked {
                reason: "validation_blocked_typed_inspection",
            }),
        ),
        Scope::PartialFormList | Scope::NativeOnly { .. } => {
            let active_handle = form.winner.active_version().ok_or(Error::StaleHandle)?;
            let ver = reg.version(active_handle).map_err(|_| Error::StaleHandle)?;
            let record_type = ver.record_type();
            let internal_version = ver.raw_header.internal_version;
            if !is_supported_typed_record_type(record_type) {
                (
                    TypedInspectionCoverage::Unavailable,
                    TypedInspectionPayload::Unavailable(
                        TypedInspectionUnavailable::UnsupportedRecordType {
                            record_type,
                            internal_version,
                            reason: UNSUPPORTED_TYPE_REASON,
                        },
                    ),
                )
            } else if let Some(reason) =
                ck_fields::unsupported_version_reason(record_type, internal_version)
            {
                (
                    TypedInspectionCoverage::Unavailable,
                    TypedInspectionPayload::Unavailable(
                        TypedInspectionUnavailable::UnsupportedInternalVersion {
                            record_type,
                            internal_version,
                            supported_version: FALLOUT4_INTERNAL_VERSION,
                            supported_versions: supported_internal_versions(record_type),
                            reason,
                        },
                    ),
                )
            } else {
                let decoded = decode_winner_typed_payload(state, ver, budget_limit, &mut budget)?;
                (TypedInspectionCoverage::PartialObservedFraming, decoded)
            }
        }
    };

    Ok(TypedFormInspector {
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
        winner_version: structural_version.map(|v| v.handle),
        winner_source_plugin,
        winner_plugin_index,
        winner_plugin_localized,
        winner_raw_form_id: structural_version.map(|v| v.raw_form_id()),
        winner_record_type: structural_version.map(|v| v.record_type()),
        winner_internal_version: structural_version.map(|v| v.raw_header.internal_version),
        winner_flags: structural_version.map(|v| RecordFlagsDetail::from_raw(v.raw_flags())),
        winner_parse_state: structural_version.map(|v| v.parse_state),
        winner_is_compressed: structural_version.map(|v| v.is_compressed),
        winner_record_seq: structural_version.map(|v| v.record_seq),
        winner_header_offset: structural_version.map(|v| v.header_span.offset),
        winner_payload_len: structural_version.map(|v| v.payload_span.len),
        total_versions: entry.versions.len(),
        read_only: true,
        coverage,
        payload,
        result_bytes: budget.used(),
    })
}

fn decode_winner_typed_payload(
    state: &OpenState,
    ver: &VersionRecord,
    budget_limit: usize,
    budget: &mut ResultBudget,
) -> Result<TypedInspectionPayload, Error> {
    let output = decode_version_typed_output(
        state,
        ver,
        budget_limit,
        budget,
        "pinned immutable source missing for winner plugin",
    )?;
    Ok(match output.fields {
        TypedRecordKind::NpcV131(fields) => TypedInspectionPayload::NpcV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::NpcLegacy(fields) => TypedInspectionPayload::NpcLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::ClasV131(fields) => TypedInspectionPayload::ClasV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::RaceV131(fields) => TypedInspectionPayload::RaceV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::DobjV131(fields) => TypedInspectionPayload::DobjV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::GmstV131(fields) => TypedInspectionPayload::GmstV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::GlobV131(fields) => TypedInspectionPayload::GlobV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FactV131(fields) => TypedInspectionPayload::FactV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::FactLegacy(fields) => TypedInspectionPayload::FactLegacy {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::AvifV131(fields) => TypedInspectionPayload::AvifV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
        TypedRecordKind::KywdV131(fields) => TypedInspectionPayload::KywdV131 {
            decoded_body_bytes: output.decoded_body_bytes,
            total_subrecords: output.total_subrecords,
            fields,
            opaque_fields: output.opaque_fields,
            total_opaque_fields: output.total_opaque_fields,
            opaque_fields_truncated: output.opaque_fields_truncated,
        },
    })
}

pub(crate) fn decode_version_typed_output(
    state: &OpenState,
    ver: &VersionRecord,
    budget_limit: usize,
    budget: &mut ResultBudget,
    missing_source_detail: &'static str,
) -> Result<TypedRecordInspectOutput, Error> {
    let reg = state.view.registry();
    let plugin_names = &state.plugin_names;
    let plugin_record = reg.plugin(ver.plugin_idx).ok_or(Error::StaleHandle)?;
    let plugin_name = shared_plugin_name(plugin_names, ver.plugin_idx);
    if ver.is_compressed != ver.raw_header.is_compressed() {
        return Err(Error::MalformedRecord(TypedRecordError {
            record_type: ver.record_type(),
            internal_version: ver.raw_header.internal_version,
            plugin: plugin_name,
            record_seq: ver.record_seq,
            header_offset: ver.header_span.offset,
            kind: TypedRecordErrorKind::SourceBindingMismatch,
            detail: "version compression flag diverges from raw record header".into(),
        }));
    }
    let Some(pinned_plugin) = state.pinned.iter().find(|p| {
        p.source.identity() == &plugin_record.source_identity
            && Some(p.revision) == plugin_record.revision
    }) else {
        return Err(Error::MalformedRecord(TypedRecordError {
            record_type: ver.record_type(),
            internal_version: ver.raw_header.internal_version,
            plugin: plugin_name,
            record_seq: ver.record_seq,
            header_offset: ver.header_span.offset,
            kind: TypedRecordErrorKind::SourceBindingMismatch,
            detail: missing_source_detail.into(),
        }));
    };
    let (parent_group_id, depth) = match ver.parent_group {
        Some(gh) => {
            let group = reg.group(gh).map_err(|_| Error::StaleHandle)?;
            (Some(group.group_id), group.depth.saturating_add(1))
        }
        None => (None, 0),
    };
    let (max_body_bytes, max_subrecords) = if ver.record_type() == FOURCC_RACE {
        (MAX_TYPED_RACE_BODY_BYTES, MAX_TYPED_RACE_SUBRECORDS)
    } else {
        (MAX_TYPED_BODY_BYTES, MAX_TYPED_SUBRECORDS)
    };
    let limits = TypedInspectLimits {
        max_body_bytes,
        max_edid_bytes: MAX_TYPED_EDID_BYTES,
        max_subrecords,
        max_opaque_fields: MAX_TYPED_OPAQUE_FIELDS,
        max_result_bytes: budget_limit.saturating_sub(budget.used()),
    };
    let mut output = inspect_typed_record_in_plugin(
        &pinned_plugin.source,
        ver.record_seq,
        parent_group_id,
        depth,
        ver.header_span,
        ver.payload_span,
        ver.raw_header,
        plugin_record.file_localized,
        limits,
    )
    .map_err(|err| match err.kind {
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes, ..
        } => Error::ResultBudgetExceeded {
            requested_bytes: budget.used().saturating_add(requested_bytes),
            budget_bytes: budget_limit,
        },
        _ => map_typed_inspect_error(err, ver, plugin_name),
    })?;

    if let TypedRecordKind::FactV131(fields) = &mut output.fields {
        if let Some(c) = state
            .history
            .facts()
            .iter()
            .find(|c| c.version == ver.handle)
        {
            fields.data = fields.data.map(|v| v.with_raw_u32(c.after));
        }
    }
    if let TypedRecordKind::AvifV131(fields) = &mut output.fields {
        for c in state
            .history
            .avifs()
            .iter()
            .filter(|c| c.version == ver.handle)
        {
            let value = match c.field {
                crate::AvifField::Nam0 => &mut fields.nam0,
                crate::AvifField::Avfl => &mut fields.avfl,
                crate::AvifField::Nam1 => &mut fields.nam1,
            };
            *value = value.map(|v| v.with_raw_u32(c.after));
        }
    }
    let field_bytes = match &output.fields {
        TypedRecordKind::NpcV131(f) | TypedRecordKind::NpcLegacy(f) => f.allocated_bytes(),
        TypedRecordKind::ClasV131(f) => f
            .edid
            .allocated_bytes()
            .saturating_add(f.prps.allocated_bytes()),
        TypedRecordKind::RaceV131(f) => f
            .edid
            .as_ref()
            .map_or(0, |e| e.allocated_bytes())
            .saturating_add(f.data.as_ref().map_or(0, |d| d.allocated_bytes())),
        TypedRecordKind::DobjV131(f) => f.dnam.as_ref().map_or(0, |d| d.allocated_bytes()),
        TypedRecordKind::GmstV131(f) => {
            if let Some(crate::GmstData::Unsupported { raw, .. }) = &f.data {
                budget.charge(raw.capacity())?;
            }
            f.edid.as_ref().map_or(0, |e| e.allocated_bytes())
        }
        TypedRecordKind::GlobV131(f) => f.edid.as_ref().map_or(0, |e| e.allocated_bytes()),
        TypedRecordKind::FactLegacy(f) | TypedRecordKind::FactV131(f) => {
            f.edid.as_ref().map_or(0, |e| e.allocated_bytes())
        }
        TypedRecordKind::AvifV131(f) => f.edid.as_ref().map_or(0, |e| e.allocated_bytes()),
        TypedRecordKind::KywdV131(f) => f.edid.as_ref().map_or(0, |e| e.allocated_bytes()),
    };
    budget.charge(field_bytes)?;
    budget.charge(output.opaque_fields.capacity() * size_of::<TypedOpaqueField>())?;

    Ok(output)
}

fn map_typed_inspect_error(
    err: TypedInspectError,
    ver: &VersionRecord,
    plugin: SharedName,
) -> Error {
    match err.kind {
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => Error::ResultBudgetExceeded {
            requested_bytes: usize::try_from(requested_bytes).unwrap_or(usize::MAX),
            budget_bytes: usize::try_from(budget_bytes).unwrap_or(usize::MAX),
        },
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        other => {
            let kind = match other {
                TypedInspectErrorKind::UnsupportedNpcLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedNpcLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedClasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedClasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                } => TypedRecordErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                },
                TypedInspectErrorKind::SourceMismatch
                | TypedInspectErrorKind::UnsupportedRecordType { .. }
                | TypedInspectErrorKind::UnsupportedInternalVersion { .. } => {
                    TypedRecordErrorKind::SourceBindingMismatch
                }
                TypedInspectErrorKind::DecodeFailed { offset } => {
                    TypedRecordErrorKind::DecodeFailed { offset }
                }
                TypedInspectErrorKind::MalformedSubrecordFraming { offset } => {
                    TypedRecordErrorKind::MalformedSubrecordFraming { offset }
                }
                TypedInspectErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset,
                } => TypedRecordErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset,
                },
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual,
                    offset,
                } => TypedRecordErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual,
                    offset,
                },
                TypedInspectErrorKind::SubrecordCountLimitExceeded { limit } => {
                    TypedRecordErrorKind::SubrecordCountLimitExceeded { limit }
                }
                TypedInspectErrorKind::BodyBudgetExceeded { .. }
                | TypedInspectErrorKind::EdidBudgetExceeded { .. }
                | TypedInspectErrorKind::ResultBudgetExceeded { .. } => unreachable!(),
            };
            Error::MalformedRecord(TypedRecordError {
                record_type: ver.record_type(),
                internal_version: ver.raw_header.internal_version,
                plugin,
                record_seq: ver.record_seq,
                header_offset: ver.header_span.offset,
                kind,
                detail: err.detail,
            })
        }
    }
}
