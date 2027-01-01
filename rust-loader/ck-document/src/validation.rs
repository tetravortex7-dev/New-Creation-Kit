use crate::document::IncomingContext;
use crate::read_model::builtin_fallout4_namespace;
use crate::selection::{canonical_row_for_handle, shared_plugin_name, validate_selection_in_view};
use crate::{
    Document, DocumentRevision, Error, FormSelection, FourCc, Scope, SharedName, WinnerOutcome,
    MAX_OUTGOING_FIELDS_PER_CALL, MAX_OUTGOING_PAGE_SIZE,
};
use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned};
use ck_session::{Slot, Target};
use ck_store::VersionRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationSource {
    pub file: SharedName,
    pub record_seq: u64,
    pub header_offset: u64,
    pub raw_id: u32,
    pub kind: FourCc,
    pub internal_version: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationTarget {
    pub raw: u32,
    pub owner: SharedName,
    pub local_id: u32,
    pub physical: Option<ValidationSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedLnam {
    pub loaded: ValidationTarget,
    pub current: ValidationTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionValidation {
    CheckedLnam(Vec<ValidatedLnam>),
    NativeOnly,
    Inactive,
    Blocked,
    LimitExceeded { fields: usize, slots: usize },
    Inconsistent { slot: usize },
}

#[derive(Debug, Clone)]
pub struct FormValidation {
    pub selection: FormSelection,
    pub loaded_scope: Scope,
    pub source: Option<ValidationSource>,
    pub current: ProjectionValidation,
}

fn source(ctx: &IncomingContext<'_>, v: &VersionRecord) -> ValidationSource {
    ValidationSource {
        file: shared_plugin_name(ctx.plugin_names, v.plugin_idx),
        record_seq: v.record_seq,
        header_offset: v.header_span.offset,
        raw_id: v.raw_form_id(),
        kind: v.record_type(),
        internal_version: v.raw_header.internal_version,
    }
}

fn target(ctx: &IncomingContext<'_>, slot: Slot) -> Option<ValidationTarget> {
    let reg = ctx.view.registry();
    let (owner, local_id, physical) = match slot.target {
        Target::Builtin(b) => (builtin_fallout4_namespace(), b.numeric_id(), None),
        Target::Physical(handle) => {
            let version = reg.version(handle).ok()?;
            let row = canonical_row_for_handle(ctx.view, version.form_handle).ok()?;
            if ctx.view.forms()[row].winner.active_version() != Some(handle) {
                return None;
            }
            let entry = reg.form(version.form_handle).ok()?;
            (
                shared_plugin_name(ctx.plugin_names, entry.namespace_idx),
                entry.stable_key.local().raw(),
                Some(source(ctx, version)),
            )
        }
    };
    Some(ValidationTarget {
        raw: slot.raw,
        owner,
        local_id,
        physical,
    })
}

fn check_lnam(
    ctx: &IncomingContext<'_>,
    row: usize,
    v: &VersionRecord,
) -> Result<ProjectionValidation, Error> {
    use ProjectionValidation::*;
    let view = ctx.view;
    let reg = view.registry();
    let Some(RecordBodyOwned::Parsed { entries, .. }) = v.retained_fields().map(|f| &f.body) else {
        return Ok(Blocked);
    };
    let slots = view.slots_at(row).ok_or(Error::StaleHandle)?;
    if entries.len() > MAX_OUTGOING_FIELDS_PER_CALL || slots.len() > MAX_OUTGOING_PAGE_SIZE {
        return Ok(LimitExceeded {
            fields: entries.len(),
            slots: slots.len(),
        });
    }
    let key = &reg
        .form(v.form_handle)
        .map_err(|_| Error::StaleHandle)?
        .stable_key;
    let start = ctx
        .changes
        .partition_point(|c| &reg.form(c.form).expect("published change").stable_key < key);
    let mut changes = ctx.changes[start..]
        .iter()
        .take_while(|c| c.form == v.form_handle)
        .peekable();
    let mut checked = Vec::with_capacity(slots.len());
    for entry in entries.iter().filter(|e| e.framing().tag.0 == *b"LNAM") {
        let slot = checked.len();
        let bad = Inconsistent { slot };
        let Some(&base) = slots.get(slot) else {
            return Ok(bad);
        };
        let FieldEntryOwned::Known {
            value: FieldValueOwned::FormIdRef(fact),
            ..
        } = entry
        else {
            return Ok(bad);
        };
        if fact.raw.raw() != base.raw {
            return Ok(bad);
        }
        let current = if let Some(c) = changes.next_if(|c| c.index == slot) {
            if c.before != base
                || c.version != v.handle
                || c.file_offset != entry.framing().data_span.offset
            {
                return Ok(bad);
            }
            c.after
        } else {
            base
        };
        let (Some(loaded), Some(current)) = (target(ctx, base), target(ctx, current)) else {
            return Ok(bad);
        };
        checked.push(ValidatedLnam { loaded, current });
    }
    if checked.len() != slots.len() || changes.next().is_some() {
        return Ok(Inconsistent {
            slot: checked.len(),
        });
    }
    Ok(CheckedLnam(checked))
}

impl Document {
    pub fn validate_projection(
        &self,
        revision: &DocumentRevision,
        selection: &FormSelection,
    ) -> Result<FormValidation, Error> {
        let ctx = self.incoming_context(revision)?;
        let row = validate_selection_in_view(ctx.view, &ctx.revision, selection)?;
        let form = &ctx.view.forms()[row];
        let physical = match form.winner {
            WinnerOutcome::Deleted { tombstone, .. } => Some(tombstone),
            other => other.active_version(),
        }
        .map(|h| {
            ctx.view
                .registry()
                .version(h)
                .map_err(|_| Error::StaleHandle)
        })
        .transpose()?;
        let current = match form.scope {
            Scope::PartialFormList => check_lnam(&ctx, row, physical.ok_or(Error::StaleHandle)?)?,
            Scope::NativeOnly { .. } => ProjectionValidation::NativeOnly,
            Scope::Inactive => ProjectionValidation::Inactive,
            Scope::Blocked => ProjectionValidation::Blocked,
        };
        Ok(FormValidation {
            selection: selection.clone(),
            loaded_scope: form.scope,
            source: physical.map(|v| source(&ctx, v)),
            current,
        })
    }
}
