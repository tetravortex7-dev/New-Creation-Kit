use std::collections::HashMap;

use ck_format::HedrFields;
use ck_masters::{LoadOrderPlan, NamePolicyVersion, OrderProvenance, PluginKey, SourceRevision};

use crate::error::KeyError;
use crate::profile::{
    FormNamespaceClass, KeyProfile, LocalValidationOutcome, RuntimeEncodingPolicy,
    RuntimeOrderAuthority,
};
use crate::types::{
    FormProvenance, LocalFormNumber, MastTableVersion, NamespaceRelation, RawFormContext,
    RawFormId, RawFormRole, RawResolution, ResolvedFormRef, RuntimeFormId, SessionFormKey,
    SessionGeneration, SessionPluginSlot, StableFormKey, UnconfirmedRuleKind, UnresolvedStatus,
};
use crate::{
    DYNAMIC_RUNTIME_PREFIX, LIGHT_LOCAL_MAX, LIGHT_RUNTIME_PREFIX, MAX_PERSISTENT_MASTER_COUNT,
    REGULAR_LOCAL_MAX,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginNamespace {
    pub plan_index: usize,
    pub key: PluginKey,
    pub revision: Option<SourceRevision>,
    pub slot: SessionPluginSlot,
    pub hedr: HedrFields,
    pub mast_version: MastTableVersion,
    master_plan_indices: Vec<usize>,
}

impl PluginNamespace {
    pub fn master_count(&self) -> usize {
        self.master_plan_indices.len()
    }

    pub fn master_plan_indices(&self) -> &[usize] {
        &self.master_plan_indices
    }
}

#[derive(Debug, Clone)]
pub struct KeySession {
    generation: SessionGeneration,
    profile: KeyProfile,
    name_policy: NamePolicyVersion,
    plan_provenance: OrderProvenance,
    plugins: Vec<PluginNamespace>,
    by_key: HashMap<PluginKey, usize>,
    regular_slots: Vec<usize>,
    light_slots: Vec<usize>,
}

impl KeySession {
    pub fn build(
        plan: &LoadOrderPlan,
        generation: SessionGeneration,
        profile: KeyProfile,
    ) -> Result<Self, KeyError> {
        profile.validate()?;

        let plugin_count = plan.ordered_plugins.len();
        let declared_sum = plan
            .slot_counts
            .regular_count
            .checked_add(plan.slot_counts.light_count)
            .ok_or(KeyError::InvalidPlanStructure {
                reason: "slot_counts regular_count + light_count overflow",
            })?;
        if plan.slot_counts.total_count != plugin_count || declared_sum != plugin_count {
            return Err(KeyError::InvalidPlanStructure {
                reason: "slot_counts do not match ordered_plugins.len()",
            });
        }

        let max_regular_count = usize::from(profile.max_regular_slot) + 1;
        let max_light_count = usize::from(profile.max_light_slot) + 1;
        let mut actual_regular: usize = 0;
        let mut actual_light: usize = 0;

        for (expected_idx, resolved) in plan.ordered_plugins.iter().enumerate() {
            if resolved.plan_index != expected_idx {
                return Err(KeyError::InvalidPlanStructure {
                    reason: "ordered_plugins entry plan_index is not sequential",
                });
            }
            if resolved.key.policy() != plan.policy_name_version {
                return Err(KeyError::PolicyMismatch {
                    session_policy: plan.policy_name_version,
                    requested_policy: resolved.key.policy(),
                });
            }
            if resolved.masters.len() > MAX_PERSISTENT_MASTER_COUNT {
                return Err(KeyError::MasterTableExceedsRegularRange {
                    plugin: resolved.key.clone(),
                    master_count: resolved.masters.len(),
                    max_allowed: MAX_PERSISTENT_MASTER_COUNT,
                });
            }
            match FormNamespaceClass::from(resolved.role.slot_class) {
                FormNamespaceClass::Regular => actual_regular += 1,
                FormNamespaceClass::Light => actual_light += 1,
            }
        }

        if actual_regular != plan.slot_counts.regular_count
            || actual_light != plan.slot_counts.light_count
        {
            return Err(KeyError::InvalidPlanStructure {
                reason: "slot_counts regular/light totals do not match ordered_plugins",
            });
        }
        if actual_regular > max_regular_count {
            return Err(KeyError::RegularSlotLimitExceeded {
                count: actual_regular,
                max_slot: profile.max_regular_slot,
            });
        }
        if actual_light > max_light_count {
            return Err(KeyError::LightSlotLimitExceeded {
                count: actual_light,
                max_slot: profile.max_light_slot,
            });
        }

        let mut plugins = Vec::with_capacity(plugin_count);
        let mut by_key = HashMap::with_capacity(plugin_count);
        let mut regular_slots = Vec::with_capacity(actual_regular);
        let mut light_slots = Vec::with_capacity(actual_light);

        for (expected_idx, resolved) in plan.ordered_plugins.iter().enumerate() {
            if by_key.contains_key(&resolved.key) {
                return Err(KeyError::DuplicatePluginInPlan {
                    plugin: resolved.key.clone(),
                });
            }

            let class = FormNamespaceClass::from(resolved.role.slot_class);
            let slot_index = match class {
                FormNamespaceClass::Regular => {
                    let next = regular_slots.len();
                    regular_slots.push(expected_idx);
                    next as u16
                }
                FormNamespaceClass::Light => {
                    let next = light_slots.len();
                    light_slots.push(expected_idx);
                    next as u16
                }
            };

            let mast_version =
                MastTableVersion::from_resolved_plugin(plan.policy_name_version, resolved);
            by_key.insert(resolved.key.clone(), expected_idx);
            plugins.push(PluginNamespace {
                plan_index: expected_idx,
                key: resolved.key.clone(),
                revision: resolved.revision,
                slot: SessionPluginSlot::new(generation, class, slot_index),
                hedr: resolved.hedr,
                mast_version,
                master_plan_indices: Vec::new(),
            });
        }

        let mut seen_master: Vec<Option<(usize, usize)>> = vec![None; plugin_count];
        for (plan_idx, resolved) in plan.ordered_plugins.iter().enumerate() {
            let mut master_indices = Vec::with_capacity(resolved.masters.len());
            for (expected_mast_idx, mref) in resolved.masters.iter().enumerate() {
                if mref.mast_index != expected_mast_idx {
                    return Err(KeyError::InvalidPlanStructure {
                        reason: "master ref mast_index is not sequential",
                    });
                }
                if mref.target_plan_index >= plan_idx {
                    return Err(KeyError::InvalidPlanStructure {
                        reason: "master target_plan_index violates topological precedence",
                    });
                }
                let target_plugin = &plugins[mref.target_plan_index];
                if target_plugin.key != mref.target_key {
                    return Err(KeyError::InvalidPlanStructure {
                        reason: "master target_plan_index does not match target_key",
                    });
                }
                if let Some((seen_plan_idx, first_mast_index)) = seen_master[mref.target_plan_index]
                {
                    if seen_plan_idx == plan_idx {
                        return Err(KeyError::DuplicateMasterInPlan {
                            plugin: plugins[plan_idx].key.clone(),
                            master: target_plugin.key.clone(),
                            first_mast_index,
                            duplicate_mast_index: expected_mast_idx,
                        });
                    }
                }
                seen_master[mref.target_plan_index] = Some((plan_idx, expected_mast_idx));
                master_indices.push(mref.target_plan_index);
            }
            plugins[plan_idx].master_plan_indices = master_indices;
        }

        Ok(Self {
            generation,
            profile,
            name_policy: plan.policy_name_version,
            plan_provenance: plan.provenance,
            plugins,
            by_key,
            regular_slots,
            light_slots,
        })
    }

    pub const fn generation(&self) -> SessionGeneration {
        self.generation
    }

    pub const fn profile(&self) -> &KeyProfile {
        &self.profile
    }

    pub const fn name_policy(&self) -> NamePolicyVersion {
        self.name_policy
    }

    pub const fn plan_provenance(&self) -> OrderProvenance {
        self.plan_provenance
    }

    pub const fn runtime_authority(&self) -> RuntimeOrderAuthority {
        self.profile.runtime_authority(self.plan_provenance)
    }

    pub fn plugin_count(&self) -> usize {
        self.plugins.len()
    }

    pub fn regular_slot_count(&self) -> usize {
        self.regular_slots.len()
    }

    pub fn light_slot_count(&self) -> usize {
        self.light_slots.len()
    }

    pub fn plugins(&self) -> &[PluginNamespace] {
        &self.plugins
    }

    pub fn plugin_by_plan_index(&self, plan_index: usize) -> Option<&PluginNamespace> {
        self.plugins.get(plan_index)
    }

    pub fn plugin_by_key(&self, key: &PluginKey) -> Result<&PluginNamespace, KeyError> {
        let idx = self.lookup_plugin_index(key)?;
        Ok(&self.plugins[idx])
    }

    pub fn plugin_by_slot(&self, slot: SessionPluginSlot) -> Result<&PluginNamespace, KeyError> {
        self.check_generation(slot.generation())?;
        let idx = self.lookup_slot_plan_index(slot.class(), slot.slot_index())?;
        Ok(&self.plugins[idx])
    }

    pub fn plugin_slot(&self, key: &PluginKey) -> Result<SessionPluginSlot, KeyError> {
        Ok(self.plugin_by_key(key)?.slot)
    }

    pub fn plugin_resolver(&self, key: &PluginKey) -> Result<PluginKeyResolver<'_>, KeyError> {
        let idx = self.lookup_plugin_index(key)?;
        Ok(PluginKeyResolver {
            session: self,
            plugin_index: idx,
        })
    }

    pub fn plugin_resolver_by_plan_index(
        &self,
        plan_index: usize,
    ) -> Result<PluginKeyResolver<'_>, KeyError> {
        if plan_index >= self.plugins.len() {
            return Err(KeyError::InvalidPlanStructure {
                reason: "plugin plan_index out of range",
            });
        }
        Ok(PluginKeyResolver {
            session: self,
            plugin_index: plan_index,
        })
    }

    pub fn make_raw_id(
        &self,
        source_plugin: &PluginKey,
        raw: u32,
        context: RawFormContext,
    ) -> Result<RawFormId, KeyError> {
        let resolver = self.plugin_resolver(source_plugin)?;
        Ok(resolver.make_raw_id(raw, context))
    }

    pub fn resolve_raw(&self, raw_id: &RawFormId) -> Result<RawResolution, KeyError> {
        let source_idx = self.lookup_plugin_index(raw_id.source_plugin())?;
        self.validate_raw_context_for_plugin(source_idx, raw_id)?;
        self.resolve_in_plugin_index(source_idx, raw_id.clone())
    }

    pub fn encode_raw(
        &self,
        source_plugin: &PluginKey,
        stable_key: &StableFormKey,
        context: RawFormContext,
    ) -> Result<RawFormId, KeyError> {
        let resolver = self.plugin_resolver(source_plugin)?;
        resolver.encode_stable(stable_key, context)
    }

    pub fn stable_to_session(
        &self,
        stable_key: &StableFormKey,
    ) -> Result<SessionFormKey, KeyError> {
        let target_idx = self.lookup_plugin_index(stable_key.namespace())?;
        let target = &self.plugins[target_idx];
        let class = target.slot.class();
        self.require_valid_local(stable_key.local().raw(), target)?;
        Ok(SessionFormKey::from_parts(
            self.generation,
            class,
            target.slot.slot_index(),
            stable_key.local(),
        ))
    }

    pub fn session_to_stable_ref(
        &self,
        session_key: SessionFormKey,
    ) -> Result<(&PluginKey, LocalFormNumber), KeyError> {
        self.check_generation(session_key.generation())?;
        let target_idx =
            self.lookup_slot_plan_index(session_key.class(), session_key.slot_index())?;
        let target = &self.plugins[target_idx];
        self.require_valid_local(session_key.local().raw(), target)?;
        Ok((&target.key, session_key.local()))
    }

    pub fn session_to_stable(
        &self,
        session_key: SessionFormKey,
    ) -> Result<StableFormKey, KeyError> {
        let (key, local) = self.session_to_stable_ref(session_key)?;
        Ok(StableFormKey::new(key.clone(), local))
    }

    pub fn session_to_runtime(
        &self,
        session_key: SessionFormKey,
    ) -> Result<RuntimeFormId, KeyError> {
        self.check_generation(session_key.generation())?;
        self.require_runtime_authority(session_key.class())?;
        let target_idx =
            self.lookup_slot_plan_index(session_key.class(), session_key.slot_index())?;
        let target = &self.plugins[target_idx];
        let local_raw = session_key.local().raw();
        self.require_valid_local(local_raw, target)?;

        let encoded = match session_key.class() {
            FormNamespaceClass::Regular => {
                let slot = session_key.slot_index();
                if slot > self.profile.max_regular_slot {
                    return Err(KeyError::SlotOutOfRange {
                        class: FormNamespaceClass::Regular,
                        slot_index: slot,
                        available_count: self.regular_slots.len(),
                    });
                }
                ((slot as u32) << 24) | local_raw
            }
            FormNamespaceClass::Light => {
                let slot = session_key.slot_index();
                if slot > self.profile.max_light_slot {
                    return Err(KeyError::SlotOutOfRange {
                        class: FormNamespaceClass::Light,
                        slot_index: slot,
                        available_count: self.light_slots.len(),
                    });
                }
                ((LIGHT_RUNTIME_PREFIX as u32) << 24) | ((slot as u32) << 12) | local_raw
            }
        };

        if encoded == 0 {
            return Err(KeyError::NullRuntimeFormId);
        }

        Ok(RuntimeFormId::from_boundary_u32(self.generation, encoded))
    }

    pub fn runtime_to_session(
        &self,
        runtime_id: RuntimeFormId,
    ) -> Result<SessionFormKey, KeyError> {
        self.check_generation(runtime_id.generation())?;
        self.decode_runtime_u32(runtime_id.raw())
    }

    pub fn decode_runtime_u32(&self, raw: u32) -> Result<SessionFormKey, KeyError> {
        if self.plan_provenance != OrderProvenance::ValidatedSuppliedCkOrder {
            return Err(KeyError::StandaloneOrderNotRuntimeConfirmed);
        }
        if raw == 0 {
            return Err(KeyError::NullRuntimeFormId);
        }
        let high = (raw >> 24) as u8;
        if high == DYNAMIC_RUNTIME_PREFIX {
            return Err(KeyError::DynamicRuntimeFormIdNotPersistent { raw });
        }
        if high == LIGHT_RUNTIME_PREFIX {
            self.require_runtime_authority(FormNamespaceClass::Light)?;
            let slot_index = ((raw >> 12) & LIGHT_LOCAL_MAX) as u16;
            let local_raw = raw & LIGHT_LOCAL_MAX;
            let target_idx = self.lookup_slot_plan_index(FormNamespaceClass::Light, slot_index)?;
            let target = &self.plugins[target_idx];
            self.require_valid_local(local_raw, target)?;
            return Ok(SessionFormKey::from_parts(
                self.generation,
                FormNamespaceClass::Light,
                slot_index,
                LocalFormNumber::from_validated_unchecked(local_raw),
            ));
        }

        self.require_runtime_authority(FormNamespaceClass::Regular)?;
        let slot_index = u16::from(high);
        let local_raw = raw & REGULAR_LOCAL_MAX;
        let target_idx = self.lookup_slot_plan_index(FormNamespaceClass::Regular, slot_index)?;
        let target = &self.plugins[target_idx];
        self.require_valid_local(local_raw, target)?;
        Ok(SessionFormKey::from_parts(
            self.generation,
            FormNamespaceClass::Regular,
            slot_index,
            LocalFormNumber::from_validated_unchecked(local_raw),
        ))
    }

    pub fn stable_to_runtime(&self, stable_key: &StableFormKey) -> Result<RuntimeFormId, KeyError> {
        let session_key = self.stable_to_session(stable_key)?;
        self.session_to_runtime(session_key)
    }

    pub fn runtime_to_stable(&self, runtime_id: RuntimeFormId) -> Result<StableFormKey, KeyError> {
        let session_key = self.runtime_to_session(runtime_id)?;
        self.session_to_stable(session_key)
    }

    fn check_generation(&self, actual: SessionGeneration) -> Result<(), KeyError> {
        if actual != self.generation {
            return Err(KeyError::SessionGenerationMismatch {
                expected: self.generation,
                actual,
            });
        }
        Ok(())
    }

    fn lookup_plugin_index(&self, key: &PluginKey) -> Result<usize, KeyError> {
        if key.policy() != self.name_policy {
            return Err(KeyError::PolicyMismatch {
                session_policy: self.name_policy,
                requested_policy: key.policy(),
            });
        }
        self.by_key
            .get(key)
            .copied()
            .ok_or_else(|| KeyError::PluginNotInSession {
                plugin: key.clone(),
            })
    }

    fn lookup_slot_plan_index(
        &self,
        class: FormNamespaceClass,
        slot_index: u16,
    ) -> Result<usize, KeyError> {
        let table = match class {
            FormNamespaceClass::Regular => &self.regular_slots,
            FormNamespaceClass::Light => &self.light_slots,
        };
        table
            .get(usize::from(slot_index))
            .copied()
            .ok_or(KeyError::SlotOutOfRange {
                class,
                slot_index,
                available_count: table.len(),
            })
    }

    fn require_runtime_authority(&self, class: FormNamespaceClass) -> Result<(), KeyError> {
        if self.plan_provenance != OrderProvenance::ValidatedSuppliedCkOrder {
            return Err(KeyError::StandaloneOrderNotRuntimeConfirmed);
        }
        match (self.profile.runtime_encoding, class) {
            (RuntimeEncodingPolicy::ConfirmedRegularAndLightFe12, _) => Ok(()),
            (RuntimeEncodingPolicy::ConfirmedRegularOnly, FormNamespaceClass::Regular) => Ok(()),
            (policy, class) => Err(KeyError::UnconfirmedRuntimeEncoding { policy, class }),
        }
    }

    fn require_valid_local(
        &self,
        local_raw: u32,
        target: &PluginNamespace,
    ) -> Result<(), KeyError> {
        let class = target.slot.class();
        match self
            .profile
            .check_local_value(local_raw, class, Some(&target.key))?
        {
            LocalValidationOutcome::Valid => Ok(()),
            LocalValidationOutcome::PreserveZeroLocal => Err(KeyError::LocalIdZeroNotAllowed {
                target_plugin: Some(target.key.clone()),
                target_class: class,
            }),
            LocalValidationOutcome::UnconfirmedLightLowerBound { threshold } => {
                Err(KeyError::UnconfirmedLightLowerBound {
                    target_plugin: Some(target.key.clone()),
                    hedr_version_bits: Some(target.hedr.version_bits),
                    local_value: local_raw,
                    threshold,
                })
            }
        }
    }

    fn validate_raw_context_for_plugin(
        &self,
        source_idx: usize,
        raw_id: &RawFormId,
    ) -> Result<(), KeyError> {
        let source = &self.plugins[source_idx];
        if raw_id.source_plugin() != &source.key {
            return Err(KeyError::PluginNotInSession {
                plugin: raw_id.source_plugin().clone(),
            });
        }
        if raw_id.source_revision() != source.revision {
            return Err(KeyError::SourceRevisionMismatch {
                plugin: source.key.clone(),
                expected: source.revision,
                actual: raw_id.source_revision(),
            });
        }
        if raw_id.mast_version() != &source.mast_version {
            return Err(KeyError::MastTableMismatch {
                plugin: source.key.clone(),
                expected: source.mast_version.clone(),
                actual: raw_id.mast_version().clone(),
            });
        }
        Ok(())
    }

    fn resolve_in_plugin_index(
        &self,
        source_idx: usize,
        raw_id: RawFormId,
    ) -> Result<RawResolution, KeyError> {
        let source = &self.plugins[source_idx];
        let master_count = source.master_plan_indices.len();
        let raw_u32 = raw_id.raw();
        let high = raw_id.high_byte();

        match raw_id.context().role {
            RawFormRole::SpecialValue => {
                return Ok(RawResolution::Unresolved {
                    raw: raw_id,
                    status: UnresolvedStatus::SpecialContext,
                });
            }
            RawFormRole::AmbiguousOrUnknown => {
                return Ok(RawResolution::Unresolved {
                    raw: raw_id,
                    status: UnresolvedStatus::AmbiguousContext,
                });
            }
            RawFormRole::FlaggedAtypicalInjection => {
                return Ok(RawResolution::Unresolved {
                    raw: raw_id,
                    status: UnresolvedStatus::UnconfirmedInjection {
                        raw_index: high,
                        master_count,
                    },
                });
            }
            RawFormRole::RecordDefinition | RawFormRole::FieldReference => {}
        }

        if raw_u32 == 0 {
            return Ok(RawResolution::Null { raw: raw_id });
        }

        if high == DYNAMIC_RUNTIME_PREFIX {
            return Ok(RawResolution::Unresolved {
                raw: raw_id,
                status: UnresolvedStatus::DynamicOrTemporaryRange { high_byte: high },
            });
        }

        let high_usize = usize::from(high);
        if high == LIGHT_RUNTIME_PREFIX && high_usize > master_count {
            return Ok(RawResolution::Unresolved {
                raw: raw_id,
                status: UnresolvedStatus::ReservedLightRuntimePrefix {
                    high_byte: high,
                    master_count,
                },
            });
        }

        if high_usize > master_count {
            return Ok(RawResolution::Unresolved {
                raw: raw_id,
                status: UnresolvedStatus::MasterIndexOutOfRange {
                    raw_index: high,
                    master_count,
                },
            });
        }

        let (target_idx, relation) = if high_usize < master_count {
            (
                source.master_plan_indices[high_usize],
                NamespaceRelation::Master {
                    mast_index: high_usize,
                },
            )
        } else {
            (source_idx, NamespaceRelation::SelfPlugin)
        };

        let target = &self.plugins[target_idx];
        let target_class = target.slot.class();
        let raw_local = raw_id.low_24();

        match self
            .profile
            .check_local_value(raw_local, target_class, Some(&target.key))?
        {
            LocalValidationOutcome::PreserveZeroLocal => Ok(RawResolution::Unresolved {
                raw: raw_id,
                status: UnresolvedStatus::ZeroLocalInNonNullFormId {
                    target_plugin: target.key.clone(),
                    raw_index: high,
                },
            }),
            LocalValidationOutcome::UnconfirmedLightLowerBound { threshold } => {
                Ok(RawResolution::Unresolved {
                    raw: raw_id,
                    status: UnresolvedStatus::UnconfirmedRule {
                        reason: UnconfirmedRuleKind::LightLowerBound {
                            target_plugin: target.key.clone(),
                            target_hedr_version_bits: target.hedr.version_bits,
                            local_value: raw_local,
                            threshold,
                        },
                    },
                })
            }
            LocalValidationOutcome::Valid => {
                let local = LocalFormNumber::from_validated_unchecked(raw_local);
                let stable_key = StableFormKey::new(target.key.clone(), local);
                let provenance = match (raw_id.context().role, relation) {
                    (RawFormRole::RecordDefinition, NamespaceRelation::SelfPlugin) => {
                        FormProvenance::own_definition(source.key.clone())
                    }
                    (RawFormRole::FieldReference, NamespaceRelation::SelfPlugin) => {
                        FormProvenance::unverified_target(source.key.clone(), source.key.clone())
                    }
                    (_, NamespaceRelation::Master { .. }) => {
                        FormProvenance::unverified_target(target.key.clone(), source.key.clone())
                    }
                    _ => FormProvenance::unverified_target(target.key.clone(), source.key.clone()),
                };
                Ok(RawResolution::Resolved(ResolvedFormRef {
                    raw: raw_id,
                    stable_key,
                    target_class,
                    relation,
                    provenance,
                }))
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PluginKeyResolver<'a> {
    session: &'a KeySession,
    plugin_index: usize,
}

impl<'a> PluginKeyResolver<'a> {
    pub const fn session(&self) -> &'a KeySession {
        self.session
    }

    pub fn stable_to_session(
        &self,
        stable_key: &StableFormKey,
    ) -> Result<SessionFormKey, KeyError> {
        self.session.stable_to_session(stable_key)
    }

    pub fn plugin(&self) -> &'a PluginNamespace {
        &self.session.plugins[self.plugin_index]
    }

    pub fn make_raw_id(&self, raw: u32, context: RawFormContext) -> RawFormId {
        let plugin = self.plugin();
        RawFormId::new(
            raw,
            plugin.key.clone(),
            plugin.revision,
            plugin.mast_version.clone(),
            context,
        )
    }

    pub fn resolve_u32(
        &self,
        raw: u32,
        context: RawFormContext,
    ) -> Result<RawResolution, KeyError> {
        let raw_id = self.make_raw_id(raw, context);
        self.session
            .resolve_in_plugin_index(self.plugin_index, raw_id)
    }

    pub fn resolve_raw(&self, raw_id: &RawFormId) -> Result<RawResolution, KeyError> {
        self.session
            .validate_raw_context_for_plugin(self.plugin_index, raw_id)?;
        self.session
            .resolve_in_plugin_index(self.plugin_index, raw_id.clone())
    }

    pub fn encode_stable(
        &self,
        stable_key: &StableFormKey,
        context: RawFormContext,
    ) -> Result<RawFormId, KeyError> {
        if !matches!(
            context.role,
            RawFormRole::RecordDefinition | RawFormRole::FieldReference
        ) {
            return Err(KeyError::InvalidEncodeContext { role: context.role });
        }
        let source = self.plugin();
        if stable_key.namespace().policy() != self.session.name_policy {
            return Err(KeyError::PolicyMismatch {
                session_policy: self.session.name_policy,
                requested_policy: stable_key.namespace().policy(),
            });
        }

        let target_idx = self.session.lookup_plugin_index(stable_key.namespace())?;
        let target = &self.session.plugins[target_idx];
        self.session
            .require_valid_local(stable_key.local().raw(), target)?;

        let high_byte: u8 = if target_idx == self.plugin_index {
            source.master_plan_indices.len() as u8
        } else {
            let Some(mast_pos) = source
                .master_plan_indices
                .iter()
                .position(|&idx| idx == target_idx)
            else {
                return Err(KeyError::TargetPluginNotInMasterTable {
                    source_plugin: source.key.clone(),
                    target_plugin: target.key.clone(),
                });
            };
            mast_pos as u8
        };

        let raw = ((high_byte as u32) << 24) | stable_key.local().raw();
        if raw == 0 {
            return Err(KeyError::NullEncodedFormId);
        }
        Ok(self.make_raw_id(raw, context))
    }
}
