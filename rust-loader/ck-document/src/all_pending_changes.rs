use crate::catalog::normalize_namespace_filter;
use crate::creation::StructuralKind;
use crate::pending_changes::build_pending_slot_change;
use crate::read_model::ResultBudget;
use crate::{
    AvifChange, Document, DocumentRevision, Error, FormSelection, GlobChange, GmstChange,
    KywdChange, PendingSlotChange, DEFAULT_PENDING_CHANGES_PAGE_SIZE,
    MAX_PENDING_CHANGES_PAGE_SIZE, MAX_RESULT_ALLOCATION_BYTES,
};
use std::mem::size_of;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PendingScope {
    #[default]
    All,
    Flst,
    Glob,
    Kywd,
    Gmst,
    Avif,
    Fact,
    Misc,
}

#[derive(Debug, Clone)]
pub struct AllPendingChangesQuery {
    pub namespace: Option<String>,
    pub scope: PendingScope,
    pub page_size: usize,
}

impl Default for AllPendingChangesQuery {
    fn default() -> Self {
        Self {
            namespace: None,
            scope: PendingScope::All,
            page_size: DEFAULT_PENDING_CHANGES_PAGE_SIZE,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PendingChange {
    CreatedFlst {
        source: FormSelection,
        slot_count: usize,
    },
    FlstStructure {
        source: FormSelection,
        slot_count: usize,
    },
    KywdEdid {
        source: FormSelection,
    },
    MiscValue {
        source: FormSelection,
    },
    MiscEdid {
        source: FormSelection,
    },
    GlobEdid {
        source: FormSelection,
    },
    CreatedGlob {
        source: FormSelection,
        bits: u32,
    },
    Flst(Box<PendingSlotChange>),
    GlobFltv {
        source: FormSelection,
        change: GlobChange,
    },
    FactData {
        source: FormSelection,
        change: crate::FactChange,
    },
    Avif {
        source: FormSelection,
        change: AvifChange,
    },
    Kywd {
        source: FormSelection,
        change: KywdChange,
    },
    GmstData {
        source: FormSelection,
        change: GmstChange,
    },
}

#[derive(Debug, Clone)]
pub struct AllPendingChangesCursor {
    revision: DocumentRevision,
    namespace: Option<String>,
    scope: PendingScope,
    next_index: usize,
}

#[derive(Debug, Clone)]
pub struct AllPendingChangesPage {
    pub revision: DocumentRevision,
    pub total_changes: usize,
    pub matching_changes: usize,
    pub start_index: usize,
    pub next_index: usize,
    pub changes: Vec<PendingChange>,
    pub next_cursor: Option<AllPendingChangesCursor>,
    pub result_bytes: usize,
}

impl Document {
    pub fn all_pending_changes(
        &self,
        revision: &DocumentRevision,
        query: &AllPendingChangesQuery,
        cursor: Option<&AllPendingChangesCursor>,
    ) -> Result<AllPendingChangesPage, Error> {
        self.all_pending_changes_with_budget(revision, query, cursor, MAX_RESULT_ALLOCATION_BYTES)
    }

    pub(crate) fn all_pending_changes_with_budget(
        &self,
        revision: &DocumentRevision,
        query: &AllPendingChangesQuery,
        cursor: Option<&AllPendingChangesCursor>,
        budget_limit: usize,
    ) -> Result<AllPendingChangesPage, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let reg = state.view.registry();
        if !(1..=MAX_PENDING_CHANGES_PAGE_SIZE).contains(&query.page_size) {
            return Err(Error::InvalidQuery(format!(
                "page_size must be in 1..={MAX_PENDING_CHANGES_PAGE_SIZE}"
            )));
        }
        let namespace = query
            .namespace
            .as_deref()
            .map(|ns| normalize_namespace_filter(ns, reg.name_policy()))
            .transpose()?;
        let start_index = if let Some(c) = cursor {
            if !revision.matches(&c.revision) {
                return Err(Error::StaleCursor);
            }
            if c.namespace != namespace || c.scope != query.scope {
                return Err(Error::CursorFilterMismatch);
            }
            c.next_index
        } else {
            0
        };
        let slots = self.changes();
        let globs = self.glob_changes();
        let kywds = self.kywd_changes();
        let gmsts = self.gmst_changes();
        let created = state.history.created();
        let flst_structural = usize::from(state.history.has_flst_structural());
        let kywd_edid = usize::from(state.history.has_kywd_edid());
        let misc_changes = usize::from(state.history.has_misc_change());
        let flst_end = slots.len() + flst_structural;
        let glob_structural =
            state.history.structural_changes() - flst_structural - kywd_edid - misc_changes;
        let glob_end = flst_end + globs.len() + glob_structural;
        let kywd_end = glob_end + kywd_edid + kywds.len();
        let gmst_end = kywd_end + gmsts.len();
        let avifs = self.avif_changes();
        let avif_end = gmst_end + avifs.len();
        let facts = self.fact_changes();
        let fact_end = avif_end + facts.len();
        let total_changes = fact_end + misc_changes;
        let owner = created.map(|c| c.owner.as_str()).or_else(|| {
            reg.active_plugin_idx()
                .and_then(|idx| state.plugin_names.get(idx.as_usize()))
                .map(|name| name.as_str())
        });
        let range = if namespace.is_some() && namespace.as_deref() != owner {
            0..0
        } else {
            match query.scope {
                PendingScope::All => 0..total_changes,
                PendingScope::Flst => 0..flst_end,
                PendingScope::Glob => flst_end..glob_end,
                PendingScope::Kywd => glob_end..kywd_end,
                PendingScope::Gmst => kywd_end..gmst_end,
                PendingScope::Avif => gmst_end..avif_end,
                PendingScope::Fact => avif_end..fact_end,
                PendingScope::Misc => fact_end..total_changes,
            }
        };
        let matching_changes = range.len();
        let next_index = (start_index + query.page_size).min(matching_changes);
        let mut budget = ResultBudget::new(budget_limit);
        budget.charge(size_of::<AllPendingChangesPage>())?;
        let count = next_index - start_index;
        budget.charge(count * size_of::<PendingChange>())?;
        let mut changes = Vec::with_capacity(count);
        for i in range.start + start_index..range.start + next_index {
            let row = if i < slots.len() {
                budget.charge(size_of::<PendingSlotChange>())?;
                PendingChange::Flst(Box::new(build_pending_slot_change(
                    &state.view,
                    &state.plugin_names,
                    &slots[i],
                    &mut budget,
                )?))
            } else if let Some(c) = created {
                let local = if i == 0 {
                    c.local
                } else {
                    c.second_local.ok_or(Error::StaleHandle)?
                };
                let source = self.resolve_selection_by_key(revision, &c.owner, local)?;
                match c.kind {
                    StructuralKind::FlstCreate { slot_count } => {
                        PendingChange::CreatedFlst { source, slot_count }
                    }
                    StructuralKind::FlstEdit { slot_count } => {
                        PendingChange::FlstStructure { source, slot_count }
                    }
                    StructuralKind::KywdEdid => PendingChange::KywdEdid { source },
                    StructuralKind::MiscValue => PendingChange::MiscValue { source },
                    StructuralKind::MiscEdid => PendingChange::MiscEdid { source },
                    StructuralKind::GlobEdid => PendingChange::GlobEdid { source },
                    StructuralKind::GlobCreate => PendingChange::CreatedGlob {
                        source,
                        bits: c.bits,
                    },
                }
            } else if i < glob_end {
                let change = globs[i - slots.len()];
                PendingChange::GlobFltv {
                    source: self.resolve_selection_by_handle(revision, change.form)?,
                    change,
                }
            } else if i < kywd_end {
                let change = kywds[i - glob_end];
                PendingChange::Kywd {
                    source: self.resolve_selection_by_handle(revision, change.form)?,
                    change,
                }
            } else if i < gmst_end {
                let change = gmsts[i - kywd_end];
                PendingChange::GmstData {
                    source: self.resolve_selection_by_handle(revision, change.form)?,
                    change,
                }
            } else if i < avif_end {
                let change = avifs[i - gmst_end];
                PendingChange::Avif {
                    source: self.resolve_selection_by_handle(revision, change.form)?,
                    change,
                }
            } else {
                let change = facts[i - avif_end];
                PendingChange::FactData {
                    source: self.resolve_selection_by_handle(revision, change.form)?,
                    change,
                }
            };
            changes.push(row);
        }
        let next_cursor = if next_index < matching_changes {
            budget.charge(namespace.as_ref().map_or(0, String::capacity))?;
            Some(AllPendingChangesCursor {
                revision: revision.clone(),
                namespace,
                scope: query.scope,
                next_index,
            })
        } else {
            None
        };
        Ok(AllPendingChangesPage {
            revision: revision.clone(),
            total_changes,
            matching_changes,
            start_index,
            next_index,
            changes,
            next_cursor,
            result_bytes: budget.used(),
        })
    }
}
