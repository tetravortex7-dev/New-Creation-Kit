use super::{Editor, Error, Revision};
use crate::glob_envelope::{GlobEnvelope, GROUP_HEADER, MAX_BYTES};
use ck_fields::{GlobCandidateError, FOURCC_GLOB};
use ck_io::{ByteSource, MemorySource, SourceGeneration};
use ck_keys::StableFormKey;
use ck_masters::SourceRevision;
use ck_session::{Plugin, Progress};
use ck_store::{FormHandle, FormRegistry};
use std::collections::HashMap;
use std::sync::Arc;
use CreateGlobError::*;

#[derive(Debug, PartialEq, Eq)]
pub enum CreateGlobError {
    Edit(Error),
    DraftNotClean,
    Reserved,
    SourceMismatch,
    UnsupportedPlugin,
    UnsupportedLayout,
    Binding,
    EditorIdCollision,
    FormIdCollision,
    Exhausted,
    Candidate(GlobCandidateError),
    Edid(ck_fields::GlobEdidError),
    Limit,
    Allocation,
    CounterExhausted,
    Verification,
    Session(ck_session::Error),
}

#[derive(Debug)]
pub struct GlobReservation<'a> {
    revision: Revision,
    lease: Arc<u64>,
    source_revision: SourceRevision,
    envelope: GlobEnvelope<'a>,
}

impl GlobReservation<'_> {
    pub fn output_len(&self) -> usize {
        self.envelope.output_len()
    }

    pub fn key(&self) -> &StableFormKey {
        self.envelope.key()
    }
}

#[derive(Debug)]
pub struct CreatedGlob {
    pub key: StableFormKey,
    pub form: FormHandle,
    pub source: MemorySource,
    pub source_revision: SourceRevision,
    pub revision: Revision,
}

impl Editor<'_> {
    pub fn reserve_glob<'a>(
        &mut self,
        revision: &Revision,
        source: &'a MemorySource,
        source_revision: SourceRevision,
        edid: &str,
        fltv: f32,
    ) -> Result<GlobReservation<'a>, CreateGlobError> {
        self.check(revision).map_err(Edit)?;
        if self.undo_depth() != 0 || self.change_count() != 0 {
            return Err(DraftNotClean);
        }
        if self.reservation.is_live(&revision.sequence()) {
            return Err(Reserved);
        }
        let reg = self.base.registry();
        if reg.plugins().len() != 1 {
            return Err(UnsupportedPlugin);
        }
        if !self._writer.is_standalone_memory() {
            return Err(SourceMismatch);
        }
        let envelope = GlobEnvelope::prepare(reg, source, source_revision, &[], edid, fltv)?;
        let lease = self
            .reservation
            .claim(revision.sequence())
            .map_err(|_| Reserved)?;
        Ok(GlobReservation {
            revision: revision.clone(),
            lease,
            source_revision,
            envelope,
        })
    }

    pub fn commit_glob(
        &mut self,
        ticket: GlobReservation<'_>,
    ) -> Result<CreatedGlob, CreateGlobError> {
        self.commit_glob_with_floor(ticket, SourceGeneration::new(0), SourceRevision(0))
    }

    pub fn commit_glob_with_floor(
        &mut self,
        ticket: GlobReservation<'_>,
        minimum_generation: SourceGeneration,
        minimum_revision: SourceRevision,
    ) -> Result<CreatedGlob, CreateGlobError> {
        self.check(&ticket.revision).map_err(Edit)?;
        if !self.reservation.owns(&ticket.lease) {
            return Err(Edit(Error::StaleRevision));
        }
        let sequence = self.next().map_err(Edit)?;
        let generation = ticket
            .envelope
            .source()
            .identity()
            .generation()
            .checked_next()
            .map_err(|_| CounterExhausted)?
            .max(minimum_generation);
        let source_revision = SourceRevision(
            ticket
                .source_revision
                .0
                .checked_add(1)
                .ok_or(CounterExhausted)?,
        )
        .max(minimum_revision);
        let rendered = ticket.envelope.render(MAX_BYTES)?;
        let source = MemorySource::from_vec(rendered.bytes, generation);
        let key = rendered.candidate.key;
        let plugin = Plugin {
            name: key.namespace().raw_name().as_bytes(),
            revision: Some(source_revision),
            active: true,
            source: &source,
        };
        let expected = self.base.forms().len() + 1;
        let mut rows = HashMap::new();
        rows.try_reserve(expected).map_err(|_| Allocation)?;
        let mut created = None;
        let mut failed = false;
        let view = self
            ._writer
            .load_observed(&[plugin], None, None, |event| {
                if matches!(event, Progress::Begin(ck_session::Phase::Publish)) && created.is_none()
                {
                    failed = true;
                    return false;
                }
                if let Progress::Validated(reg, reports) = event {
                    created = verify(
                        reg,
                        &key,
                        rendered.count,
                        &source,
                        &rendered.candidate.bytes[GROUP_HEADER..],
                    );
                    failed = reports.len() != expected
                        || !reports.iter().any(|r| {
                            Some(r.form) == created && r.winner.active_version().is_some()
                        });
                    if !failed {
                        rows.extend(reports.iter().enumerate().map(|(i, r)| (r.form, i)));
                        failed = rows.len() != expected;
                    }
                    return !failed;
                }
                true
            })
            .map_err(|e| if failed { Verification } else { Session(e) })?;
        self.rows = rows;
        self.base = view;
        self.revision.sequence = sequence;
        Ok(CreatedGlob {
            key,
            form: created.expect("validated before publication"),
            source,
            source_revision,
            revision: self.revision(),
        })
    }
}

fn verify(
    reg: &FormRegistry,
    key: &StableFormKey,
    count: u32,
    source: &MemorySource,
    record: &[u8],
) -> Option<FormHandle> {
    let [p] = reg.plugins() else { return None };
    let f = reg.form_by_stable_key(key)?;
    let [id] = f.versions.as_slice() else {
        return None;
    };
    let v = reg.version(*id).ok()?;
    let group = reg.group(v.parent_group?).ok()?;
    let raw = source
        .as_slice()
        .get(v.header_span.offset as usize..v.payload_span.checked_end()? as usize)?;
    (p.hedr.num_records == count
        && p.hedr.next_form_id == key.local().raw() + 1
        && p.versions.len() + p.all_groups.len() == count as usize
        && group.header.label == FOURCC_GLOB.0
        && group.header.group_type_raw == 0
        && v.record_type() == FOURCC_GLOB
        && raw == record)
        .then_some(f.handle)
}
