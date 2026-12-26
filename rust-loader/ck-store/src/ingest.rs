use std::mem::size_of;

use ck_fields::{BoundPluginContext, RecordFormIdFact, SpanSpace};
use ck_format::{FourCc, FOURCC_TES4};
use ck_keys::{NamespaceRelation, ProvenanceKind, RawResolution};

use crate::builder::{BuilderTypeBucket, FormRegistryBuilder};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{FormHandle, PluginIdx, UnkeyedRecordHandle, VersionHandle};
use crate::input::{ascii_fold_bytes, update_form_type_state, RecordFactsInput};
use crate::types::{
    ContributionKind, FormEntry, FormTypeState, GroupChildItem, PluginIngestState,
    Tes4RecordSummary, UnkeyedRecord, VersionRecord,
};

impl FormRegistryBuilder {
    pub(crate) fn push_record_inner(
        &mut self,
        ctx: BoundPluginContext<'_>,
        input: RecordFactsInput<'_>,
        file_event_index: u64,
    ) -> Result<(), RegistryError> {
        let plugin_idx = self.verify_context(ctx)?;
        let active = self.require_active_plugin(plugin_idx)?;
        let plugin = &self.plugins[plugin_idx.as_usize()];

        let header = input.header();
        let record_seq = input.record_seq();
        let attach = |err: RegistryError| err.with_record(record_seq, header.record_type);

        if input.plugin_key() != &plugin.key
            || input.source_slot() != plugin.slot
            || input.source_revision() != plugin.revision
            || input.file_localized() != plugin.file_localized
        {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: Some(plugin.key.clone()),
                    reason: "record facts metadata does not match active plugin",
                },
            )));
        }

        let (space_gen, space_inst) = match input.span_space() {
            SpanSpace::SourceFile {
                source_generation,
                source_instance,
            } => (source_generation, source_instance),
            SpanSpace::DecodedBody {
                source_generation,
                source_instance,
                record_seq: space_seq,
            } => {
                if space_seq != record_seq {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: Some(plugin.key.clone()),
                            reason: "decoded body span_space record_seq mismatch",
                        },
                    )));
                }
                (source_generation, source_instance)
            }
        };
        if space_gen != plugin.source_identity.generation()
            || space_inst != plugin.source_identity.instance_id()
        {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::SourceIdentityMismatch {
                    plugin: plugin.key.clone(),
                },
            )));
        }

        let gp = input.group_path();
        if gp.len() != active.group_stack.len() {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "record group_path depth does not match active group stack",
                },
            )));
        }
        for (expected, actual) in active.group_stack.iter().zip(gp.iter()) {
            if &expected.frame != actual {
                return Err(attach(RegistryError::new(
                    RegistryErrorKind::GroupNestingMismatch {
                        reason: "record group_path entry diverges from active physical group",
                    },
                )));
            }
        }
        let parent_group = active.group_stack.last().map(|g| g.handle);

        if !active.seen_tes4 {
            if record_seq != 0
                || header.record_type != FOURCC_TES4
                || !matches!(input.form_id(), RecordFormIdFact::FileHeader { .. })
                || !gp.is_empty()
            {
                return Err(attach(RegistryError::new(
                    RegistryErrorKind::MissingTes4Record {
                        plugin: plugin.key.clone(),
                    },
                )));
            }
            let hedr = input.hedr();
            let header_span = input.header_span();
            let payload_span = input.payload_span();
            let remap_safety = input.remap_safety();
            let retained_fields = input.into_retained(
                self.limits.field_retention,
                &mut self.materialize_budget,
                &mut self.memory,
            )?;
            let tes4_mem = size_of::<Tes4RecordSummary>() as u64;
            self.memory.charge_total(tes4_mem)?;
            self.plugins[plugin_idx.as_usize()].tes4 = Some(Tes4RecordSummary {
                record_seq,
                header_span,
                payload_span,
                header,
                hedr,
                remap_safety,
                retained_fields,
            });
            let active_mut = self.active_plugin.as_mut().expect("active");
            active_mut.seen_tes4 = true;
            active_mut.last_record_seq = 0;
            return Ok(());
        }

        if record_seq <= active.last_record_seq {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::RecordSequenceNotMonotonic {
                    plugin: plugin.key.clone(),
                    previous: active.last_record_seq,
                    actual: record_seq,
                },
            )));
        }
        if header.record_type == FOURCC_TES4 {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::DuplicateTes4Record {
                    plugin: plugin.key.clone(),
                    record_seq,
                },
            )));
        }

        let fact = match input.form_id() {
            RecordFormIdFact::FileHeader { .. } => {
                return Err(attach(RegistryError::new(
                    RegistryErrorKind::UnexpectedFileHeaderRecord {
                        plugin: plugin.key.clone(),
                        record_seq,
                        record_type: header.record_type,
                    },
                )));
            }
            RecordFormIdFact::Form(fact) => fact.clone(),
        };

        if fact.source_slot != plugin.slot || fact.raw.source_plugin() != &plugin.key {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: Some(plugin.key.clone()),
                    reason: "record FormIdFact source plugin or slot mismatch",
                },
            )));
        }

        let load_order_index = plugin.plan_index as u32;
        let header_span = input.header_span();
        let payload_span = input.payload_span();
        let is_compressed = input.is_compressed();
        let span_space = input.span_space();
        let parse_state = input.parse_state();
        let remap_safety = input.remap_safety();
        let editor_id = input.extract_editor_id();
        let stream_order = self.next_stream_order;

        match &fact.resolution {
            RawResolution::Resolved(resolved) => {
                let Some(session_key) = fact.session_key else {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: Some(plugin.key.clone()),
                            reason: "resolved record FormIdFact missing SessionFormKey",
                        },
                    )));
                };
                if session_key.generation() != self.session_generation {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::SessionGenerationMismatch {
                            expected: self.session_generation,
                            actual: session_key.generation(),
                        },
                    )));
                }
                let Some(&namespace_idx) = self.plugin_by_key.get(resolved.stable_key.namespace())
                else {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: Some(resolved.stable_key.namespace().clone()),
                            reason: "resolved record namespace plugin not in session",
                        },
                    )));
                };
                if resolved.target_class != self.plugins[namespace_idx.as_usize()].slot.class() {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::PluginBindingMismatch {
                            plugin: Some(resolved.stable_key.namespace().clone()),
                            reason: "resolved target_class contradicts session namespace class",
                        },
                    )));
                }
                if self.versions.occupied_count() >= self.limits.max_versions {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::VersionLimitExceeded {
                            count: self.versions.occupied_count().saturating_add(1),
                            limit: self.limits.max_versions,
                        },
                    )));
                }

                let existing_form_handle =
                    self.form_by_stable_key.get(&resolved.stable_key).copied();
                if let Some(fh) = existing_form_handle {
                    let existing_form = self.forms.get(fh.into_raw()).expect("valid form handle");
                    if existing_form.versions.len() >= self.limits.max_versions_per_form {
                        return Err(attach(RegistryError::new(
                            RegistryErrorKind::VersionsPerFormLimitExceeded {
                                count: existing_form.versions.len().saturating_add(1),
                                limit: self.limits.max_versions_per_form,
                            },
                        )));
                    }
                } else if self.forms.occupied_count() >= self.limits.max_forms {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::FormLimitExceeded {
                            count: self.forms.occupied_count().saturating_add(1),
                            limit: self.limits.max_forms,
                        },
                    )));
                }

                let mut version_mem = (size_of::<VersionRecord>() as u64)
                    .saturating_add((size_of::<VersionHandle>() as u64) * 4);
                if existing_form_handle.is_none() {
                    version_mem = version_mem
                        .saturating_add(size_of::<FormEntry>() as u64)
                        .saturating_add((size_of::<FormHandle>() as u64) * 3)
                        .saturating_add(resolved.stable_key.namespace().raw_name().len() as u64)
                        .saturating_add(
                            resolved.stable_key.namespace().canonical_name().len() as u64
                        );
                }
                if parent_group.is_some() {
                    version_mem = version_mem.saturating_add(size_of::<GroupChildItem>() as u64);
                }
                self.memory.charge_total(version_mem)?;

                if let Some(edid) = &editor_id {
                    let edid_raw_bytes = edid.raw_bytes().len() as u64;
                    let text = edid.text_bytes();
                    let extra_index = (text.len() as u64)
                        .saturating_mul(2)
                        .saturating_add((size_of::<VersionHandle>() as u64) * 2);
                    self.memory.charge_edid(edid_raw_bytes, extra_index)?;
                }

                let retained_fields = input
                    .into_retained(
                        self.limits.field_retention,
                        &mut self.materialize_budget,
                        &mut self.memory,
                    )
                    .map_err(attach)?;

                let (contribution_kind, defining_plugin_idx, provenance_kind) = self
                    .classify_contribution(
                        existing_form_handle,
                        plugin_idx,
                        namespace_idx,
                        resolved.relation,
                    );

                let form_handle = match existing_form_handle {
                    Some(fh) => {
                        let form = self
                            .forms
                            .get_mut(fh.into_raw())
                            .expect("valid form handle");
                        if form.defining_plugin_idx.is_none() && defining_plugin_idx.is_some() {
                            form.defining_plugin_idx = defining_plugin_idx;
                        }
                        update_form_type_state(&mut form.type_state, header.record_type);
                        fh
                    }
                    None => {
                        let stable_key_for_entry = resolved.stable_key.clone();
                        let target_class = resolved.target_class;
                        let raw_fh = self.forms.allocate_with_handle(|raw| FormEntry {
                            handle: FormHandle::from_raw(raw),
                            stable_key: stable_key_for_entry,
                            session_key,
                            namespace_idx,
                            target_class,
                            defining_plugin_idx,
                            type_state: FormTypeState::Uniform(header.record_type),
                            versions: Vec::new(),
                        })?;
                        let fh = FormHandle::from_raw(raw_fh);
                        self.form_order.push(fh);
                        self.form_by_stable_key
                            .insert(resolved.stable_key.clone(), fh);
                        self.form_by_session_key.insert(session_key, fh);
                        fh
                    }
                };

                let edid_for_index = editor_id.as_ref().map(|e| e.text_bytes().to_vec());

                let raw_vh = self.versions.allocate_with_handle(|raw| VersionRecord {
                    handle: VersionHandle::from_raw(raw),
                    form_handle,
                    plugin_idx,
                    load_order_index,
                    stream_order,
                    file_event_index,
                    record_seq,
                    raw_header: header,
                    header_span,
                    payload_span,
                    is_compressed,
                    span_space,
                    parent_group,
                    namespace_idx,
                    defining_plugin_idx,
                    relation: resolved.relation,
                    target_class: resolved.target_class,
                    provenance_kind,
                    contribution_kind,
                    parse_state,
                    remap_safety,
                    editor_id,
                    retained_fields,
                })?;
                let vh = VersionHandle::from_raw(raw_vh);

                self.version_order.push(vh);
                self.plugins[plugin_idx.as_usize()].versions.push(vh);
                let form_mut = self
                    .forms
                    .get_mut(form_handle.into_raw())
                    .expect("valid form handle");
                form_mut.versions.push(vh);

                if let Some(pg) = parent_group {
                    let group_node = self
                        .groups
                        .get_mut(pg.into_raw())
                        .expect("valid parent group");
                    group_node.children.push(GroupChildItem::Version(vh));
                }

                self.index_version_type(header.record_type, vh, form_handle);
                if let Some(text) = edid_for_index {
                    self.index_version_edid_text(&text, vh);
                }

                self.next_stream_order = self.next_stream_order.saturating_add(1);
                self.active_plugin.as_mut().expect("active").last_record_seq = record_seq;
                Ok(())
            }
            RawResolution::Null { .. } | RawResolution::Unresolved { .. } => {
                if self.unkeyed_records.occupied_count() >= self.limits.max_unkeyed_records {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::UnkeyedRecordLimitExceeded {
                            count: self.unkeyed_records.occupied_count().saturating_add(1),
                            limit: self.limits.max_unkeyed_records,
                        },
                    )));
                }
                let mut unkeyed_mem = (size_of::<UnkeyedRecord>() as u64)
                    .saturating_add((size_of::<UnkeyedRecordHandle>() as u64) * 2);
                if parent_group.is_some() {
                    unkeyed_mem = unkeyed_mem.saturating_add(size_of::<GroupChildItem>() as u64);
                }
                self.memory.charge_total(unkeyed_mem)?;
                if let Some(edid) = &editor_id {
                    self.memory.charge_edid(edid.raw_bytes().len() as u64, 0)?;
                }

                let retained_fields = input
                    .into_retained(
                        self.limits.field_retention,
                        &mut self.materialize_budget,
                        &mut self.memory,
                    )
                    .map_err(attach)?;

                let raw_uh = self
                    .unkeyed_records
                    .allocate_with_handle(|raw| UnkeyedRecord {
                        handle: UnkeyedRecordHandle::from_raw(raw),
                        plugin_idx,
                        load_order_index,
                        stream_order,
                        file_event_index,
                        record_seq,
                        raw_header: header,
                        header_span,
                        payload_span,
                        is_compressed,
                        span_space,
                        parent_group,
                        form_id_fact: fact,
                        parse_state,
                        remap_safety,
                        editor_id,
                        retained_fields,
                    })?;
                let uh = UnkeyedRecordHandle::from_raw(raw_uh);

                self.unkeyed_order.push(uh);
                self.plugins[plugin_idx.as_usize()].unkeyed_records.push(uh);
                if let Some(pg) = parent_group {
                    let group_node = self
                        .groups
                        .get_mut(pg.into_raw())
                        .expect("valid parent group");
                    group_node.children.push(GroupChildItem::UnkeyedRecord(uh));
                }

                self.next_stream_order = self.next_stream_order.saturating_add(1);
                self.active_plugin.as_mut().expect("active").last_record_seq = record_seq;
                Ok(())
            }
        }
    }

    fn classify_contribution(
        &self,
        existing_form_handle: Option<FormHandle>,
        plugin_idx: PluginIdx,
        namespace_idx: PluginIdx,
        relation: NamespaceRelation,
    ) -> (ContributionKind, Option<PluginIdx>, ProvenanceKind) {
        if let Some(fh) = existing_form_handle {
            let form = self.forms.get(fh.into_raw()).expect("valid form handle");
            let mut same_plugin_count: u32 = 0;
            let mut first_in_plugin: Option<VersionHandle> = None;
            let mut first_in_plugin_prov = ProvenanceKind::TargetPresenceUnverified;
            for &vh in &form.versions {
                let ver = self.versions.get(vh.into_raw()).expect("valid version");
                if ver.plugin_idx == plugin_idx {
                    if first_in_plugin.is_none() {
                        first_in_plugin = Some(vh);
                        first_in_plugin_prov = ver.provenance_kind;
                    }
                    same_plugin_count = same_plugin_count.saturating_add(1);
                }
            }
            if let Some(first_vh) = first_in_plugin {
                return (
                    ContributionKind::DuplicateInSamePlugin {
                        prior_in_plugin_count: same_plugin_count,
                        first_in_plugin: first_vh,
                        base_relation: relation,
                    },
                    form.defining_plugin_idx,
                    first_in_plugin_prov,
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

    fn index_version_type(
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

    fn index_version_edid_text(&mut self, text: &[u8], version: VersionHandle) {
        if text.is_empty() {
            self.empty_edid_versions.push(version);
        }
        if let Some(list) = self.edid_exact.get_mut(text) {
            list.push(version);
        } else {
            self.edid_exact
                .insert(text.to_vec().into_boxed_slice(), vec![version]);
        }
        let folded = ascii_fold_bytes(text);
        if let Some(list) = self.edid_ascii_ci.get_mut(folded.as_slice()) {
            list.push(version);
        } else {
            self.edid_ascii_ci
                .insert(folded.into_boxed_slice(), vec![version]);
        }
    }
}
