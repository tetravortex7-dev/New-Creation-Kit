use crate::{Document, DocumentRevision, Error};
use ck_edit::{OwnFormError, OwnFormPlan};
use std::sync::Arc;

#[derive(Debug)]
pub struct OwnFormReservation {
    revision: DocumentRevision,
    lease: Arc<(u64, u64)>,
    plan: OwnFormPlan,
}

impl OwnFormReservation {
    pub fn plan(&self) -> &OwnFormPlan {
        &self.plan
    }
}

impl Document {
    pub fn reserve_own_form(
        &mut self,
        revision: &DocumentRevision,
    ) -> Result<OwnFormReservation, Error> {
        self.check_open_revision(revision)?;
        let key = (revision.generation(), revision.edit_sequence());
        if self.own_reservation.is_live(&key) {
            return Err(Error::OwnForm(OwnFormError::Reserved));
        }
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        state.verify_files()?;
        let records = state.view.registry().plugins();
        if state.pinned.len() != records.len() {
            return Err(Error::OwnForm(OwnFormError::SourceMismatch));
        }
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(records.len())
            .map_err(|_| Error::OwnForm(OwnFormError::Allocation))?;
        for record in records {
            let mut matches = state
                .pinned
                .iter()
                .filter(|p| p.name.as_bytes() == record.key.raw_name().as_bytes());
            let pinned = matches
                .next()
                .ok_or(Error::OwnForm(OwnFormError::SourceMismatch))?;
            if matches.next().is_some() {
                return Err(Error::OwnForm(OwnFormError::SourceMismatch));
            }
            inputs.push(pinned.as_session_plugin());
        }
        let plan = ck_edit::plan_own_form(&state.view, &inputs).map_err(Error::OwnForm)?;
        let lease = self.own_reservation.claim(key).map_err(Error::OwnForm)?;
        Ok(OwnFormReservation {
            revision: revision.clone(),
            lease,
            plan,
        })
    }

    pub fn validate_own_form(&self, ticket: &OwnFormReservation) -> Result<(), Error> {
        self.check_open_revision(&ticket.revision)?;
        if !self.own_reservation.owns(&ticket.lease) {
            return Err(Error::StaleRevision);
        }
        self.state.as_ref().ok_or(Error::NoDocument)?.verify_files()
    }

    pub fn cancel_own_form(
        &self,
        ticket: OwnFormReservation,
    ) -> Result<(), (Error, OwnFormReservation)> {
        if let Err(err) = self.validate_own_form(&ticket) {
            return Err((err, ticket));
        }
        drop(ticket);
        Ok(())
    }
}
