use crate::command::Error;
use crate::document::Document;
use crate::document::OpenState;
use crate::inspector::{map_usage, RecordFlagsDetail, UsageEvidenceStatus};
use crate::read_model::{
    form_type_summary, FormTypeSummary, ResultBudget, SharedName, MAX_RESULT_ALLOCATION_BYTES,
};
use crate::selection::{shared_plugin_name, validate_selection_in_view, FormSelection};
use crate::typed_inspector::{decode_version_typed_output, TypedInspectionCoverage};
use crate::types::DocumentRevision;
use crate::version_compare::VersionSelector;
use ck_fields::{
    is_supported_typed_record_type, AvifV131Fields, ClasV131Fields, DobjV131Fields, FactV131Fields,
    GlobV131Fields, GmstV131Fields, KywdV131Fields, RaceV131Fields, TypedEditorId,
    TypedOpaqueField, TypedRecordKind, FALLOUT4_INTERNAL_VERSION,
};
use ck_format::FourCc;
use ck_keys::FormNamespaceClass;
use ck_session::Form;
use ck_store::{
    ContributionKind, FormEntry, FormHandle, FormRegistry, VersionHandle, VersionParseState,
    VersionRecord, WinnerOutcome,
};
use ck_validate::Scope;
use std::mem::size_of;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedVersionProvenance {
    pub version_index: usize,
    pub handle: VersionHandle,
    pub plugin_name: SharedName,
    pub plugin_index: usize,
    pub load_order_index: u32,
    pub is_active_plugin: bool,
    pub plugin_localized: bool,
    pub is_winner: bool,
    pub is_tombstone: bool,
    pub contribution_kind: ContributionKind,
    pub raw_form_id: u32,
    pub record_type: FourCc,
    pub internal_version: u16,
    pub flags: RecordFlagsDetail,
    pub parse_state: VersionParseState,
    pub is_compressed: bool,
    pub record_seq: u64,
    pub header_offset: u64,
    pub payload_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionUnavailable {
    Blocked {
        reason: &'static str,
    },
    IgnoredVersion {
        reason: &'static str,
    },
    DeletedVersion {
        is_tombstone: bool,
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
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionPayload {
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
    Unavailable(TypedVersionUnavailable),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedVersionSide {
    pub provenance: TypedVersionProvenance,
    pub coverage: TypedInspectionCoverage,
    pub payload: TypedVersionPayload,
}

#[derive(Debug, Clone)]
pub struct TypedVersionInspector {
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
    pub total_versions: usize,
    pub read_only: bool,
    pub version: TypedVersionSide,
    pub result_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedFieldDifference {
    BothAbsent,
    Same,
    DifferentValue,
    AddedOnRight,
    RemovedOnRight,
}

impl TypedFieldDifference {
    pub const fn is_equal(self) -> bool {
        matches!(self, Self::BothAbsent | Self::Same)
    }

    pub const fn is_different(self) -> bool {
        !self.is_equal()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmstV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl GmstV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub fltv: TypedFieldDifference,
}

impl GlobV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.fltv.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClasV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub full: TypedFieldDifference,
    pub desc: TypedFieldDifference,
    pub prps: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl ClasV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.full.is_different()
            || self.desc.is_different()
            || self.prps.is_different()
            || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub bod2: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub unam: TypedFieldDifference,
}

impl RaceV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.data.is_different()
            || self.bod2.is_different()
            || self.pnam.is_different()
            || self.unam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactFieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub crgr: TypedFieldDifference,
    pub vend: TypedFieldDifference,
    pub venc: TypedFieldDifference,
}

pub type FactV131FieldDiffs = FactFieldDiffs;
impl FactFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.data.is_different()
            || self.crgr.is_different()
            || self.vend.is_different()
            || self.venc.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvifV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub nam0: TypedFieldDifference,
    pub avfl: TypedFieldDifference,
    pub nam1: TypedFieldDifference,
}

impl AvifV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.nam0.is_different()
            || self.avfl.is_different()
            || self.nam1.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KywdV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub cnam: TypedFieldDifference,
    pub tnam: TypedFieldDifference,
}

impl KywdV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.cnam.is_different() || self.tnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedVersionMetadataDiffs {
    pub same_version_handle: bool,
    pub contributing_plugin: bool,
    pub record_type: bool,
    pub internal_version: bool,
    pub flags: bool,
    pub compression: bool,
    pub parse_state: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedVersionCompareCoverage {
    KnownFieldsOnly,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionCompareUnavailable {
    IncompatibleFactLayouts {
        left_version: u16,
        right_version: u16,
        reason: &'static str,
    },
    Blocked {
        reason: &'static str,
    },
    IncompatibleRecordTypes {
        left_type: FourCc,
        right_type: FourCc,
        reason: &'static str,
    },
    SideUnavailable {
        left_available: bool,
        right_available: bool,
        reason: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedVersionCompareOutcome {
    ClasV131 {
        fields: ClasV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    RaceV131 {
        fields: RaceV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    DobjV131 {
        dnam: TypedFieldDifference,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    GmstV131 {
        fields: GmstV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    GlobV131 {
        fields: GlobV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    FactV131 {
        fields: FactV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    FactLegacy {
        fields: FactFieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    AvifV131 {
        fields: AvifV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    KywdV131 {
        fields: KywdV131FieldDiffs,
        any_known_field_different: bool,
        left_opaque_fields: usize,
        right_opaque_fields: usize,
        opaque_fields_compared: bool,
    },
    Unavailable(TypedVersionCompareUnavailable),
}

#[derive(Debug, Clone)]
pub struct TypedVersionComparison {
    pub revision: DocumentRevision,
    pub source: FormSelection,
    pub defining_plugin: Option<SharedName>,
    pub form_type: FormTypeSummary,
    pub scope: Scope,
    pub usage: UsageEvidenceStatus,
    pub winner: WinnerOutcome,
    pub total_versions: usize,
    pub read_only: bool,
    pub full_record_equality_claimed: bool,
    pub metadata_differences: TypedVersionMetadataDiffs,
    pub coverage: TypedVersionCompareCoverage,
    pub outcome: TypedVersionCompareOutcome,
    pub sides: [TypedVersionSide; 2],
    pub result_bytes: usize,
}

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
        let (coverage, outcome) = compare_sides(form.scope, &left, &right);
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
            supported_version: FALLOUT4_INTERNAL_VERSION,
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
pub(crate) use compare::compare_sides;
