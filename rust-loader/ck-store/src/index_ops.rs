use std::collections::HashMap;
use std::mem::size_of;

use ck_format::FourCc;
use ck_keys::{NamespaceRelation, ProvenanceKind, SessionFormKey};

use crate::builder::{BuilderTypeBucket, FormRegistryBuilder, HASH_BUCKET_OVERHEAD_BYTES};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{FormHandle, GroupHandle, PluginIdx, VersionHandle};
use crate::input::ascii_fold_bytes;
use crate::types::{ContributionKind, FormTypeState, PluginIngestState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeFormInsert {
    Present,
    Primary,
    Secondary { first_conflict: bool },
}

#[derive(Clone, Copy)]
pub(crate) struct TypeIndexPlan {
    record_type: FourCc,
    bucket_idx: Option<usize>,
    insert: TypeFormInsert,
}

impl TypeIndexPlan {
    pub(crate) fn adds_secondary(self) -> bool {
        matches!(self.insert, TypeFormInsert::Secondary { .. })
    }

    pub(crate) fn memory_bytes(self) -> u64 {
        let bucket_bytes = if self.bucket_idx.is_none() {
            (size_of::<BuilderTypeBucket>() + size_of::<(FourCc, usize)>()) as u64
                + HASH_BUCKET_OVERHEAD_BYTES
        } else {
            0
        };
        let membership_bytes = match self.insert {
            TypeFormInsert::Present => 0,
            TypeFormInsert::Primary => size_of::<FormHandle>() as u64,
            TypeFormInsert::Secondary { first_conflict } => {
                (size_of::<FormHandle>() as u64) * 2
                    + HASH_BUCKET_OVERHEAD_BYTES
                    + (size_of::<FourCc>() as u64) * if first_conflict { 2 } else { 1 }
            }
        };
        bucket_bytes + membership_bytes
    }
}

impl FormRegistryBuilder {
    pub(crate) fn plan_type_index(
        &self,
        record_type: FourCc,
        existing_form: Option<FormHandle>,
    ) -> TypeIndexPlan {
        let bucket_idx = self.type_index.get(&record_type).copied();
        let insert = match existing_form {
            None => TypeFormInsert::Primary,
            Some(fh) => {
                let form = self.forms.get(fh.into_raw()).expect("valid form handle");
                let (first_type, first_conflict) = match &form.type_state {
                    FormTypeState::Uniform(first) => (*first, true),
                    FormTypeState::Conflicting { first_type, .. } => (*first_type, false),
                };
                if first_type == record_type
                    || bucket_idx
                        .is_some_and(|idx| self.type_buckets[idx].secondary_forms.contains(&fh))
                {
                    TypeFormInsert::Present
                } else {
                    TypeFormInsert::Secondary { first_conflict }
                }
            }
        };
        TypeIndexPlan {
            record_type,
            bucket_idx,
            insert,
        }
    }

    pub(crate) fn reserve_for_keyed_version(
        &mut self,
        plugin_idx: PluginIdx,
        existing_form_handle: Option<FormHandle>,
        session_key: SessionFormKey,
        parent_group: Option<GroupHandle>,
        type_plan: TypeIndexPlan,
        edid_count: usize,
    ) -> Result<usize, RegistryError> {
        let alloc_err = || RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 });
        self.version_order.try_reserve(1).map_err(|_| alloc_err())?;
        self.plugins[plugin_idx.as_usize()]
            .versions
            .try_reserve(1)
            .map_err(|_| alloc_err())?;
        if let Some(fh) = existing_form_handle {
            self.forms
                .get_mut(fh.into_raw())
                .expect("valid form")
                .versions
                .reserve_one(&mut self.memory, self.limits.max_versions_per_form)?;
        } else {
            self.form_build_meta
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
            self.form_order.try_reserve(1).map_err(|_| alloc_err())?;
            self.form_by_session_key.insert_new(
                session_key,
                self.form_order.len(),
                &mut self.memory,
            )?;
        }
        if let Some(pg) = parent_group {
            self.groups
                .get_mut(pg.into_raw())
                .expect("valid group")
                .children
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
        }
        let bucket_idx = match type_plan.bucket_idx {
            Some(idx) => idx,
            None => {
                self.type_buckets.try_reserve(1).map_err(|_| alloc_err())?;
                self.type_index.try_reserve(1).map_err(|_| alloc_err())?;
                let idx = self.type_buckets.len();
                self.type_buckets
                    .push(BuilderTypeBucket::new(type_plan.record_type));
                self.type_index.insert(type_plan.record_type, idx);
                idx
            }
        };
        let bucket = &mut self.type_buckets[bucket_idx];
        bucket.versions.try_reserve(1).map_err(|_| alloc_err())?;
        if type_plan.insert != TypeFormInsert::Present {
            bucket.forms.try_reserve(1).map_err(|_| alloc_err())?;
        }
        if type_plan.adds_secondary() {
            bucket
                .secondary_forms
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
        }
        if edid_count > 0 {
            self.edid_exact
                .try_reserve(edid_count)
                .map_err(|_| alloc_err())?;
            self.edid_ascii_ci
                .try_reserve(edid_count)
                .map_err(|_| alloc_err())?;
            self.empty_edid_versions
                .try_reserve(edid_count)
                .map_err(|_| alloc_err())?;
        }
        Ok(bucket_idx)
    }

    pub(crate) fn classify_contribution(
        &self,
        existing_form_handle: Option<FormHandle>,
        plugin_idx: PluginIdx,
        namespace_idx: PluginIdx,
        relation: NamespaceRelation,
    ) -> (ContributionKind, Option<PluginIdx>, ProvenanceKind) {
        if let Some(fh) = existing_form_handle {
            let meta = &self.form_build_meta[fh.slot_index() as usize];
            if meta.last_plugin_idx == plugin_idx {
                let form = self.forms.get(fh.into_raw()).expect("valid form handle");
                return (
                    ContributionKind::DuplicateInSamePlugin {
                        prior_in_plugin_count: meta.last_plugin_count,
                        first_in_plugin: meta.last_plugin_first_version,
                        base_relation: relation,
                    },
                    form.defining_plugin_idx,
                    meta.last_plugin_first_prov,
                );
            }
        }

        if relation == NamespaceRelation::SelfPlugin {
            return (
                ContributionKind::InitialOwnDefinition,
                Some(plugin_idx),
                ProvenanceKind::OwnDefinition,
            );
        }

        if let Some(fh) = existing_form_handle {
            let form = self.forms.get(fh.into_raw()).expect("valid form handle");
            if let Some(definer) = form.defining_plugin_idx {
                if definer == namespace_idx {
                    return (
                        ContributionKind::OverrideOfOwnDefinition,
                        Some(namespace_idx),
                        ProvenanceKind::ConfirmedOverride,
                    );
                }
                return (
                    ContributionKind::OverrideOfInjected { injector: definer },
                    Some(definer),
                    ProvenanceKind::ConfirmedInjection,
                );
            }
        }

        if self.plugins[namespace_idx.as_usize()].ingest_state == PluginIngestState::Completed {
            return (
                ContributionKind::InjectedDefinition,
                Some(plugin_idx),
                ProvenanceKind::ConfirmedInjection,
            );
        }

        (
            ContributionKind::UnverifiedForeignContribution,
            None,
            ProvenanceKind::TargetPresenceUnverified,
        )
    }

    pub(crate) fn index_version_type(
        &mut self,
        bucket_idx: usize,
        type_plan: TypeIndexPlan,
        version: VersionHandle,
        form: FormHandle,
    ) {
        let bucket = &mut self.type_buckets[bucket_idx];
        debug_assert_eq!(bucket.record_type, type_plan.record_type);
        bucket.versions.push(version);
        if type_plan.adds_secondary() {
            let inserted = bucket.secondary_forms.insert(form);
            debug_assert!(inserted);
        }
        if type_plan.insert != TypeFormInsert::Present {
            bucket.forms.push(form);
        }
    }
}

