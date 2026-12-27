use ck_fields::{
    run_prep_fields_with_session, BoundPluginContext, ExtractLimits, FieldStreamEvent,
    PluginPrepBinding, PrepFieldSummary, RecordFactsView, SchemaRegistry, TrustedPlanSnapshot,
};
use ck_io::validate_for_publication;
use ck_keys::KeySession;
use ck_masters::LoadOrderPlan;
use ck_prep::{Config as PrepConfig, Session as PrepSession};

use crate::builder::FormRegistryBuilder;
use crate::error::{PrepRegistryError, RegistryError, RegistryErrorKind};
use crate::handle::{PluginIdx, StoreInstanceId};
use crate::limits::RegistryLimits;
use crate::registry::FormRegistry;

#[derive(Clone, Copy)]
struct ActiveStreamPlugin<'a> {
    context: BoundPluginContext<'a>,
    file: usize,
    store_id: StoreInstanceId,
    plugin_idx: PluginIdx,
}

impl<'a> ActiveStreamPlugin<'a> {
    fn begin(
        builder: &mut FormRegistryBuilder,
        file: usize,
        context: BoundPluginContext<'a>,
    ) -> Result<Self, RegistryError> {
        let plugin_idx = builder.begin_plugin(context)?;
        Ok(Self {
            context,
            file,
            store_id: builder.store_id(),
            plugin_idx,
        })
    }
}

pub(crate) struct VerifiedStreamRecord<'a> {
    active: ActiveStreamPlugin<'a>,
    facts: &'a RecordFactsView<'a>,
    file_event_index: u64,
}

impl<'a> VerifiedStreamRecord<'a> {
    pub(crate) fn into_parts(
        self,
        builder: &FormRegistryBuilder,
    ) -> Result<
        (
            BoundPluginContext<'a>,
            &'a RecordFactsView<'a>,
            u64,
            PluginIdx,
        ),
        RegistryError,
    > {
        if builder.is_poisoned() {
            return Err(RegistryError::new(RegistryErrorKind::BuilderPoisoned));
        }
        if self.active.store_id != builder.store_id()
            || self.active.plugin_idx.as_usize() >= builder.plugins.len()
        {
            return Err(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: Some(self.active.context.plugin_key().clone()),
                    reason: "verified stream binding belongs to a different registry builder",
                },
            ));
        }
        Ok((
            self.active.context,
            self.facts,
            self.file_event_index,
            self.active.plugin_idx,
        ))
    }
}

#[derive(Debug)]
pub struct PrepRegistrySummary {
    pub prep_fields: PrepFieldSummary,
    pub copied_bytes: u64,
    pub structural_bytes: u64,
    pub registry: FormRegistry,
}

