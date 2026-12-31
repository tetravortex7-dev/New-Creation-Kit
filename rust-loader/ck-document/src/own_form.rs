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
        let inputs: Vec<_> = state.pinned.iter().map(|p| p.as_session_plugin()).collect();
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

    pub fn cancel_own_form(&self, ticket: OwnFormReservation) -> Result<(), Error> {
        self.validate_own_form(&ticket)
    }
}
