#![forbid(unsafe_code)]

use ck_fields::{
    Cardinality, FieldEntryOwned, FieldKind, FieldPath, FieldRule, FieldValueOwned,
    OrderConstraint, RecordBodyOwned, RecordSchema, SchemaCoverage, VersionSpec,
};
use ck_format::FourCc;
use ck_links::{LinkGraph, Resolution};
use ck_store::{FormHandle, HandleError, VersionHandle, WinnerOutcome};

pub const FLST: FourCc = FourCc(*b"FLST");
pub const LNAM: FourCc = FourCc(*b"LNAM");
pub const FLST_VERSION: u16 = 131;

pub fn flst_projection_schema() -> RecordSchema {
    RecordSchema::new(
        FLST,
        VersionSpec::Exact(FLST_VERSION),
        SchemaCoverage::Partial,
        vec![FieldRule::root(
            LNAM,
            FieldKind::FormIdRef,
            Cardinality::ZeroOrMore,
            OrderConstraint::Any,
        )],
    )
}

#[derive(Debug, PartialEq, Eq)]
pub struct ListSlot {
    pub raw_id: u32,
    pub target: VersionHandle,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitReason {
    Inactive(WinnerOutcome),
    NativeOnly {
        kind: FourCc,
        internal_version: u16,
    },
    PartialCatalog,
    FieldsNotRetained,
    OpaqueBody,
    UnsupportedSlot {
        path: FieldPath,
    },
    LinkMismatch {
        path: FieldPath,
    },
    Unbound {
        path: FieldPath,
        raw_id: u32,
        status: Resolution,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitOutcome {
    PartialFormList(Vec<ListSlot>),
    NotApplied(InitReason),
}

#[derive(Debug, PartialEq, Eq)]
pub struct InitRow {
    pub form: FormHandle,
    pub winner: WinnerOutcome,
    pub outcome: InitOutcome,
}

pub struct InitPlan<'g, 'r> {
    graph: &'g LinkGraph<'r>,
}

impl<'g, 'r> InitPlan<'g, 'r> {
    pub fn new(graph: &'g LinkGraph<'r>) -> Self {
        Self { graph }
    }

    pub fn order(&self) -> &[FormHandle] {
        self.graph.registry().forms_in_canonical_key_order()
    }

    pub fn prepare(&self, form: FormHandle) -> Result<InitRow, HandleError> {
        let winner = self.graph.row(form)?.winner;
        let outcome = if let Some(v) = winner.active_version() {
            let record = self.graph.registry().version(v)?;
            let kind = record.record_type();
            let internal_version = record.raw_header.internal_version;
            if kind != FLST || internal_version != FLST_VERSION {
                Err(InitReason::NativeOnly {
                    kind,
                    internal_version,
                })
            } else if self.graph.catalog_is_partial() {
                Err(InitReason::PartialCatalog)
            } else if let Some(fields) = record.retained_fields() {
                match &fields.body {
                    RecordBodyOwned::OpaqueRecord { .. } => Err(InitReason::OpaqueBody),
                    RecordBodyOwned::Parsed { entries, .. } => {
                        self.bind_slots(entries, self.graph.direct(form)?)
                    }
                }
            } else {
                Err(InitReason::FieldsNotRetained)
            }
        } else {
            Err(InitReason::Inactive(winner))
        };
        Ok(InitRow {
            form,
            winner,
            outcome: match outcome {
                Ok(slots) => InitOutcome::PartialFormList(slots),
                Err(reason) => InitOutcome::NotApplied(reason),
            },
        })
    }

    fn bind_slots(
        &self,
        entries: &[FieldEntryOwned],
        links: &[ck_links::Link<'_>],
    ) -> Result<Vec<ListSlot>, InitReason> {
        let mut links = links.iter().filter(|link| link.path.leaf().tag == LNAM);
        let mut slots = Vec::new();
        for entry in entries.iter().filter(|entry| entry.framing().tag == LNAM) {
            let path = entry.path();
            let FieldEntryOwned::Known {
                value: FieldValueOwned::FormIdRef(fact),
                ..
            } = entry
            else {
                return Err(InitReason::UnsupportedSlot { path });
            };
            if path.depth() != 1
                || path.leaf().tag != LNAM
                || path.leaf().occurrence as usize != slots.len()
            {
                return Err(InitReason::UnsupportedSlot { path });
            }
            let Some(link) = links.next() else {
                return Err(InitReason::LinkMismatch { path });
            };
            if link.path != path || link.element.is_some() || !std::ptr::eq(fact, link.fact) {
                return Err(InitReason::LinkMismatch { path });
            }
            let raw_id = fact.raw.raw();
            if let Resolution::Winner(WinnerOutcome::ActiveWinner { version, .. }) = link.status {
                slots.push(ListSlot {
                    raw_id,
                    target: version,
                });
            } else {
                return Err(InitReason::Unbound {
                    path,
                    raw_id,
                    status: link.status,
                });
            }
        }
        if let Some(extra) = links.next() {
            return Err(InitReason::LinkMismatch { path: extra.path });
        }
        Ok(slots)
    }

    pub fn start(self) -> InitExecution<'g, 'r> {
        InitExecution {
            plan: self,
            pending: None,
            rows: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Checked(FormHandle),
    AppliedProjection(FormHandle),
    Deferred(FormHandle),
}

pub struct InitExecution<'g, 'r> {
    plan: InitPlan<'g, 'r>,
    pending: Option<InitRow>,
    rows: Vec<InitRow>,
}

impl InitExecution<'_, '_> {
    pub fn rows(&self) -> &[InitRow] {
        &self.rows
    }

    pub fn pending(&self) -> Option<&InitRow> {
        self.pending.as_ref()
    }

    pub fn step(&mut self) -> Result<Option<Transition>, HandleError> {
        if let Some(row) = self.pending.take() {
            let transition = match row.outcome {
                InitOutcome::PartialFormList(_) => Transition::AppliedProjection(row.form),
                InitOutcome::NotApplied(_) => Transition::Deferred(row.form),
            };
            self.rows.push(row);
            return Ok(Some(transition));
        }
        let Some(&form) = self.plan.order().get(self.rows.len()) else {
            return Ok(None);
        };
        self.pending = Some(self.plan.prepare(form)?);
        Ok(Some(Transition::Checked(form)))
    }

    pub fn run(&mut self) -> Result<&[InitRow], HandleError> {
        self.rows
            .reserve_exact(self.plan.order().len() - self.rows.len());
        while self.step()?.is_some() {}
        Ok(self.rows())
    }
}
