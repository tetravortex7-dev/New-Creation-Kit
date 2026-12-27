#![forbid(unsafe_code)]

use ck_fields::{FieldEntryOwned, FieldPath, FieldValueOwned, RecordBodyOwned};
use ck_format::FourCc;
use ck_init::Target;
use ck_init::{InitOutcome, InitRow, FLST, FLST_VERSION, LNAM};
use ck_links::{LinkGraph, Resolution};
use ck_store::{FormHandle, HandleError, WinnerOutcome};
use ck_usage::{Error as UsageError, Gap, Identity, State, Usage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    PartialFormList,
    Blocked,
    Inactive,
    NativeOnly { kind: FourCc, version: u16 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum UsageEvidence {
    NotSupplied,
    NoIdentity,
    Unavailable(UsageError),
    Partial(Gap),
    KnownRows(usize),
    Deleted,
    Destroyed,
}

fn usage_evidence(usage: Option<&Usage>, form: FormHandle) -> UsageEvidence {
    let Some(usage) = usage else {
        return UsageEvidence::NotSupplied;
    };
    let Some(owner) = Identity::from_form(form) else {
        return UsageEvidence::NoIdentity;
    };
    match usage.state(owner) {
        Ok(State::Known(rows)) => UsageEvidence::KnownRows(rows.len()),
        Ok(State::Partial(gap)) => UsageEvidence::Partial(gap.clone()),
        Ok(State::Deleted) => UsageEvidence::Deleted,
        Ok(State::Destroyed) => UsageEvidence::Destroyed,
        Err(e) => UsageEvidence::Unavailable(e),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Diagnostic {
    InitMissing,
    WinnerChanged,
    UnexpectedProjection,
    InitDeferred,
    PartialCatalog,
    FieldsNotRetained,
    OpaqueBody,
    UnsupportedSlot(FieldPath),
    LinkDisagreement(FieldPath),
    Unbound {
        path: FieldPath,
        raw: u32,
        status: Resolution,
    },
    WrongRawId {
        index: usize,
        expected: u32,
        observed: u32,
    },
    WrongTarget(BindingChange),
    ForeignTarget {
        index: usize,
        observed: Target,
    },
    SlotCount {
        expected: usize,
        observed: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingChange {
    pub index: usize,
    pub raw_id: u32,
    pub previous: Target,
    pub replacement: Target,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FormReport {
    pub form: FormHandle,
    pub winner: WinnerOutcome,
    pub scope: Scope,
    pub diagnostics: Vec<Diagnostic>,
    pub usage: UsageEvidence,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Handle(HandleError),
    ExtraInitRows,
    InitOrder { at: usize },
    StalePlan,
}

impl From<HandleError> for Error {
    fn from(e: HandleError) -> Self {
        Self::Handle(e)
    }
}

fn inspect(
    graph: &LinkGraph<'_>,
    form: FormHandle,
    init: Option<&InitRow>,
    usage: Option<&Usage>,
) -> Result<FormReport, Error> {
    let winner = graph.row(form)?.winner;
    let mut row = FormReport {
        form,
        winner,
        scope: Scope::Blocked,
        diagnostics: Vec::new(),
        usage: usage_evidence(usage, form),
    };
    if init.is_some_and(|r| r.form != form) {
        return Err(Error::StalePlan);
    }
    let slots = match init {
        None => {
            row.diagnostics.push(Diagnostic::InitMissing);
            None
        }
        Some(r) if r.winner != winner => {
            row.diagnostics.push(Diagnostic::WinnerChanged);
            None
        }
        Some(InitRow {
            outcome: InitOutcome::PartialFormList(slots),
            ..
        }) => Some(slots),
        _ => None,
    };
    let Some(v) = winner.active_version() else {
        if slots.is_some() {
            row.diagnostics.push(Diagnostic::UnexpectedProjection);
        }
        row.scope = Scope::Inactive;
        return Ok(row);
    };
    let record = graph.registry().version(v)?;
    let (kind, version) = (record.record_type(), record.raw_header.internal_version);
    if (kind, version) != (FLST, FLST_VERSION) {
        if slots.is_some() {
            row.diagnostics.push(Diagnostic::UnexpectedProjection);
        }
        row.scope = Scope::NativeOnly { kind, version };
        return Ok(row);
    }
    if graph.catalog_is_partial() {
        row.diagnostics.push(Diagnostic::PartialCatalog);
        return Ok(row);
    }
    let Some(retained) = record.retained_fields() else {
        row.diagnostics.push(Diagnostic::FieldsNotRetained);
        return Ok(row);
    };
    let RecordBodyOwned::Parsed { entries, .. } = &retained.body else {
        row.diagnostics.push(Diagnostic::OpaqueBody);
        return Ok(row);
    };
    let mut links = graph
        .direct(form)?
        .iter()
        .filter(|link| link.path.leaf().tag == LNAM)
        .peekable();
    let mut count = 0;
    for entry in entries.iter().filter(|entry| entry.framing().tag == LNAM) {
        let path = entry.path();
        let index = count;
        count += 1;
        let link = links.next_if(|l| l.path == path);
        let FieldEntryOwned::Known {
            value: FieldValueOwned::FormIdRef(fact),
            ..
        } = entry
        else {
            while links.next_if(|l| l.path == path).is_some() {}
            row.diagnostics.push(Diagnostic::UnsupportedSlot(path));
            continue;
        };
        if path.depth() != 1 || path.leaf().tag != LNAM || path.leaf().occurrence as usize != index
        {
            while links.next_if(|l| l.path == path).is_some() {}
            row.diagnostics.push(Diagnostic::UnsupportedSlot(path));
            continue;
        }
        let Some(link) = link.filter(|l| {
            l.path == path && l.element.is_none() && std::ptr::eq(l.fact, fact) && l.source == v
        }) else {
            row.diagnostics.push(Diagnostic::LinkDisagreement(path));
            continue;
        };
        let raw = fact.raw.raw();
        let Some(target) = link.status.target() else {
            row.diagnostics.push(Diagnostic::Unbound {
                path,
                raw,
                status: link.status,
            });
            continue;
        };
        if let Some(slot) = slots.and_then(|ss| ss.get(index)) {
            if slot.raw_id != raw {
                row.diagnostics.push(Diagnostic::WrongRawId {
                    index,
                    expected: raw,
                    observed: slot.raw_id,
                });
            } else if slot.target != target
                && slot
                    .target
                    .physical()
                    .is_some_and(|v| graph.registry().version(v).is_err())
            {
                row.diagnostics.push(Diagnostic::ForeignTarget {
                    index,
                    observed: slot.target,
                });
            } else if slot.target != target {
                row.diagnostics.push(Diagnostic::WrongTarget(BindingChange {
                    index,
                    raw_id: raw,
                    previous: slot.target,
                    replacement: target,
                }));
            }
        }
    }
    for extra in links {
        row.diagnostics
            .push(Diagnostic::LinkDisagreement(extra.path));
    }
    if let Some(slots) = slots {
        if count != slots.len() {
            row.diagnostics.push(Diagnostic::SlotCount {
                expected: count,
                observed: slots.len(),
            });
        }
        if row.diagnostics.is_empty() {
            row.scope = Scope::PartialFormList;
        }
    } else if row.diagnostics.is_empty() {
        row.diagnostics.push(Diagnostic::InitDeferred);
    }
    Ok(row)
}

#[derive(Debug, PartialEq, Eq)]
pub struct FormRepair {
    pub form: FormHandle,
    pub row_index: usize,
    pub changes: Vec<BindingChange>,
}

pub struct RepairPlan<'g, 'r> {
    graph: &'g LinkGraph<'r>,
    groups: Vec<FormRepair>,
    init_len: usize,
}

pub struct Validation<'g, 'r> {
    pub catalog_is_partial: bool,
    pub init_is_complete: bool,
    pub forms: Vec<FormReport>,
    pub repair: RepairPlan<'g, 'r>,
}

fn repairable(row: &FormReport) -> bool {
    !row.diagnostics.is_empty()
        && row
            .diagnostics
            .iter()
            .all(|d| matches!(d, Diagnostic::WrongTarget(_)))
}

mod parallel;
pub use parallel::validate_with_workers;

fn inspect_index(
    graph: &LinkGraph<'_>,
    init: &[InitRow],
    usage: Option<&Usage>,
    i: usize,
    form: FormHandle,
    groups: &mut Vec<FormRepair>,
) -> Result<FormReport, Error> {
    if init.get(i).is_some_and(|row| row.form != form) {
        return Err(Error::InitOrder { at: i });
    }
    let row = inspect(graph, form, init.get(i), usage)?;
    if repairable(&row) {
        groups.push(FormRepair {
            form,
            row_index: i,
            changes: row
                .diagnostics
                .iter()
                .filter_map(|d| {
                    if let Diagnostic::WrongTarget(c) = d {
                        Some(*c)
                    } else {
                        None
                    }
                })
                .collect(),
        });
    }
    Ok(row)
}

pub fn validate<'g, 'r>(
    graph: &'g LinkGraph<'r>,
    init: &[InitRow],
    usage: Option<&Usage>,
) -> Result<Validation<'g, 'r>, Error> {
    let order = graph.registry().forms_in_canonical_key_order();
    if init.len() > order.len() {
        return Err(Error::ExtraInitRows);
    }
    let mut groups = Vec::new();
    let mut forms = Vec::with_capacity(order.len());
    for (i, &form) in order.iter().enumerate() {
        forms.push(inspect_index(graph, init, usage, i, form, &mut groups)?);
    }
    Ok(Validation {
        catalog_is_partial: graph.catalog_is_partial(),
        init_is_complete: init.len() == order.len(),
        forms,
        repair: RepairPlan {
            graph,
            groups,
            init_len: init.len(),
        },
    })
}

impl RepairPlan<'_, '_> {
    pub fn groups(&self) -> &[FormRepair] {
        &self.groups
    }

    pub fn apply(&self, init: &mut [InitRow]) -> Result<usize, Error> {
        if init.len() != self.init_len
            || init
                .iter()
                .zip(self.graph.registry().forms_in_canonical_key_order())
                .any(|(r, &f)| r.form != f)
        {
            return Err(Error::StalePlan);
        }
        for group in &self.groups {
            let src = init.get(group.row_index).ok_or(Error::StalePlan)?;
            let current = inspect(self.graph, group.form, Some(src), None)?;
            if current.scope == Scope::PartialFormList {
                continue;
            }
            if !repairable(&current) {
                return Err(Error::StalePlan);
            }
            for d in current.diagnostics {
                let Diagnostic::WrongTarget(change) = d else {
                    return Err(Error::StalePlan);
                };
                let Some(i) = group
                    .changes
                    .binary_search_by_key(&change.index, |x| x.index)
                    .ok()
                else {
                    return Err(Error::StalePlan);
                };
                if group.changes[i] != change {
                    return Err(Error::StalePlan);
                }
            }
        }
        let mut applied = 0;
        for group in &self.groups {
            let InitOutcome::PartialFormList(slots) = &mut init[group.row_index].outcome else {
                unreachable!()
            };
            for c in &group.changes {
                let slot = &mut slots[c.index];
                if slot.target != c.replacement {
                    slot.target = c.replacement;
                    applied += 1;
                }
            }
        }
        Ok(applied)
    }
}

#[cfg(test)]
mod parallel_tests;
