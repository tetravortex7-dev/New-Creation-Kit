use std::mem::size_of;

use ck_fields::{BoundPluginContext, RecordFormIdFact, SpanSpace};
use ck_format::{FourCc, FOURCC_TES4, RECORD_HEADER_SIZE};
use ck_keys::{RawFormContext, RawResolution, SessionFormKey};

use crate::builder::{
    BuilderTypeBucket, FormBuildMeta, FormRegistryBuilder, HASH_BUCKET_OVERHEAD_BYTES,
};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{FormHandle, SlotTable, UnkeyedRecordHandle, VersionHandle};
use crate::index_ops::{index_edid_text, with_ascii_folded};
use crate::input::{
    form_id_fact_heap_bytes, plugin_key_heap_bytes, update_form_type_state, RecordFactsInput,
};
use crate::pipeline::VerifiedStreamRecord;
use crate::types::{
    FormEntry, FormTypeState, GroupChildItem, ProvenEditorId, Tes4RecordSummary, UnkeyedRecord,
    VersionRecord,
};

impl FormRegistryBuilder {
    pub(crate) fn push_record_inner(
        &mut self,
        ctx: BoundPluginContext<'_>,
        input: RecordFactsInput<'_>,
        file_event_index: u64,
    ) -> Result<(), RegistryError> {
        self.push_record(ctx, input, file_event_index, None)
    }