pub fn build_registry_from_prep<'a>(
    plan: &LoadOrderPlan,
    key_session: &KeySession,
    trusted: &TrustedPlanSnapshot,
    bindings: &[PluginPrepBinding<'a>],
    schema_registry: &SchemaRegistry,
    prep_config: PrepConfig,
    extract_limits: ExtractLimits,
    registry_limits: RegistryLimits,
) -> Result<PrepRegistrySummary, PrepRegistryError> {
    let prep_session = PrepSession::new(prep_config);
    build_registry_from_prep_session(
        plan,
        key_session,
        trusted,
        bindings,
        schema_registry,
        &prep_session,
        extract_limits,
        registry_limits,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_registry_from_prep_session<'a>(
    plan: &LoadOrderPlan,
    key_session: &KeySession,
    trusted: &TrustedPlanSnapshot,
    bindings: &[PluginPrepBinding<'a>],
    schema_registry: &SchemaRegistry,
    prep_session: &PrepSession,
    extract_limits: ExtractLimits,
    registry_limits: RegistryLimits,
) -> Result<PrepRegistrySummary, PrepRegistryError> {
    if bindings.len() != plan.ordered_plugins.len() {
        return Err(PrepRegistryError::Registry(RegistryError::new(
            RegistryErrorKind::PluginBindingMismatch {
                plugin: None,
                reason: "bindings length must match LoadOrderPlan plugin count",
            },
        )));
    }
    for (idx, (binding, resolved)) in bindings.iter().zip(plan.ordered_plugins.iter()).enumerate() {
        let ctx = binding.context();
        if ctx.plugin_key() != &resolved.key || ctx.resolver().plugin().plan_index != idx {
            return Err(PrepRegistryError::Registry(RegistryError::new(
                RegistryErrorKind::PluginBindingMismatch {
                    plugin: Some(resolved.key.clone()),
                    reason: "bindings must match LoadOrderPlan exact plugin order",
                },
            )));
        }
        validate_for_publication(binding.source())
            .map_err(|err| PrepRegistryError::Registry(RegistryError::from(err)))?;
    }

    let mut builder = FormRegistryBuilder::new(plan, key_session, trusted, registry_limits)?;
    let mut active_plugin: Option<ActiveStreamPlugin<'_>> = None;
    let mut registry_error: Option<RegistryError> = None;

    let run_res = run_prep_fields_with_session(
        prep_session,
        schema_registry,
        bindings,
        extract_limits,
        |event| {
            let pos = match &event {
                FieldStreamEvent::BeginGroup { position, .. }
                | FieldStreamEvent::Record { position, .. }
                | FieldStreamEvent::EndGroup { position, .. } => *position,
            };
            if pos.file >= bindings.len() {
                registry_error = Some(
                    RegistryError::new(RegistryErrorKind::PluginBindingMismatch {
                        plugin: None,
                        reason: "prep event file index exceeds bindings length",
                    })
                    .with_position(pos),
                );
                return Ok(false);
            }

            if active_plugin.map(|p| p.file) != Some(pos.file) {
                if let Some(previous) = active_plugin.take() {
                    if let Err(err) = builder.finish_plugin(previous.context) {
                        registry_error = Some(err.with_position(pos));
                        return Ok(false);
                    }
                }
                match ActiveStreamPlugin::begin(
                    &mut builder,
                    pos.file,
                    bindings[pos.file].context(),
                ) {
                    Ok(active) => active_plugin = Some(active),
                    Err(err) => {
                        registry_error = Some(err.with_position(pos));
                        return Ok(false);
                    }
                }
            }

            let active = active_plugin.expect("verified active plugin");
            let ctx = active.context;
            let step_res = match event {
                FieldStreamEvent::BeginGroup { frame, .. } => {
                    builder.push_begin_group(ctx, frame).map(|_| ())
                }
                FieldStreamEvent::Record { facts, .. } => {
                    builder.push_verified_stream_record(VerifiedStreamRecord {
                        active,
                        facts: &facts,
                        file_event_index: pos.event,
                    })
                }
                FieldStreamEvent::EndGroup { event: eg, .. } => {
                    builder.push_end_group(ctx, eg).map(|_| ())
                }
            };
            if let Err(err) = step_res {
                registry_error = Some(err.with_position(pos));
                return Ok(false);
            }
            Ok(true)
        },
    );

    if let Some(err) = registry_error {
        return Err(PrepRegistryError::Registry(err));
    }

    let prep_fields = run_res?;

    if let Some(last) = active_plugin.take() {
        builder.finish_plugin(last.context)?;
    }

    for binding in bindings {
        validate_for_publication(binding.source())
            .map_err(|err| PrepRegistryError::Registry(RegistryError::from(err)))?;
    }

    let (copied_bytes, structural_bytes) = builder
        .retained_budget
        .map(|b| b.used())
        .unwrap_or_default();
    let mut registry = builder.build()?;
    registry.concrete_base_source = bindings
        .iter()
        .find(|b| b.context().plugin_key().canonical_name() == "fallout4.esm")
        .and_then(|b| ck_io::concrete_memory_source(b.source()))
        .map(|source| ck_io::ByteSource::identity(source).clone());
    Ok(PrepRegistrySummary {
        prep_fields,
        copied_bytes,
        structural_bytes,
        registry,
    })
}
