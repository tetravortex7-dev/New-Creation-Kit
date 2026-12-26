use std::mem::size_of;

use ck_fields::BoundPluginContext;
use ck_format::{EndGroupEvent, GroupLabelKind, FOURCC_GRUP, GROUP_HEADER_SIZE};
use ck_keys::{RawFormContext, RawResolution, StableFormKey};

use crate::builder::{ActiveGroupEntry, FormRegistryBuilder, HASH_BUCKET_OVERHEAD_BYTES};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::{GroupHandle, SlotTable};
use crate::input::plugin_key_heap_bytes;
use crate::types::{GroupChildItem, GroupNode, GroupParentRef, GroupParentResolution};

impl FormRegistryBuilder {
    pub(crate) fn push_begin_group_inner(
        &mut self,
        ctx: BoundPluginContext<'_>,
        frame: &ck_fields::GroupFrame,
    ) -> Result<GroupHandle, RegistryError> {
        let plugin_idx = self.verify_context(ctx)?;
        let active = self.require_active_plugin(plugin_idx)?;
        let plugin = &self.plugins[plugin_idx.as_usize()];
        let source_len = plugin.source_identity.byte_len();

        if !active.seen_tes4 {
            return Err(RegistryError::new(RegistryErrorKind::MissingTes4Record {
                plugin: plugin.key.clone(),
            }));
        }
        if active.group_stack.len() >= self.limits.max_group_depth {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupDepthLimitExceeded {
                    depth: active.group_stack.len().saturating_add(1),
                    limit: self.limits.max_group_depth,
                },
            ));
        }
        if self.groups.occupied_count() >= self.limits.max_groups {
            return Err(RegistryError::new(RegistryErrorKind::GroupLimitExceeded {
                count: self.groups.occupied_count().saturating_add(1),
                limit: self.limits.max_groups,
            }));
        }
        if frame.source_generation != plugin.source_identity.generation()
            || frame.source_instance != plugin.source_identity.instance_id()
        {
            return Err(RegistryError::new(
                RegistryErrorKind::SourceIdentityMismatch {
                    plugin: plugin.key.clone(),
                },
            ));
        }
        if frame.source_slot != plugin.slot {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame source_slot does not match active plugin",
                },
            ));
        }
        if frame.group_id != active.next_expected_group_id {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame group_id is not strictly sequential",
                },
            ));
        }

        let expected_depth = active.group_stack.len() as u32;
        let expected_parent_id = active.group_stack.last().map(|g| g.frame.group_id);
        let parent_group_handle = active.group_stack.last().map(|g| g.handle);
        if frame.depth != expected_depth || frame.parent_group_id != expected_parent_id {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame depth or parent_group_id does not match active stack",
                },
            ));
        }
        if frame.header_span.len != GROUP_HEADER_SIZE
            || u64::from(frame.header.size) < GROUP_HEADER_SIZE
            || frame.total_span.offset != frame.header_span.offset
            || frame.total_span.len != u64::from(frame.header.size)
        {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame header_span, total_span, or header.size is inconsistent",
                },
            ));
        }
        let body_start = frame
            .header_span
            .checked_end()
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        let frame_end = frame
            .total_span
            .checked_end()
            .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
        if frame_end > source_len {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame total_span exceeds source length",
                },
            ));
        }
        let (cur_cursor, cur_limit) = active.current_cursor_and_limit(source_len);
        if frame.total_span.offset != cur_cursor || frame_end > cur_limit {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame span is not contiguous within parent or file bounds",
                },
            ));
        }
        if frame.label_kind != frame.header.typed_label() {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame label_kind contradicts header.typed_label()",
                },
            ));
        }

        let resolver = ctx.resolver();
        let parent_target = match frame.label_kind {
            GroupLabelKind::ParentFormId(raw_u32) => {
                let Some(pf) = &frame.parent_form_id else {
                    return Err(RegistryError::new(
                        RegistryErrorKind::GroupNestingMismatch {
                            reason: "parent group frame missing parent_form_id",
                        },
                    ));
                };
                let label_offset = frame
                    .header_span
                    .offset
                    .checked_add(8)
                    .ok_or_else(|| RegistryError::new(RegistryErrorKind::OffsetOverflow))?;
                let raw_ctx = RawFormContext::field_reference(
                    Some(FOURCC_GRUP),
                    None,
                    None,
                    Some(label_offset),
                );
                let expected_raw = resolver.make_raw_id(raw_u32, raw_ctx);
                let expected_res = resolver.resolve_raw(&expected_raw)?;
                let expected_sk = match &expected_res {
                    RawResolution::Resolved(resolved) => {
                        Some(resolver.stable_to_session(&resolved.stable_key)?)
                    }
                    RawResolution::Null { .. } | RawResolution::Unresolved { .. } => None,
                };
                if pf.raw != expected_raw
                    || pf.source_slot != plugin.slot
                    || pf.resolution != expected_res
                    || pf.session_key != expected_sk
                {
                    return Err(RegistryError::new(
                        RegistryErrorKind::GroupNestingMismatch {
                            reason: "parent group frame parent_form_id contradicts resolver",
                        },
                    ));
                }
                let resolution = match &expected_res {
                    RawResolution::Resolved(resolved) => {
                        let Some(&ns_idx) = self.plugin_by_key.get(resolved.stable_key.namespace())
                        else {
                            return Err(RegistryError::new(
                                RegistryErrorKind::PluginBindingMismatch {
                                    plugin: Some(resolved.stable_key.namespace().clone()),
                                    reason: "group parent target namespace not in session",
                                },
                            ));
                        };
                        GroupParentResolution::Resolved {
                            stable_key: resolved.stable_key.clone(),
                            session_key: expected_sk,
                            namespace_idx: ns_idx,
                        }
                    }
                    RawResolution::Null { .. } => GroupParentResolution::Null,
                    RawResolution::Unresolved { status, .. } => {
                        GroupParentResolution::Unresolved(status.clone())
                    }
                };
                Some(GroupParentRef {
                    raw_u32,
                    resolution,
                })
            }
            _ => {
                if frame.parent_form_id.is_some() {
                    return Err(RegistryError::new(
                        RegistryErrorKind::GroupNestingMismatch {
                            reason: "non-parent group frame must not carry parent_form_id",
                        },
                    ));
                }
                None
            }
        };

        let mut group_mem = (SlotTable::<GroupNode>::slot_entry_size() as u64)
            .saturating_add((size_of::<GroupHandle>() as u64) * 2);
        if parent_group_handle.is_some() {
            group_mem = group_mem.saturating_add(size_of::<GroupChildItem>() as u64);
        } else {
            group_mem = group_mem.saturating_add(size_of::<GroupHandle>() as u64);
        }
        if let Some(target) = &parent_target {
            match &target.resolution {
                GroupParentResolution::Resolved { stable_key, .. } => {
                    group_mem = group_mem
                        .saturating_add(plugin_key_heap_bytes(stable_key.namespace()))
                        .saturating_add(size_of::<GroupHandle>() as u64);
                    if !self.child_groups_by_parent_key.contains_key(stable_key) {
                        group_mem = group_mem
                            .saturating_add(size_of::<(StableFormKey, Vec<GroupHandle>)>() as u64)
                            .saturating_add(HASH_BUCKET_OVERHEAD_BYTES)
                            .saturating_add(plugin_key_heap_bytes(stable_key.namespace()));
                    }
                }
                GroupParentResolution::Null | GroupParentResolution::Unresolved(_) => {
                    group_mem = group_mem.saturating_add(size_of::<GroupHandle>() as u64);
                }
            }
        }
        self.memory.charge_total(group_mem)?;

        self.groups_in_order.try_reserve(1).map_err(|_| {
            RegistryError::new(RegistryErrorKind::AllocationFailed {
                requested: self.groups_in_order.len().saturating_add(1),
            })
        })?;
        self.plugins[plugin_idx.as_usize()]
            .all_groups
            .try_reserve(1)
            .map_err(|_| {
                RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 })
            })?;
        if let Some(parent_h) = parent_group_handle {
            self.groups
                .get_mut(parent_h.into_raw())
                .expect("valid parent group")
                .children
                .try_reserve(1)
                .map_err(|_| {
                    RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 })
                })?;
        } else {
            self.plugins[plugin_idx.as_usize()]
                .root_groups
                .try_reserve(1)
                .map_err(|_| {
                    RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 })
                })?;
        }
        if let Some(target) = &parent_target {
            match &target.resolution {
                GroupParentResolution::Resolved { stable_key, .. } => {
                    if let Some(list) = self.child_groups_by_parent_key.get_mut(stable_key) {
                        list.try_reserve(1).map_err(|_| {
                            RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 })
                        })?;
                    } else {
                        self.child_groups_by_parent_key
                            .try_reserve(1)
                            .map_err(|_| {
                                RegistryError::new(RegistryErrorKind::AllocationFailed {
                                    requested: 1,
                                })
                            })?;
                    }
                }
                GroupParentResolution::Null | GroupParentResolution::Unresolved(_) => {
                    self.unresolved_parent_groups.try_reserve(1).map_err(|_| {
                        RegistryError::new(RegistryErrorKind::AllocationFailed { requested: 1 })
                    })?;
                }
            }
        }

        let stream_order = self.next_stream_order;
        self.next_stream_order = self.next_stream_order.saturating_add(1);
        let load_order_index = self.plugins[plugin_idx.as_usize()].plan_index as u32;
        let file_order = self
            .active_plugin
            .as_ref()
            .expect("active")
            .group_file_order;
        let parent_key_for_index = match &parent_target {
            Some(GroupParentRef {
                resolution: GroupParentResolution::Resolved { stable_key, .. },
                ..
            }) => Some(stable_key.clone()),
            _ => None,
        };
        let is_unresolved_parent = matches!(
            &parent_target,
            Some(GroupParentRef {
                resolution: GroupParentResolution::Null | GroupParentResolution::Unresolved(_),
                ..
            })
        );

        let raw_handle = self.groups.allocate_with_handle(|raw| GroupNode {
            handle: GroupHandle::from_raw(raw),
            plugin_idx,
            load_order_index,
            stream_order,
            file_order,
            group_id: frame.group_id,
            parent_group: parent_group_handle,
            depth: frame.depth,
            header_span: frame.header_span,
            total_span: frame.total_span,
            header: frame.header,
            label_kind: frame.label_kind,
            parent_target,
            children: Vec::new(),
        })?;
        let handle = GroupHandle::from_raw(raw_handle);

        self.groups_in_order.push(handle);
        let plugin_mut = &mut self.plugins[plugin_idx.as_usize()];
        plugin_mut.all_groups.push(handle);
        if let Some(parent_h) = parent_group_handle {
            let parent_node = self
                .groups
                .get_mut(parent_h.into_raw())
                .expect("valid parent group");
            parent_node.children.push(GroupChildItem::Group(handle));
        } else {
            plugin_mut.root_groups.push(handle);
        }

        if let Some(stable_key) = parent_key_for_index {
            self.child_groups_by_parent_key
                .entry(stable_key)
                .or_default()
                .push(handle);
        } else if is_unresolved_parent {
            self.unresolved_parent_groups.push(handle);
        }

        let active_mut = self.active_plugin.as_mut().expect("active");
        active_mut.group_file_order = active_mut.group_file_order.saturating_add(1);
        active_mut.next_expected_group_id = active_mut.next_expected_group_id.saturating_add(1);
        active_mut.next_expected_event_index =
            active_mut.next_expected_event_index.saturating_add(1);
        active_mut.group_stack.push(ActiveGroupEntry {
            handle,
            frame: frame.clone(),
            cursor: body_start,
            end_offset: frame_end,
        });

        Ok(handle)
    }

    pub(crate) fn push_end_group_inner(
        &mut self,
        ctx: BoundPluginContext<'_>,
        event: EndGroupEvent,
    ) -> Result<GroupHandle, RegistryError> {
        let plugin_idx = self.verify_context(ctx)?;
        let _ = self.require_active_plugin(plugin_idx)?;
        let active_mut = self.active_plugin.as_mut().expect("active");
        let Some(popped) = active_mut.group_stack.pop() else {
            return Err(RegistryError::new(RegistryErrorKind::GroupCloseMismatch {
                expected_group_id: None,
                actual_group_id: event.group_id,
            }));
        };
        if popped.frame.group_id != event.group_id {
            return Err(RegistryError::new(RegistryErrorKind::GroupCloseMismatch {
                expected_group_id: Some(popped.frame.group_id),
                actual_group_id: event.group_id,
            }));
        }
        if popped.frame.parent_group_id != event.parent_group_id
            || popped.frame.depth != event.depth
            || popped.frame.total_span != event.total_span
            || popped.frame.header != event.header
        {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "EndGroupEvent metadata contradicts matching BeginGroup frame",
                },
            ));
        }
        if popped.cursor != popped.end_offset {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group closed with unvisited trailing bytes",
                },
            ));
        }
        active_mut.advance_cursor(popped.end_offset);
        active_mut.next_expected_event_index =
            active_mut.next_expected_event_index.saturating_add(1);
        Ok(popped.handle)
    }
}
