use crate::inspector::inspect_version;
use crate::read_model::ResultBudget;
use crate::selection::{shared_plugin_name, validate_selection_in_view};
use crate::{
    Document, DocumentRevision, Error, FormSelection, FourCc, ProvenEditorIdStatus, Scope,
    SharedName, VersionHandle, VersionInspection, MAX_RESULT_ALLOCATION_BYTES,
};
use ck_fields::{FieldEntryOwned, FieldValueOwned, FormIdFact, RecordBodyOwned};
use ck_session::{Slot, Target, View};
use ck_store::{FormEntry, FormRegistry, VersionRecord};
use std::mem::size_of;

pub const MAX_COMPARE_FIELDS_PER_SIDE: usize = 8192;
pub const MAX_COMPARE_ROWS: usize = 256;
pub const MAX_COMPARE_EDID_BYTES: usize = 65536;

#[derive(Debug, Clone, Copy)]
pub enum VersionSelector {
    Index(usize),
    Handle(VersionHandle),
}

#[derive(Debug, Clone, Copy)]
pub struct CompareLimits {
    pub rows: usize,
    pub fields_per_side: usize,
}

impl Default for CompareLimits {
    fn default() -> Self {
        Self {
            rows: 100,
            fields_per_side: MAX_COMPARE_FIELDS_PER_SIDE,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VersionCompareCursor {
    revision: DocumentRevision,
    pair: [VersionHandle; 2],
    fields: [usize; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareCoverage {
    UnsupportedTypeOrVersion,
    FieldsNotRetained,
    OpaqueBody,
    RetainedRootLnam { fields: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedVersion {
    pub metadata: VersionInspection,
    pub fields_retained: bool,
    pub editor_id_count: usize,
    pub coverage: CompareCoverage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceDifference {
    Same,
    Different,
    Unknown,
}

impl EvidenceDifference {
    fn of<T: PartialEq>(left: T, right: T) -> Self {
        if left == right {
            Self::Same
        } else {
            Self::Different
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetadataDifferences {
    pub contributing_plugin: bool,
    pub record_type: bool,
    pub internal_version: bool,
    pub flags: bool,
    pub parse_state: bool,
    pub retention: bool,
    pub first_editor_id: EvidenceDifference,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedBinding {
    pub target: Target,
    pub namespace: SharedName,
    pub local_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedLnam {
    pub field_index: usize,
    pub raw: u32,
    pub mapped_key: Option<(SharedName, u32)>,
    pub bound_target: Option<ComparedBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComparedCell {
    Present(ComparedLnam),
    Absent,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedLnamRow {
    pub occurrence: u32,
    pub cells: [ComparedCell; 2],
    pub raw_difference: EvidenceDifference,
    pub mapped_key_difference: EvidenceDifference,
}

#[derive(Debug, Clone)]
pub struct VersionComparison {
    pub source: FormSelection,
    pub total_versions: usize,
    pub sides: [ComparedVersion; 2],
    pub differences: MetadataDifferences,
    pub start_fields: [usize; 2],
    pub next_fields: [usize; 2],
    pub rows: Vec<ComparedLnamRow>,
    pub next_cursor: Option<VersionCompareCursor>,
    pub result_bytes: usize,
}

fn resolve<'a>(
    reg: &'a FormRegistry,
    form: &FormEntry,
    selector: VersionSelector,
) -> Result<&'a VersionRecord, Error> {
    let h = match selector {
        VersionSelector::Index(n) => *form.versions.get(n).ok_or_else(|| {
            Error::InvalidSelection(format!(
                "version index {n} outside form's {} contributions",
                form.versions.len()
            ))
        })?,
        VersionSelector::Handle(h) => h,
    };
    let v = reg.version(h).map_err(|_| Error::StaleHandle)?;
    if v.form_handle != form.handle {
        return Err(Error::InvalidSelection(
            "version belongs to another form".into(),
        ));
    }
    Ok(v)
}

struct Stream<'a> {
    coverage: CompareCoverage,
    entries: &'a [FieldEntryOwned],
    winner_slots: Option<&'a [Slot]>,
}

type Candidate<'a> = (u32, &'a FormIdFact);

impl<'a> Stream<'a> {
    fn new(v: &'a VersionRecord, view: &'a View, row: usize) -> Self {
        let form = &view.forms()[row];
        let mut entries: &[FieldEntryOwned] = &[];
        let coverage =
            if v.record_type() != FourCc(*b"FLST") || v.raw_header.internal_version != 131 {
                CompareCoverage::UnsupportedTypeOrVersion
            } else {
                match v.retained_fields().map(|f| &f.body) {
                    None => CompareCoverage::FieldsNotRetained,
                    Some(RecordBodyOwned::OpaqueRecord { .. }) => CompareCoverage::OpaqueBody,
                    Some(RecordBodyOwned::Parsed { entries: e, .. }) => {
                        entries = e;
                        CompareCoverage::RetainedRootLnam { fields: e.len() }
                    }
                }
            };
        let winner_slots = if form.scope == Scope::PartialFormList
            && form.winner.active_version() == Some(v.handle)
        {
            view.slots_at(row)
        } else {
            None
        };
        Self {
            coverage,
            entries,
            winner_slots,
        }
    }

    fn seek(&self, pos: &mut usize, end: usize) -> Option<Candidate<'a>> {
        while *pos < end {
            if let FieldEntryOwned::Known {
                path,
                framing,
                value: FieldValueOwned::FormIdRef(fact),
            } = &self.entries[*pos]
            {
                let leaf = path.leaf();
                if path.depth() == 1
                    && leaf.tag.0 == *b"LNAM"
                    && framing.tag == leaf.tag
                    && framing.data_span.len == 4
                {
                    return Some((leaf.occurrence, fact));
                }
            }
            *pos += 1;
        }
        None
    }
    fn empty(&self) -> ComparedCell {
        if matches!(self.coverage, CompareCoverage::RetainedRootLnam { .. }) {
            ComparedCell::Absent
        } else {
            ComparedCell::Unavailable
        }
    }

    fn cell(
        &self,
        candidate: Option<Candidate<'a>>,
        occurrence: u32,
        pos: &mut usize,
        view: &View,
        names: &[SharedName],
    ) -> Result<ComparedCell, Error> {
        let Some((_, fact)) = candidate.filter(|(n, _)| *n == occurrence) else {
            return Ok(self.empty());
        };
        let field_index = *pos;
        *pos += 1;
        let mapped_key = fact
            .stable_key()
            .map(|key| {
                let p = view
                    .registry()
                    .plugin_by_key(key.namespace())
                    .ok_or(Error::StaleHandle)?;
                Ok::<_, Error>((shared_plugin_name(names, p.idx), key.local().raw()))
            })
            .transpose()?;
        let raw = fact.raw_u32();
        let bound_target = self
            .winner_slots
            .map(|slots| {
                let target = slots
                    .get(occurrence as usize)
                    .filter(|s| s.raw == raw)
                    .map(|s| s.target)
                    .ok_or(Error::StaleHandle)?;
                let (namespace, local_id) = match target {
                    Target::Physical(v) => {
                        let reg = view.registry();
                        let version = reg.version(v).map_err(|_| Error::StaleHandle)?;
                        let entry = reg
                            .form(version.form_handle)
                            .map_err(|_| Error::StaleHandle)?;
                        (
                            shared_plugin_name(names, entry.namespace_idx),
                            entry.stable_key.local().raw(),
                        )
                    }
                    Target::Builtin(b) => (
                        crate::read_model::builtin_fallout4_namespace(),
                        b.numeric_id(),
                    ),
                };
                Ok::<_, Error>(ComparedBinding {
                    target,
                    namespace,
                    local_id,
                })
            })
            .transpose()?;
        Ok(ComparedCell::Present(ComparedLnam {
            field_index,
            raw,
            mapped_key,
            bound_target,
        }))
    }
}

fn differences(cells: &[ComparedCell; 2]) -> (EvidenceDifference, EvidenceDifference) {
    use ComparedCell::*;
    use EvidenceDifference::*;
    match cells {
        [Present(a), Present(b)] => (
            EvidenceDifference::of(a.raw, b.raw),
            match (&a.mapped_key, &b.mapped_key) {
                (Some(a), Some(b)) => EvidenceDifference::of(a, b),
                _ => Unknown,
            },
        ),
        [Absent, Present(_)] | [Present(_), Absent] => (Different, Different),
        _ => (Unknown, Unknown),
    }
}

impl Document {
    pub fn compare_form_versions(
        &self,
        revision: &DocumentRevision,
        source: &FormSelection,
        selectors: [VersionSelector; 2],
        limits: CompareLimits,
        cursor: Option<&VersionCompareCursor>,
    ) -> Result<VersionComparison, Error> {
        let ctx = self.incoming_context(revision)?;
        if !(1..=MAX_COMPARE_ROWS).contains(&limits.rows)
            || !(1..=MAX_COMPARE_FIELDS_PER_SIDE).contains(&limits.fields_per_side)
        {
            return Err(Error::InvalidQuery(format!("rows must be 1..={MAX_COMPARE_ROWS}; fields_per_side must be 1..={MAX_COMPARE_FIELDS_PER_SIDE}")));
        }
        if cursor.is_some_and(|c| !revision.matches(&c.revision)) {
            return Err(Error::StaleCursor);
        }
        let row = validate_selection_in_view(ctx.view, revision, source)?;
        let reg = ctx.view.registry();
        let form = reg.form(source.handle()).map_err(|_| Error::StaleHandle)?;
        let [a, b] = selectors;
        let versions = [resolve(reg, form, a)?, resolve(reg, form, b)?];
        let pair = versions.map(|v| v.handle);
        if cursor.is_some_and(|c| c.pair != pair) {
            return Err(Error::CursorFilterMismatch);
        }
        let streams = versions.map(|v| Stream::new(v, ctx.view, row));
        let mut budget = ResultBudget::new(MAX_RESULT_ALLOCATION_BYTES);
        budget.charge(size_of::<VersionComparison>())?;
        let mut side = |i: usize| -> Result<ComparedVersion, Error> {
            let v = versions[i];
            if let Some(edid) = v.editor_id() {
                let bytes = edid.raw_bytes().len();
                if bytes > MAX_COMPARE_EDID_BYTES {
                    return Err(Error::ResultBudgetExceeded {
                        requested_bytes: bytes,
                        budget_bytes: MAX_COMPARE_EDID_BYTES,
                    });
                }
            }
            Ok(ComparedVersion {
                metadata: inspect_version(
                    v,
                    ctx.view.forms()[row].winner,
                    ctx.plugin_names,
                    reg.active_plugin_idx(),
                    &mut budget,
                )?,
                fields_retained: v.retained_fields().is_some(),
                editor_id_count: v.editor_ids().len(),
                coverage: streams[i].coverage,
            })
        };
        let sides = [side(0)?, side(1)?];
        let [l, r] = versions;
        let first_editor_id = match (l.editor_id(), r.editor_id()) {
            (Some(a), Some(b)) => EvidenceDifference::of(a.raw_bytes(), b.raw_bytes()),
            _ if sides.iter().all(|s| {
                matches!(
                    s.metadata.editor_id,
                    ProvenEditorIdStatus::Proven(_)
                        | ProvenEditorIdStatus::Empty
                        | ProvenEditorIdStatus::Absent
                )
            }) =>
            {
                EvidenceDifference::of(l.editor_id().is_some(), r.editor_id().is_some())
            }
            _ => EvidenceDifference::Unknown,
        };
        let metadata = MetadataDifferences {
            contributing_plugin: l.plugin_idx != r.plugin_idx,
            record_type: l.record_type() != r.record_type(),
            internal_version: l.raw_header.internal_version != r.raw_header.internal_version,
            flags: l.raw_flags() != r.raw_flags(),
            parse_state: l.parse_state != r.parse_state,
            retention: sides[0].fields_retained != sides[1].fields_retained,
            first_editor_id,
        };
        let start_fields = cursor.map_or([0, 0], |c| c.fields);
        let mut pos = start_fields;
        let lengths = [streams[0].entries.len(), streams[1].entries.len()];
        let end = [0, 1].map(|i| {
            pos[i]
                .saturating_add(limits.fields_per_side)
                .min(lengths[i])
        });
        let capacity = limits.rows.min((end[0] - pos[0]) + (end[1] - pos[1]));
        budget.charge(capacity * size_of::<ComparedLnamRow>())?;
        let mut rows = Vec::with_capacity(capacity);
        while rows.len() < limits.rows {
            let candidates = [0, 1].map(|i| streams[i].seek(&mut pos[i], end[i]));
            if (0..2).any(|i| candidates[i].is_none() && pos[i] < lengths[i]) {
                break;
            }
            let Some(occurrence) = candidates.iter().flatten().map(|(n, _)| *n).min() else {
                break;
            };
            let mut cell = |i: usize| {
                streams[i].cell(
                    candidates[i],
                    occurrence,
                    &mut pos[i],
                    ctx.view,
                    ctx.plugin_names,
                )
            };
            let cells = [cell(0)?, cell(1)?];
            let (raw_difference, mapped_key_difference) = differences(&cells);
            rows.push(ComparedLnamRow {
                occurrence,
                cells,
                raw_difference,
                mapped_key_difference,
            });
        }
        let next_cursor = (pos != lengths).then(|| VersionCompareCursor {
            revision: revision.clone(),
            pair,
            fields: pos,
        });
        Ok(VersionComparison {
            source: source.clone(),
            total_versions: form.versions.len(),
            sides,
            differences: metadata,
            start_fields,
            next_fields: pos,
            rows,
            next_cursor,
            result_bytes: budget.used(),
        })
    }
}