pub(crate) fn index_edid_text(
    edid_exact: &mut HashMap<Box<[u8]>, Vec<VersionHandle>>,
    edid_ascii_ci: &mut HashMap<Box<[u8]>, Vec<VersionHandle>>,
    empty_edid_versions: &mut Vec<VersionHandle>,
    text: &[u8],
    version: VersionHandle,
) -> Result<(), RegistryError> {
    let alloc_err = || RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 });
    if text.is_empty() {
        empty_edid_versions.push(version);
    }
    if let Some(list) = edid_exact.get_mut(text) {
        list.try_reserve(1).map_err(|_| alloc_err())?;
        list.push(version);
    } else {
        let mut key = Vec::new();
        key.try_reserve_exact(text.len()).map_err(|_| alloc_err())?;
        key.extend_from_slice(text);
        edid_exact.insert(key.into_boxed_slice(), vec![version]);
    }
    let mut inserted_ci = false;
    with_ascii_folded(text, |folded| {
        if let Some(list) = edid_ascii_ci.get_mut(folded) {
            if list.try_reserve(1).is_ok() {
                list.push(version);
                inserted_ci = true;
            }
        }
    });
    if !inserted_ci {
        if with_ascii_folded(text, |folded| edid_ascii_ci.contains_key(folded)) {
            return Err(alloc_err());
        }
        let mut folded = Vec::new();
        folded
            .try_reserve_exact(text.len())
            .map_err(|_| alloc_err())?;
        for &b in text {
            folded.push(b.to_ascii_lowercase());
        }
        edid_ascii_ci.insert(folded.into_boxed_slice(), vec![version]);
    }
    Ok(())
}

pub(crate) fn with_ascii_folded<R>(bytes: &[u8], f: impl FnOnce(&[u8]) -> R) -> R {
    if bytes.len() <= 128 {
        let mut buf = [0u8; 128];
        for (dst, &src) in buf[..bytes.len()].iter_mut().zip(bytes.iter()) {
            *dst = src.to_ascii_lowercase();
        }
        f(&buf[..bytes.len()])
    } else {
        let folded = ascii_fold_bytes(bytes);
        f(&folded)
    }
}
