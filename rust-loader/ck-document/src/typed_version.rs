use crate::command::Error;
use crate::document::Document;
use crate::inspector::{map_usage, RecordFlagsDetail, UsageEvidenceStatus};
use crate::open::PinnedPlugin;
use crate::read_model::{
    form_type_summary, FormTypeSummary, ResultBudget, SharedName, MAX_RESULT_ALLOCATION_BYTES,
};
use crate::selection::{shared_plugin_name, validate_selection_in_view, FormSelection};
use crate::typed_inspector::{decode_version_typed_output, TypedInspectionCoverage};
use crate::types::DocumentRevision;
use crate::version_compare::VersionSelector;
use ck_fields::{
    is_supported_typed_record_type, DobjV131Fields, GlobV131Fields, GmstV131Fields, KywdV131Fields,
    TypedEditorId, TypedOpaqueField, TypedRecordKind, FALLOUT4_INTERNAL_VERSION,
};
use ck_format::FourCc;
use ck_keys::FormNamespaceClass;
use ck_session::{Form, View};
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
        let version = inspect_version_side(
            &state.view,
            &state.plugin_names,
            &state.pinned,
            form,
            ver,
            version_index,
            budget_limit,
            &mut budget,
        )?;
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
        let left = inspect_version_side(
            &state.view,
            &state.plugin_names,
            &state.pinned,
            form,
            left_ver,
            left_idx,
            budget_limit,
            &mut budget,
        )?;
        let right = inspect_version_side(
            &state.view,
            &state.plugin_names,
            &state.pinned,
            form,
            right_ver,
            right_idx,
            budget_limit,
            &mut budget,
        )?;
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
    view: &View,
    plugin_names: &[SharedName],
    pinned: &[PinnedPlugin],
    form: &Form,
    ver: &VersionRecord,
    version_index: usize,
    budget_limit: usize,
    budget: &mut ResultBudget,
) -> Result<TypedVersionSide, Error> {
    let reg = view.registry();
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
        view,
        plugin_names,
        pinned,
        ver,
        budget_limit,
        budget,
        "pinned immutable source missing for version plugin",
    )?;
    let payload = match output.fields {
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
            reason: "typed_inspection_supports_only_glob_kywd_gmst_and_dobj_v131",
        });
    }
    if internal_version != FALLOUT4_INTERNAL_VERSION {
        return Some(TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type,
            internal_version,
            supported_version: FALLOUT4_INTERNAL_VERSION,
            reason: "typed_inspection_verified_only_for_internal_version_131",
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

pub(crate) fn compare_sides(
    scope: Scope,
    left: &TypedVersionSide,
    right: &TypedVersionSide,
) -> (TypedVersionCompareCoverage, TypedVersionCompareOutcome) {
    if scope == Scope::Blocked {
        return (
            TypedVersionCompareCoverage::Unavailable,
            TypedVersionCompareOutcome::Unavailable(TypedVersionCompareUnavailable::Blocked {
                reason: "validation_blocked_typed_version_comparison",
            }),
        );
    }
    match (&left.payload, &right.payload) {
        (
            TypedVersionPayload::DobjV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::DobjV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let dnam = diff_value(
                lf.dnam.as_ref().map(|v| &v.entries),
                rf.dnam.as_ref().map(|v| &v.entries),
            );
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::DobjV131 {
                    dnam,
                    any_known_field_different: dnam.is_different(),
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::GmstV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::GmstV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = GmstV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                data: diff_by(
                    lf.data.as_ref(),
                    rf.data.as_ref(),
                    crate::GmstData::same_value,
                ),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::GmstV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::GlobV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::GlobV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = GlobV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                fltv: diff_value(lf.fltv.map(|v| v.raw_bits()), rf.fltv.map(|v| v.raw_bits())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::GlobV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (
            TypedVersionPayload::KywdV131 {
                fields: lf,
                total_opaque_fields: lo,
                ..
            },
            TypedVersionPayload::KywdV131 {
                fields: rf,
                total_opaque_fields: ro,
                ..
            },
        ) => {
            let fields = KywdV131FieldDiffs {
                edid: diff_edid(lf.edid.as_ref(), rf.edid.as_ref()),
                cnam: diff_value(lf.cnam.map(|v| v.raw_u32()), rf.cnam.map(|v| v.raw_u32())),
                tnam: diff_value(lf.tnam.map(|v| v.raw_u32()), rf.tnam.map(|v| v.raw_u32())),
            };
            (
                TypedVersionCompareCoverage::KnownFieldsOnly,
                TypedVersionCompareOutcome::KywdV131 {
                    any_known_field_different: fields.any_known_field_different(),
                    fields,
                    left_opaque_fields: *lo,
                    right_opaque_fields: *ro,
                    opaque_fields_compared: false,
                },
            )
        }
        (lp, rp)
            if !matches!(lp, TypedVersionPayload::Unavailable(_))
                && !matches!(rp, TypedVersionPayload::Unavailable(_)) =>
        {
            (
                TypedVersionCompareCoverage::Unavailable,
                TypedVersionCompareOutcome::Unavailable(
                    TypedVersionCompareUnavailable::IncompatibleRecordTypes {
                        left_type: left.provenance.record_type,
                        right_type: right.provenance.record_type,
                        reason: "cannot_compare_typed_fields_across_different_record_types",
                    },
                ),
            )
        }
        (lp, rp) => (
            TypedVersionCompareCoverage::Unavailable,
            TypedVersionCompareOutcome::Unavailable(
                TypedVersionCompareUnavailable::SideUnavailable {
                    left_available: !matches!(lp, TypedVersionPayload::Unavailable(_)),
                    right_available: !matches!(rp, TypedVersionPayload::Unavailable(_)),
                    reason: "one_or_both_versions_unavailable_for_typed_comparison",
                },
            ),
        ),
    }
}

fn diff_by<T: Copy>(
    left: Option<T>,
    right: Option<T>,
    equal: impl FnOnce(T, T) -> bool,
) -> TypedFieldDifference {
    match (left, right) {
        (None, None) => TypedFieldDifference::BothAbsent,
        (None, Some(_)) => TypedFieldDifference::AddedOnRight,
        (Some(_), None) => TypedFieldDifference::RemovedOnRight,
        (Some(l), Some(r)) if equal(l, r) => TypedFieldDifference::Same,
        _ => TypedFieldDifference::DifferentValue,
    }
}

fn diff_value<T: Eq + Copy>(left: Option<T>, right: Option<T>) -> TypedFieldDifference {
    diff_by(left, right, |a, b| a == b)
}

fn diff_edid(left: Option<&TypedEditorId>, right: Option<&TypedEditorId>) -> TypedFieldDifference {
    diff_by(left, right, |a, b| a.raw_bytes() == b.raw_bytes())
}
