use crate::catalog::normalize_namespace_filter;
use crate::pending_changes::filtered_target_ref;
use crate::read_model::ResultBudget;
use crate::selection::{
    resolve_selection_by_handle, resolve_selection_by_key, validate_selection_in_view,
};
use crate::{
    Document, DocumentRevision, Error, FormHandle, FormSelection, FourCc, PendingTargetRef, Scope,
    SharedName, SlotTargetOrigin, WinnerOutcome, MAX_RESULT_ALLOCATION_BYTES,
};
use ck_fields::{RecordBodyOwned, SpanSpace};
use std::mem::size_of;

pub const MAX_OUTGOING_PAGE_SIZE: usize = 256;
pub const MAX_OUTGOING_FIELDS_PER_CALL: usize = 8192;

#[derive(Debug, Clone, Copy)]
pub enum OutgoingSource<'a> {
    Handle(FormHandle),
    Selection(&'a FormSelection),
    Selected,
    Key { namespace: &'a str, local_id: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutgoingFilter {
    pub target_namespace: Option<String>,
    pub target_origin: Option<SlotTargetOrigin>,
    pub target_type: Option<FourCc>,
}

#[derive(Debug, Clone)]
pub struct OutgoingQuery {
    pub filter: OutgoingFilter,
    pub page_size: usize,
    pub max_fields_scanned: usize,
}
impl Default for OutgoingQuery {
    fn default() -> Self {
        Self {
            filter: OutgoingFilter::default(),
            page_size: 100,
            max_fields_scanned: MAX_OUTGOING_FIELDS_PER_CALL,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OutgoingCursor {
    revision: DocumentRevision,
    source: FormHandle,
    filter: OutgoingFilter,
    field: usize,
    slot: usize,
    returned: usize,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum OutgoingScanStatus {
    CompleteProjectedLnam,
    Incomplete,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceOffset {
    SourceFile(u64),
    DecodedBody(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingReference {
    pub field_index: usize,
    pub slot_index: usize,
    pub offset: ReferenceOffset,
    pub original_raw: u32,
    pub is_modified: bool,
    pub target: PendingTargetRef,
}

#[derive(Debug, Clone)]
pub struct OutgoingReferencesPage {
    pub source: FormSelection,
    pub winner: WinnerOutcome,
    pub winner_plugin: Option<SharedName>,
    pub coverage: Scope,
    pub scan_status: OutgoingScanStatus,
    pub total_projected_slots: Option<usize>,
    pub start_field: usize,
    pub next_field: usize,
    pub start_slot: usize,
    pub next_slot: usize,
    pub cumulative_returned: usize,
    pub references: Vec<OutgoingReference>,
    pub next_cursor: Option<OutgoingCursor>,
    pub result_bytes: usize,
}

impl Document {
    pub fn outgoing_references(
        &self,
        revision: &DocumentRevision,
        source: OutgoingSource<'_>,
        query: &OutgoingQuery,
        cursor: Option<&OutgoingCursor>,
    ) -> Result<OutgoingReferencesPage, Error> {
        let ctx = self.incoming_context(revision)?;
        let reg = ctx.view.registry();
        if !(1..=MAX_OUTGOING_PAGE_SIZE).contains(&query.page_size)
            || !(1..=MAX_OUTGOING_FIELDS_PER_CALL).contains(&query.max_fields_scanned)
        {
            return Err(Error::InvalidQuery(format!("page_size must be 1..={MAX_OUTGOING_PAGE_SIZE}; max_fields_scanned must be 1..={MAX_OUTGOING_FIELDS_PER_CALL}")));
        }
        if query
            .filter
            .target_type
            .is_some_and(|t| !t.is_printable_ascii())
        {
            return Err(Error::InvalidQuery(
                "target_type must be four printable ASCII bytes".into(),
            ));
        }
        let filter = OutgoingFilter {
            target_namespace: query
                .filter
                .target_namespace
                .as_deref()
                .map(|s| normalize_namespace_filter(s, reg.name_policy()))
                .transpose()?,
            target_origin: query.filter.target_origin,
            target_type: query.filter.target_type,
        };
        if cursor.is_some_and(|c| !ctx.revision.matches(&c.revision)) {
            return Err(Error::StaleCursor);
        }
        let checked = |s: &FormSelection| -> Result<FormSelection, Error> {
            validate_selection_in_view(ctx.view, &ctx.revision, s)?;
            Ok(s.clone())
        };
        let source = match source {
            OutgoingSource::Handle(h) => {
                resolve_selection_by_handle(ctx.view, ctx.plugin_names, ctx.revision.clone(), h)
            }
            OutgoingSource::Key {
                namespace,
                local_id,
            } => resolve_selection_by_key(
                ctx.view,
                ctx.plugin_names,
                ctx.revision.clone(),
                namespace,
                local_id,
            ),
            OutgoingSource::Selection(s) => checked(s),
            OutgoingSource::Selected => checked(ctx.selected.ok_or(Error::NoSelection)?),
        }?;
        if cursor.is_some_and(|c| c.source != source.handle() || c.filter != filter) {
            return Err(Error::CursorFilterMismatch);
        }
        let row = source.canonical_row();
        let form = &ctx.view.forms()[row];
        let mut budget = ResultBudget::new(MAX_RESULT_ALLOCATION_BYTES);
        budget.charge(size_of::<OutgoingReferencesPage>())?;
        let (start_field, start_slot, returned) =
            cursor.map_or((0, 0, 0), |c| (c.field, c.slot, c.returned));
        let version = form
            .winner
            .active_version()
            .map(|v| reg.version(v).map_err(|_| Error::StaleHandle))
            .transpose()?;
        let mut page = OutgoingReferencesPage {
            source,
            winner: form.winner,
            winner_plugin: version
                .map(|v| crate::selection::shared_plugin_name(ctx.plugin_names, v.plugin_idx)),
            coverage: form.scope,
            scan_status: OutgoingScanStatus::Unavailable,
            total_projected_slots: None,
            start_field,
            next_field: start_field,
            start_slot,
            next_slot: start_slot,
            cumulative_returned: returned,
            references: Vec::new(),
            next_cursor: None,
            result_bytes: budget.used(),
        };
        if form.scope != Scope::PartialFormList {
            return Ok(page);
        }
        let version = version.ok_or(Error::StaleHandle)?;
        let Some(RecordBodyOwned::Parsed { entries, .. }) =
            version.retained_fields().map(|f| &f.body)
        else {
            return Err(Error::StaleHandle);
        };
        let slots = ctx.view.slots_at(row).ok_or(Error::StaleHandle)?;
        page.total_projected_slots = Some(slots.len());
        let source_key = &reg
            .form(form.handle)
            .map_err(|_| Error::StaleHandle)?
            .stable_key;
        let start_change = ctx.changes.partition_point(|c| {
            let entry = reg.form(c.form).expect("published change form");
            (&entry.stable_key, c.index) < (source_key, start_slot)
        });
        let mut changes = ctx.changes[start_change..].iter().peekable();
        let end = entries
            .len()
            .min(start_field.saturating_add(query.max_fields_scanned));
        let cap = query
            .page_size
            .min(end - start_field)
            .min(slots.len() - start_slot);
        for entry in &entries[start_field..end] {
            let field_index = page.next_field;
            page.next_field += 1;
            let frame = entry.framing();
            if frame.tag.0 != *b"LNAM" {
                continue;
            }
            let slot_index = page.next_slot;
            page.next_slot += 1;
            let original = slots.get(slot_index).ok_or(Error::StaleHandle)?;
            let changed = changes.next_if(|c| c.form == form.handle && c.index == slot_index);
            let effective = changed.map_or(*original, |c| c.after);
            let Some(target) = filtered_target_ref(
                ctx.view,
                ctx.plugin_names,
                effective,
                &mut budget,
                |origin, name, kind| {
                    filter.target_origin.is_none_or(|o| o == origin)
                        && filter.target_type.is_none_or(|t| t == kind)
                        && filter.target_namespace.as_deref().is_none_or(|n| n == name)
                },
            )?
            else {
                continue;
            };
            if page.references.is_empty() {
                budget.charge(cap * size_of::<OutgoingReference>())?;
                page.references.reserve_exact(cap);
            }
            let offset = match frame.space {
                SpanSpace::SourceFile { .. } => ReferenceOffset::SourceFile(frame.data_span.offset),
                SpanSpace::DecodedBody { .. } => {
                    ReferenceOffset::DecodedBody(frame.data_span.offset)
                }
            };
            page.references.push(OutgoingReference {
                field_index,
                slot_index,
                offset,
                original_raw: original.raw,
                is_modified: changed.is_some(),
                target,
            });
            if page.references.len() == query.page_size {
                break;
            }
        }
        page.cumulative_returned += page.references.len();
        page.scan_status = if page.next_field == entries.len() {
            OutgoingScanStatus::CompleteProjectedLnam
        } else {
            if let Some(ns) = &filter.target_namespace {
                budget.charge(ns.capacity())?;
            }
            page.next_cursor = Some(OutgoingCursor {
                revision: ctx.revision,
                source: form.handle,
                filter,
                field: page.next_field,
                slot: page.next_slot,
                returned: page.cumulative_returned,
            });
            OutgoingScanStatus::Incomplete
        };
        page.result_bytes = budget.used();
        Ok(page)
    }
}
