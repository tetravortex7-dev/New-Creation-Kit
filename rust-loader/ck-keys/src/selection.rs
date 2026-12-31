use std::collections::BTreeSet;

use ck_masters::{LoadOrderPlan, PluginExtension, PluginKey, PluginSlotClass, SelectionOrigin};

use crate::{FormNamespaceClass, KeyError, KeySession, LocalFormNumber, StableFormKey};

#[derive(Debug, Clone, Copy)]
pub struct CompleteFormOccupancy<'a> {
    pub active: &'a [StableFormKey],
    pub deleted: &'a [StableFormKey],
    pub reserved: &'a [StableFormKey],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreshFormError {
    Key(KeyError),
    NotEditableEsp,
    UnconfirmedRange,
    InvalidCursor { start: u32, min: u32, max: u32 },
    ForeignReservation(StableFormKey),
    DuplicateOccupancy(StableFormKey),
    Exhausted,
}

impl From<KeyError> for FreshFormError {
    fn from(error: KeyError) -> Self {
        Self::Key(error)
    }
}

pub(crate) fn editable_esp(plan: &LoadOrderPlan) -> Option<usize> {
    let index = plan.active_plan_index?;
    let plugin = plan.ordered_plugins.get(index)?;
    let role = plugin.role;
    let eligible = plan.active_plugin.as_ref() == Some(&plugin.key)
        && role.is_active
        && matches!(role.selection_origin, SelectionOrigin::Explicit { .. })
        && !role.is_base_master
        && !role.is_effective_master
        && role.slot_class == PluginSlotClass::Regular
        && plugin.key.extension() == PluginExtension::Esp
        && !plugin.header_flags.is_esm()
        && !plugin.header_flags.is_esl()
        && plan.ordered_plugins.iter().all(|other| {
            other.plan_index == index
                || (!other.role.is_active
                    && !other.masters.iter().any(|m| m.target_plan_index == index))
        });
    eligible.then_some(index)
}

pub fn propose_fresh_form_key(
    session: &KeySession,
    plugin: &PluginKey,
    start: u32,
    snapshot: CompleteFormOccupancy<'_>,
) -> Result<StableFormKey, FreshFormError> {
    let own = session.plugin_by_key(plugin)?;
    if session.editable_esp != Some(own.plan_index) {
        return Err(FreshFormError::NotEditableEsp);
    }
    let (min, max) = session
        .profile()
        .confirmed_allocatable_range(FormNamespaceClass::Regular)
        .ok_or(FreshFormError::UnconfirmedRange)?;
    let min = min.max(1);
    if !(min..=max).contains(&start) {
        return Err(FreshFormError::InvalidCursor { start, min, max });
    }

    let mut occupied = BTreeSet::new();
    for (entries, reservations) in [
        (snapshot.active, false),
        (snapshot.deleted, false),
        (snapshot.reserved, true),
    ] {
        for key in entries {
            let target = session.plugin_by_key(key.namespace())?;
            let local = key.local().raw();
            session.require_valid_local(local, target)?;
            if local == 0 {
                return Err(KeyError::LocalIdZeroNotAllowed {
                    target_plugin: Some(target.key.clone()),
                    target_class: target.slot.class(),
                }
                .into());
            }
            if target.plan_index != own.plan_index {
                if reservations {
                    return Err(FreshFormError::ForeignReservation(key.clone()));
                }
                if !own.master_plan_indices().contains(&target.plan_index) {
                    return Err(KeyError::TargetPluginNotInMasterTable {
                        source_plugin: own.key.clone(),
                        target_plugin: target.key.clone(),
                    }
                    .into());
                }
            }
            if !occupied.insert((target.plan_index, local)) {
                return Err(FreshFormError::DuplicateOccupancy(key.clone()));
            }
        }
    }

    let mut candidate = start;
    for &(_, local) in occupied.range((own.plan_index, start)..=(own.plan_index, max)) {
        if local != candidate {
            break;
        }
        candidate = candidate
            .checked_add(1)
            .filter(|&next| next <= max)
            .ok_or(FreshFormError::Exhausted)?;
    }
    Ok(StableFormKey::new(
        own.key.clone(),
        LocalFormNumber::from_regular_24(candidate)?,
    ))
}
