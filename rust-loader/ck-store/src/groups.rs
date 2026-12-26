use std::mem::size_of;

use ck_fields::BoundPluginContext;
use ck_format::{EndGroupEvent, GroupLabelKind};
use ck_keys::{RawResolution, StableFormKey};

use crate::builder::{ActiveGroupEntry, FormRegistryBuilder};
use crate::error::{RegistryError, RegistryErrorKind};
use crate::handle::GroupHandle;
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
        if frame.label_kind != frame.header.typed_label() {
            return Err(RegistryError::new(
                RegistryErrorKind::GroupNestingMismatch {
                    reason: "group frame label_kind contradicts header.typed_label()",
                },
            ));
        }

        let parent_target = match frame.label_kind {
            GroupLabelKind::ParentFormId(raw_u32) => {
                let Some(pf) = &frame.parent_form_id else {
                    return Err(RegistryError::new(
                        RegistryErrorKind::GroupNestingMismatch {
                            reason: "parent group frame missing parent_form_id",
                        },
                    ));
                };
                if pf.raw_u32() != raw_u32 || pf.source_slot != plugin.slot {
                    return Err(RegistryError::new(
                        RegistryErrorKind::GroupNestingMismatch {
                            reason: "parent group frame parent_form_id diverges from label or slot",
                        },
                    ));
                }
                let resolution = match &pf.resolution {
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
                        if let Some(sk) = pf.session_key {
                            if sk.generation() != self.session_generation {
                                return Err(RegistryError::new(
                                    RegistryErrorKind::SessionGenerationMismatch {
                                        expected: self.session_generation,
                                        actual: sk.generation(),
                                    },
                                ));
                            }
                        }
                        GroupParentResolution::Resolved {
                            stable_key: resolved.stable_key.clone(),
                            session_key: pf.session_key,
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

        let mut group_mem = (size_of::<GroupNode>() as u64)
            .saturating_add((size_of::<GroupHandle>() as u64) * 3)
            .saturating_add(size_of::<GroupChildItem>() as u64);
        if let Some(GroupParentRef {
            resolution: GroupParentResolution::Resolved { stable_key, .. },
            ..
        }) = &parent_target
        {
            if !self.child_groups_by_parent_key.contains_key(stable_key) {
                group_mem = group_mem
                    .saturating_add(size_of::<StableFormKey>() as u64)
                    .saturating_add(stable_key.namespace().raw_name().len() as u64)
                    .saturating_add(stable_key.namespace().canonical_name().len() as u64);
            }
        }
        self.memory.charge_total(group_mem)?;

        let stream_order = self.next_stream_order;
        self.next_stream_order = self.next_stream_order.saturating_add(1);
        let load_order_index = plugin.plan_index as u32;
        let file_order = self
            .active_plugin
            .as_ref()
            .expect("active")
            .group_file_order;
        let parent_target_for_index = parent_target.clone();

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

        if let Some(target) = parent_target_for_index {
            match target.resolution {
                GroupParentResolution::Resolved { stable_key, .. } => {
                    self.child_groups_by_parent_key
                        .entry(stable_key)
                        .or_default()
                        .push(handle);
                }
                GroupParentResolution::Null | GroupParentResolution::Unresolved(_) => {
                    self.unresolved_parent_groups.push(handle);
                }
            }
        }

        let active_mut = self.active_plugin.as_mut().expect("active");
        active_mut.group_file_order = active_mut.group_file_order.saturating_add(1);
        active_mut.group_stack.push(ActiveGroupEntry {
            handle,
            frame: frame.clone(),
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
        Ok(popped.handle)
    }
}
