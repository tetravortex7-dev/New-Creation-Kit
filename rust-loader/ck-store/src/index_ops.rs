use std::collections::HashMap;

use ck_format::FourCc;
use ck_keys::{NamespaceRelation, ProvenanceKind};

use crate::builder::{BuilderTypeBucket, FormRegistryBuilder};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{FormHandle, GroupHandle, PluginIdx, VersionHandle};
use crate::input::ascii_fold_bytes;
use crate::types::{ContributionKind, PluginIngestState};

impl FormRegistryBuilder {
    pub(crate) fn reserve_for_keyed_version(
        &mut self,
        plugin_idx: PluginIdx,
        existing_form_handle: Option<FormHandle>,
        parent_group: Option<GroupHandle>,
        type_bucket_exists: Option<usize>,
        edid_count: usize,
    ) -> Result<(), RegistryError> {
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
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
        } else {
            self.form_build_meta
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
            self.form_order.try_reserve(1).map_err(|_| alloc_err())?;
            self.form_by_stable_key
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
            self.form_by_session_key
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
        }
        if let Some(pg) = parent_group {
            self.groups
                .get_mut(pg.into_raw())
                .expect("valid group")
                .children
                .try_reserve(1)
                .map_err(|_| alloc_err())?;
        }
        if let Some(bidx) = type_bucket_exists {
            let bucket = &mut self.type_buckets[bidx];
            bucket.versions.try_reserve(1).map_err(|_| alloc_err())?;
            bucket.forms.try_reserve(1).map_err(|_| alloc_err())?;
            bucket.form_set.try_reserve(1).map_err(|_| alloc_err())?;
        } else {
            self.type_buckets.try_reserve(1).map_err(|_| alloc_err())?;
            self.type_index.try_reserve(1).map_err(|_| alloc_err())?;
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
        Ok(())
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
        record_type: FourCc,
        version: VersionHandle,
        form: FormHandle,
    ) {
        let bucket_idx = match self.type_index.get(&record_type).copied() {
            Some(idx) => idx,
            None => {
                let idx = self.type_buckets.len();
                self.type_buckets.push(BuilderTypeBucket::new(record_type));
                self.type_index.insert(record_type, idx);
                idx
            }
        };
        let bucket = &mut self.type_buckets[bucket_idx];
        bucket.versions.push(version);
        if bucket.form_set.insert(form) {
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