    pub(crate) fn push_verified_stream_record(
        &mut self,
        proof: VerifiedStreamRecord<'_>,
    ) -> Result<(), RegistryError> {
        let res = proof.into_parts(self).and_then(|(ctx, facts, seq, idx)| {
            self.push_record(ctx, RecordFactsInput::View(facts), seq, Some(idx))
        });
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    fn push_record(
        &mut self,
        ctx: BoundPluginContext<'_>,
        input: RecordFactsInput<'_>,
        file_event_index: u64,
        verified_idx: Option<crate::PluginIdx>,
    ) -> Result<(), RegistryError> {
        let plugin_idx = match verified_idx {
            Some(idx) => idx,
            None => self.verify_context(ctx)?,
        };
        let active = self.require_active_plugin(plugin_idx)?;
        let plugin = &self.plugins[plugin_idx.as_usize()];
        let source_len = plugin.source_identity.byte_len();

        let retention = if self.limits.compact_opaque_records && input.is_opaque() {
            crate::FieldRetentionPolicy::CompactProvenSummary
        } else {
            self.limits.field_retention
        };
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

        if file_event_index != active.next_expected_event_index {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::EventSequenceMismatch {
                    plugin: plugin.key.clone(),
                    expected: active.next_expected_event_index,
                    actual: file_event_index,
                },
            )));
        }

        if header.is_compressed() != input.is_compressed() {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::RecordSpanMismatch {
                    plugin: plugin.key.clone(),
                    reason: "is_compressed contradicts record header flags",
                },
            )));
        }

        let (space_gen, space_inst) = match (input.is_compressed(), input.span_space()) {
            (
                false,
                SpanSpace::SourceFile {
                    source_generation,
                    source_instance,
                },
            ) => (source_generation, source_instance),
            (
                true,
                SpanSpace::DecodedBody {
                    source_generation,
                    source_instance,
                    record_seq: space_seq,
                },
            ) => {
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
            _ => {
                return Err(attach(RegistryError::new(
                    RegistryErrorKind::RecordSpanMismatch {
                        plugin: plugin.key.clone(),
                        reason: "span_space kind contradicts compression flag",
                    },
                )));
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

        let header_span = input.header_span();
        let payload_span = input.payload_span();
        let source_space = input.source_space();
        let header_end = header_span
            .checked_end()
            .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
        let record_end = payload_span
            .checked_end()
            .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
        let (cur_cursor, cur_limit) = active.current_cursor_and_limit(source_len);
        if header_span.len != RECORD_HEADER_SIZE
            || payload_span.offset != header_end
            || payload_span.len != u64::from(header.data_size)
            || header_span.offset != cur_cursor
            || record_end > cur_limit
        {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::RecordSpanMismatch {
                    plugin: plugin.key.clone(),
                    reason: "record spans are malformed or not contiguous within bounds",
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
            let valid_tes4_form_id = match input.form_id() {
                RecordFormIdFact::FileHeader { raw } => *raw == header.form_id,
                RecordFormIdFact::Form(_) => false,
            };
            if record_seq != 0
                || header.record_type != FOURCC_TES4
                || !valid_tes4_form_id
                || !gp.is_empty()
            {
                return Err(attach(RegistryError::new(
                    RegistryErrorKind::MissingTes4Record {
                        plugin: plugin.key.clone(),
                    },
                )));
            }
            let hedr = input.hedr();
            let remap_safety = input.remap_safety();
            let est_retained = input.estimate_retained_bytes(retention).map_err(attach)?;
            if let Some(budget) = &self.retained_budget {
                budget.check_can_charge(
                    est_retained.0,
                    est_retained.1,
                    record_seq,
                    header.record_type,
                    payload_span.offset,
                    source_space,
                )?;
            }
            let retained_total = est_retained
                .0
                .checked_add(est_retained.1)
                .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
            let tes4_mem = (size_of::<Tes4RecordSummary>() as u64)
                .checked_add(retained_total)
                .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
            self.memory.charge_total(tes4_mem).map_err(attach)?;
            let (_, retained_fields) = input
                .into_edids_and_retained(
                    0,
                    retention,
                    &mut self.retained_budget,
                    &mut self.memory,
                    est_retained,
                )
                .map_err(attach)?;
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
            active_mut.next_expected_record_seq = 1;
            active_mut.next_expected_event_index =
                active_mut.next_expected_event_index.saturating_add(1);
            active_mut.advance_cursor(record_end);
            return Ok(());
        }

        if record_seq < active.next_expected_record_seq {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::RecordSequenceNotMonotonic {
                    plugin: plugin.key.clone(),
                    previous: active.next_expected_record_seq.saturating_sub(1),
                    actual: record_seq,
                },
            )));
        }
        if record_seq > active.next_expected_record_seq {
            return Err(attach(RegistryError::new(
                RegistryErrorKind::RecordSequenceGap {
                    plugin: plugin.key.clone(),
                    expected: active.next_expected_record_seq,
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

        let fact_ref = match input.form_id() {
            RecordFormIdFact::FileHeader { .. } => {
                return Err(attach(RegistryError::new(
                    RegistryErrorKind::UnexpectedFileHeaderRecord {
                        plugin: plugin.key.clone(),
                        record_seq,
                        record_type: header.record_type,
                    },
                )));
            }
            RecordFormIdFact::Form(fact) => fact,
        };

        let resolver = ctx.resolver();
        let expected_ctx =
            RawFormContext::record_definition(Some(header.record_type), Some(record_seq));
        let mismatch = || {
            attach(RegistryError::new(RegistryErrorKind::FormIdFactMismatch {
                plugin: plugin.key.clone(),
                reason: "record FormIdFact contradicts header form_id or session resolver",
            }))
        };
        let public_resolution = if verified_idx.is_some() {
            let ns = resolver.plugin();
            if fact_ref.source_slot != plugin.slot
                || fact_ref.raw.raw() != header.form_id
                || fact_ref.raw.context() != expected_ctx
                || fact_ref.raw.source_plugin() != &ns.key
                || fact_ref.raw.source_revision() != ns.revision
                || fact_ref.raw.mast_version() != &ns.mast_version
                || &fact_ref.raw != fact_ref.resolution.raw()
            {
                return Err(mismatch());
            }
            None
        } else {
            let expected_raw = resolver.make_raw_id(header.form_id, expected_ctx);
            let expected_resolution = resolver
                .resolve_raw(&expected_raw)
                .map_err(|e| attach(e.into()))?;
            let expected_session_key = match &expected_resolution {
                RawResolution::Resolved(resolved) => Some(
                    resolver
                        .stable_to_session(&resolved.stable_key)
                        .map_err(|e| attach(e.into()))?,
                ),
                RawResolution::Null { .. } | RawResolution::Unresolved { .. } => None,
            };
            if fact_ref.source_slot != plugin.slot
                || fact_ref.raw != expected_raw
                || fact_ref.resolution != expected_resolution
                || fact_ref.session_key != expected_session_key
            {
                return Err(mismatch());
            }
            Some(expected_resolution)
        };
        let expected_session_key = fact_ref.session_key;

        let load_order_index = plugin.plan_index as u32;
        let is_compressed = input.is_compressed();
        let span_space = input.span_space();
        let parse_state = input.parse_state();
        let remap_safety = input.remap_safety();
        let stream_order = self.next_stream_order;

        match public_resolution.as_ref().unwrap_or(&fact_ref.resolution) {
            RawResolution::Resolved(resolved) => {
                let session_key = expected_session_key.ok_or_else(mismatch)?;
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
                if session_key.plugin_slot() != self.plugins[namespace_idx.as_usize()].slot
                    || session_key.local() != resolved.stable_key.local()
                {
                    return Err(mismatch());
                }
                if self.versions.occupied_count() >= self.limits.max_versions {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::VersionLimitExceeded {
                            count: self.versions.occupied_count().saturating_add(1),
                            limit: self.limits.max_versions,
                        },
                    )));
                }

                let existing_form_handle = self.form_by_session_key.get(&session_key).copied();
                if let Some(fh) = existing_form_handle {
                    let existing_form = self.forms.get(fh.into_raw()).expect("valid form handle");
                    if existing_form.stable_key != resolved.stable_key
                        || existing_form.session_key != session_key
                        || existing_form.namespace_idx != namespace_idx
                        || existing_form.target_class != resolved.target_class
                    {
                        return Err(attach(RegistryError::new(
                            RegistryErrorKind::IndexConflict {
                                reason:
                                    "existing form entry diverges from stable/session key index",
                            },
                        )));
                    }
                    if existing_form.versions.len() >= self.limits.max_versions_per_form {
                        return Err(attach(RegistryError::new(
                            RegistryErrorKind::VersionsPerFormLimitExceeded {
                                count: existing_form.versions.len().saturating_add(1),
                                limit: self.limits.max_versions_per_form,
                            },
                        )));
                    }
                } else {
                    if self.forms.occupied_count() >= self.limits.max_forms {
                        return Err(attach(RegistryError::new(
                            RegistryErrorKind::FormLimitExceeded {
                                count: self.forms.occupied_count().saturating_add(1),
                                limit: self.limits.max_forms,
                            },
                        )));
                    }
                    if self.limits.max_versions_per_form == 0 {
                        return Err(attach(RegistryError::new(
                            RegistryErrorKind::VersionsPerFormLimitExceeded { count: 1, limit: 0 },
                        )));
                    }
                }

                let mut edid_raw_total: u64 = 0;
                let mut edid_index_extra: u64 = 0;
                let edid_count = input
                    .visit_validated_edids(|edid_idx, raw_bytes, text| {
                        edid_raw_total = edid_raw_total
                            .checked_add(raw_bytes.len() as u64)
                            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
                        edid_index_extra = edid_index_extra
                            .saturating_add((size_of::<VersionHandle>() as u64) * 2);
                        if text.is_empty() {
                            edid_index_extra =
                                edid_index_extra.saturating_add(size_of::<VersionHandle>() as u64);
                        }
                        if !self.edid_exact.contains_key(text)
                            && !input.edid_matches_earlier(edid_idx, text, false)
                        {
                            edid_index_extra = edid_index_extra
                                .saturating_add(size_of::<(Box<[u8]>, Vec<VersionHandle>)>() as u64)
                                .saturating_add(HASH_BUCKET_OVERHEAD_BYTES)
                                .saturating_add(text.len() as u64);
                        }
                        let folded_exists = with_ascii_folded(text, |folded| {
                            self.edid_ascii_ci.contains_key(folded)
                        });
                        if !folded_exists && !input.edid_matches_earlier(edid_idx, text, true) {
                            edid_index_extra = edid_index_extra
                                .saturating_add(size_of::<(Box<[u8]>, Vec<VersionHandle>)>() as u64)
                                .saturating_add(HASH_BUCKET_OVERHEAD_BYTES)
                                .saturating_add(text.len() as u64);
                        }
                        Ok(())
                    })
                    .map_err(attach)?;

                let est_retained = input.estimate_retained_bytes(retention).map_err(attach)?;
                if let Some(budget) = &self.retained_budget {
                    budget.check_can_charge(
                        est_retained.0,
                        est_retained.1,
                        record_seq,
                        header.record_type,
                        payload_span.offset,
                        source_space,
                    )?;
                }

                let type_bucket_exists = self.type_index.get(&header.record_type).copied();
                let mut version_mem = (SlotTable::<VersionRecord>::slot_entry_size() as u64)
                    .saturating_add((size_of::<VersionHandle>() as u64) * 3)
                    .saturating_add(
                        (edid_count as u64).saturating_mul(size_of::<ProvenEditorId>() as u64),
                    );
                if existing_form_handle.is_none() {
                    let ns_heap = plugin_key_heap_bytes(resolved.stable_key.namespace());
                    version_mem = version_mem
                        .saturating_add(SlotTable::<FormEntry>::slot_entry_size() as u64)
                        .saturating_add(size_of::<FormBuildMeta>() as u64)
                        .saturating_add(size_of::<FormHandle>() as u64)
                        .saturating_add(size_of::<(SessionFormKey, FormHandle)>() as u64)
                        .saturating_add(HASH_BUCKET_OVERHEAD_BYTES)
                        .saturating_add(ns_heap);
                }
                if type_bucket_exists.is_none() {
                    version_mem = version_mem
                        .saturating_add(size_of::<BuilderTypeBucket>() as u64)
                        .saturating_add(size_of::<(FourCc, usize)>() as u64)
                        .saturating_add(HASH_BUCKET_OVERHEAD_BYTES);
                }
                let needs_type_form_insert = match (type_bucket_exists, existing_form_handle) {
                    (Some(bidx), Some(fh)) => !self.type_buckets[bidx].form_set.contains(&fh),
                    _ => true,
                };
                if needs_type_form_insert {
                    version_mem = version_mem
                        .saturating_add((size_of::<FormHandle>() as u64) * 2)
                        .saturating_add(HASH_BUCKET_OVERHEAD_BYTES);
                }
                if parent_group.is_some() {
                    version_mem = version_mem.saturating_add(size_of::<GroupChildItem>() as u64);
                }
                let retained_total = est_retained
                    .0
                    .checked_add(est_retained.1)
                    .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
                let other_total = version_mem
                    .checked_add(retained_total)
                    .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
                self.memory
                    .charge_combined(other_total, edid_raw_total, edid_index_extra)
                    .map_err(attach)?;

                self.reserve_for_keyed_version(
                    plugin_idx,
                    existing_form_handle,
                    parent_group,
                    type_bucket_exists,
                    edid_count,
                )
                .map_err(attach)?;

                let relation = resolved.relation;
                let target_class = resolved.target_class;
                let stable_key_for_entry = existing_form_handle
                    .is_none()
                    .then(|| resolved.stable_key.clone());
                let (editor_ids, retained_fields) = input
                    .into_edids_and_retained(
                        edid_count,
                        retention,
                        &mut self.retained_budget,
                        &mut self.memory,
                        est_retained,
                    )
                    .map_err(attach)?;

                let (contribution_kind, defining_plugin_idx, provenance_kind) = self
                    .classify_contribution(
                        existing_form_handle,
                        plugin_idx,
                        namespace_idx,
                        relation,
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
                        let stable_key_for_entry = stable_key_for_entry.expect("new form key");
                        let raw_fh = self.forms.allocate_with_handle(|raw| FormEntry {
                            handle: FormHandle::from_raw(raw),
                            stable_key: stable_key_for_entry,
                            session_key,
                            namespace_idx,
                            target_class,
                            defining_plugin_idx,
                            type_state: FormTypeState::Uniform(header.record_type),
                            versions: crate::VersionChain::default(),
                        })?;
                        let fh = FormHandle::from_raw(raw_fh);
                        self.form_order.push(fh);
                        self.form_by_session_key.insert(session_key, fh);
                        fh
                    }
                };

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
                    relation,
                    target_class,
                    provenance_kind,
                    contribution_kind,
                    parse_state,
                    remap_safety,
                    editor_ids,
                    retained_fields,
                })?;
                let vh = VersionHandle::from_raw(raw_vh);

                if existing_form_handle.is_none() {
                    debug_assert_eq!(
                        form_handle.slot_index() as usize,
                        self.form_build_meta.len()
                    );
                    self.form_build_meta.push(FormBuildMeta {
                        last_plugin_idx: plugin_idx,
                        last_plugin_count: 1,
                        last_plugin_first_version: vh,
                        last_plugin_first_prov: provenance_kind,
                    });
                } else {
                    let meta = &mut self.form_build_meta[form_handle.slot_index() as usize];
                    if meta.last_plugin_idx == plugin_idx {
                        meta.last_plugin_count = meta.last_plugin_count.saturating_add(1);
                    } else {
                        meta.last_plugin_idx = plugin_idx;
                        meta.last_plugin_count = 1;
                        meta.last_plugin_first_version = vh;
                        meta.last_plugin_first_prov = provenance_kind;
                    }
                }

                self.version_order.push(vh);
                self.plugins[plugin_idx.as_usize()].versions.push(vh);
                let form_mut = self
                    .forms
                    .get_mut(form_handle.into_raw())
                    .expect("valid form handle");
                form_mut.versions.push_reserved(vh);

                if let Some(pg) = parent_group {
                    let group_node = self
                        .groups
                        .get_mut(pg.into_raw())
                        .expect("valid parent group");
                    group_node.children.push(GroupChildItem::Version(vh));
                }

                self.index_version_type(header.record_type, vh, form_handle);
                let stored_edids = &self
                    .versions
                    .get(vh.into_raw())
                    .expect("valid version")
                    .editor_ids;
                for edid in stored_edids {
                    index_edid_text(
                        &mut self.edid_exact,
                        &mut self.edid_ascii_ci,
                        &mut self.empty_edid_versions,
                        edid.text_bytes(),
                        vh,
                    )
                    .map_err(attach)?;
                }

                self.next_stream_order = self.next_stream_order.saturating_add(1);
                let active_mut = self.active_plugin.as_mut().expect("active");
                active_mut.next_expected_record_seq =
                    active_mut.next_expected_record_seq.saturating_add(1);
                active_mut.next_expected_event_index =
                    active_mut.next_expected_event_index.saturating_add(1);
                active_mut.advance_cursor(record_end);
                Ok(())
            }
            RawResolution::Null { .. } | RawResolution::Unresolved { .. } => {
                if expected_session_key.is_some() {
                    return Err(mismatch());
                }
                if self.unkeyed_records.occupied_count() >= self.limits.max_unkeyed_records {
                    return Err(attach(RegistryError::new(
                        RegistryErrorKind::UnkeyedRecordLimitExceeded {
                            count: self.unkeyed_records.occupied_count().saturating_add(1),
                            limit: self.limits.max_unkeyed_records,
                        },
                    )));
                }
                let mut edid_raw_total: u64 = 0;
                let edid_count = input
                    .visit_validated_edids(|_, raw_bytes, _| {
                        edid_raw_total = edid_raw_total
                            .checked_add(raw_bytes.len() as u64)
                            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
                        Ok(())
                    })
                    .map_err(attach)?;

                let est_retained = input.estimate_retained_bytes(retention).map_err(attach)?;
                if let Some(budget) = &self.retained_budget {
                    budget.check_can_charge(
                        est_retained.0,
                        est_retained.1,
                        record_seq,
                        header.record_type,
                        payload_span.offset,
                        source_space,
                    )?;
                }

                let mut unkeyed_mem = (SlotTable::<UnkeyedRecord>::slot_entry_size() as u64)
                    .saturating_add((size_of::<UnkeyedRecordHandle>() as u64) * 2)
                    .saturating_add(form_id_fact_heap_bytes(fact_ref))
                    .saturating_add(
                        (edid_count as u64).saturating_mul(size_of::<ProvenEditorId>() as u64),
                    );
                if parent_group.is_some() {
                    unkeyed_mem = unkeyed_mem.saturating_add(size_of::<GroupChildItem>() as u64);
                }
                let retained_total = est_retained
                    .0
                    .checked_add(est_retained.1)
                    .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
                let other_total = unkeyed_mem
                    .checked_add(retained_total)
                    .ok_or_else(|| attach(RegistryError::new(RegistryErrorKind::OffsetOverflow)))?;
                self.memory
                    .charge_combined(other_total, edid_raw_total, 0)
                    .map_err(attach)?;

                self.unkeyed_order.try_reserve(1).map_err(|_| {
                    attach(RegistryError::new(RegistryErrorKind::AllocationFailed {
                        requested: 1,
                    }))
                })?;
                self.plugins[plugin_idx.as_usize()]
                    .unkeyed_records
                    .try_reserve(1)
                    .map_err(|_| {
                        attach(RegistryError::new(RegistryErrorKind::AllocationFailed {
                            requested: 1,
                        }))
                    })?;
                if let Some(pg) = parent_group {
                    self.groups
                        .get_mut(pg.into_raw())
                        .expect("valid parent group")
                        .children
                        .try_reserve(1)
                        .map_err(|_| {
                            attach(RegistryError::new(RegistryErrorKind::AllocationFailed {
                                requested: 1,
                            }))
                        })?;
                }

                let fact_owned = fact_ref.clone();
                let (editor_ids, retained_fields) = input
                    .into_edids_and_retained(
                        edid_count,
                        retention,
                        &mut self.retained_budget,
                        &mut self.memory,
                        est_retained,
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
                        form_id_fact: fact_owned,
                        parse_state,
                        remap_safety,
                        editor_ids,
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
                let active_mut = self.active_plugin.as_mut().expect("active");
                active_mut.next_expected_record_seq =
                    active_mut.next_expected_record_seq.saturating_add(1);
                active_mut.next_expected_event_index =
                    active_mut.next_expected_event_index.saturating_add(1);
                active_mut.advance_cursor(record_end);
                Ok(())
            }
        }
    }
}
