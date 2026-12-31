use super::*;
use ck_fields::{
    inspect_plugin_source, MaterializeBudget, OpaqueRetention, SchemaRegistryBuilder,
    TrustedPlanSnapshot,
};
use ck_format::Limits;
use ck_init::{flst_projection_schema, InitOutcome, InitPlan};
use ck_io::validate_for_publication;
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_links::{ExpectedTypes, LinkGraph};
use ck_masters::{
    resolve_standalone, MasterPolicy, NamePolicyVersion, PluginCatalog, PluginSelection,
    SelectionEntry,
};
use ck_store::{
    build_registry_from_prep, FieldRetentionPolicy, RegistryLimits, StandaloneWinnerPolicy,
    WinnerPolicy,
};
use ck_strings::{LoadOutcome, TableOptions};
use ck_usage::Source;
use ck_validate::validate_with_workers;
use std::fmt::Debug;
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_KEY_GENERATION: AtomicU64 = AtomicU64::new(1);

fn allocate_key_generation(counter: &AtomicU64) -> Result<SessionGeneration, Error> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
            next.checked_add(1)
        })
        .map(SessionGeneration::new)
        .map_err(|_| Error::new(Phase::Keys, "key generation space exhausted"))
}

fn check_usage_source(registry: &FormRegistry, usage: &Usage) -> Result<(), Error> {
    let probe = registry
        .forms_in_canonical_key_order()
        .first()
        .copied()
        .unwrap_or_else(|| {
            FormHandle::from_raw_parts(
                registry.store_id(),
                registry.session_generation(),
                u32::MAX,
                ck_store::SlotGeneration::new(1),
            )
        });
    let identity = ck_usage::Identity::from_form(probe)
        .ok_or_else(|| Error::new(Phase::Usage, "registry identity is invalid"))?;
    if matches!(usage.state(identity), Err(ck_usage::Error::WrongSource)) {
        return Err(Error::new(
            Phase::Usage,
            "usage source does not match registry",
        ));
    }
    Ok(())
}

fn at<E: Debug>(phase: Phase) -> impl FnOnce(E) -> Error {
    move |e| Error::new(phase, format!("{e:?}"))
}

fn array_charge<T>(count: usize) -> Option<u64> {
    count.checked_mul(size_of::<T>())?.try_into().ok()
}

pub(super) enum Order {
    Resolve,
    Exact,
}

pub(super) fn build(
    Admission { generation, free }: Admission,
    order: Order,
    plugins: &[Plugin<'_>],
    tables: Option<Tables<'_>>,
    usage: Option<UsageCollector<'_>>,
    stage: StageLimits,
    gate: &mut impl FnMut(Progress<'_>) -> Result<(), Error>,
) -> Result<Snapshot, Error> {
    gate(Progress::Begin(Phase::Sources))?;
    if plugins.is_empty() || plugins.len() > RegistryLimits::default().max_plugins {
        return Err(Error::new(
            Phase::Sources,
            "plugin count is outside the supported range",
        ));
    }
    let native_base = if stage.ck_1_11_246 {
        let base = plugins
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(b"fallout4.esm"))
            .ok_or_else(|| Error::new(Phase::Links, "missing base"))?;
        Some(
            ck_io::concrete_memory_source(base.source)
                .ok_or_else(|| Error::new(Phase::Links, "concrete immutable snapshot required"))?,
        )
    } else {
        None
    };
    let snaps = plugins
        .iter()
        .map(|p| inspect_plugin_source(p.source, p.name, p.revision, Limits::load_lab_default()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(at(Phase::Sources))?;
    gate(Progress::Begin(Phase::Masters))?;
    let catalog = PluginCatalog::build(
        snaps.iter().map(|s| s.to_catalog_candidate()).collect(),
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .map_err(at(Phase::Masters))?;
    let selection = PluginSelection::new(
        plugins
            .iter()
            .map(|p| SelectionEntry {
                raw_name: p.name.to_vec(),
                is_active: p.active,
            })
            .collect(),
    );
    let policy = MasterPolicy::default();
    let plan = resolve_standalone(&catalog, &selection, &policy).map_err(at(Phase::Masters))?;
    if matches!(order, Order::Exact)
        && plan
            .ordered_plugins
            .iter()
            .map(|p| p.catalog_id.0)
            .ne(0..plugins.len())
    {
        return Err(Error::new(
            Phase::Masters,
            "requested order differs from master plan",
        ));
    }
    gate(Progress::Begin(Phase::Keys))?;
    let keys = KeySession::build(
        &plan,
        allocate_key_generation(&NEXT_KEY_GENERATION)?,
        KeyProfile::fallout4_candidate_conservative(),
    )
    .map_err(at(Phase::Keys))?;
    let trusted = TrustedPlanSnapshot::build(&plan, &keys, policy.mast_nul_policy, &snaps)
        .map_err(at(Phase::Keys))?;
    let bindings = plan
        .ordered_plugins
        .iter()
        .map(|p| trusted.bind_source(&keys, &p.key, plugins[p.catalog_id.0].source))
        .collect::<Result<Vec<_>, _>>()
        .map_err(at(Phase::Keys))?;
    gate(Progress::Begin(Phase::PrepareStore))?;
    let schemas = SchemaRegistryBuilder::from_fallout4_proven()
        .with_schema(flst_projection_schema())
        .map_err(at(Phase::PrepareStore))?
        .build();
    let mut limits = RegistryLimits::default();
    limits.max_total_memory_bytes = stage.registry_bytes.min(free);
    limits.max_forms = stage.forms;
    limits.compact_opaque_records = stage.compact_opaque_records;
    limits.field_retention = FieldRetentionPolicy::RetainOwnedFields {
        opaque_retention: OpaqueRetention::SpanOnly,
        materialize_budget: MaterializeBudget::with_limits(
            limits.max_total_memory_bytes.min(stage.copied_bytes),
            stage.structural_bytes,
        ),
    };
    let (prepared, fingerprint) =
        ck_links::BaseFingerprint::during(native_base.filter(|_| stage.prep_workers > 1), || {
            build_registry_from_prep(
                &plan,
                &keys,
                &trusted,
                &bindings,
                &schemas,
                ck_prep::Config {
                    workers: stage.prep_workers,
                    batch_size: stage.prep_batch_size,
                    ..Default::default()
                },
                Default::default(),
                limits,
            )
        });
    let prepared = prepared.map_err(at(Phase::PrepareStore))?;
    gate(Progress::Prepared(&prepared))?;
    let registry = prepared.registry;
    gate(Progress::Begin(Phase::Resources))?;
    if let Some(t) = &tables {
        if t.catalog
            .attached_plugin_revisions()
            .iter()
            .map(|(k, r)| (k, *r))
            .ne(plan.ordered_plugins.iter().map(|p| (&p.key, p.revision)))
        {
            return Err(Error::new(
                Phase::Resources,
                "resource catalog is not bound to this ordered plugin revision set",
            ));
        }
    }
    gate(Progress::Begin(Phase::Strings))?;
    let mut verified = Vec::new();
    let mut entries = 0usize;
    let table_coverage = if let Some(t) = &tables {
        for request in t.requests {
            let result = request
                .clone()
                .load(t.catalog, TableOptions::default(), None)
                .map_err(|e| Error::new(Phase::Strings, format!("{request:?} {e:?}")))?;
            let table = match result {
                LoadOutcome::Found(table) => table,
                LoadOutcome::Missing { .. } => {
                    return Err(Error::new(
                        Phase::Strings,
                        format!("requested table missing {request:?}"),
                    ))
                }
                LoadOutcome::Ambiguous { .. } => {
                    return Err(Error::new(
                        Phase::Strings,
                        format!("requested table ambiguous {request:?}"),
                    ))
                }
            };
            entries = entries
                .checked_add(table.entry_count())
                .ok_or_else(|| Error::new(Phase::Strings, "table count overflow"))?;
            verified.push(table);
        }
        TableCoverage::VerifiedRequests {
            tables: verified.len(),
            entries,
        }
    } else {
        TableCoverage::NotRequested
    };
    gate(Progress::Strings(table_coverage))?;
    gate(Progress::Begin(Phase::Links))?;
    let policy = WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible());
    let types = ExpectedTypes::default();
    let graph = if let Some(base) = native_base {
        LinkGraph::build_ck_246_prepared(&registry, &policy, &types, base, fingerprint)
    } else {
        LinkGraph::build(&registry, &policy, &types)
    }
    .map_err(at(Phase::Links))?;
    gate(Progress::Linked(graph.links().len()))?;
    if graph.catalog_is_partial() {
        return Err(Error::new(
            Phase::Links,
            "partial registry cannot certify targets",
        ));
    }
    gate(Progress::Begin(Phase::Usage))?;
    let evidence = if let Some(collect) = usage {
        let mut u = Usage::new(Source::Registry {
            store: registry.store_id().raw(),
            session: registry.session_generation().raw(),
        });
        collect(&registry, &mut u).map_err(|e| Error::new(Phase::Usage, e))?;
        check_usage_source(&registry, &u)?;
        Some(u)
    } else {
        None
    };
    gate(Progress::Begin(Phase::Init))?;
    let mut execution = InitPlan::new(&graph).start();
    let rows = execution.run().map_err(at(Phase::Init))?;
    gate(Progress::Begin(Phase::Validate))?;
    let report = validate_with_workers(&graph, rows, evidence.as_ref(), stage.prep_workers)
        .map_err(at(Phase::Validate))?;
    gate(Progress::Validated(&registry, &report.forms))?;
    if !report.init_is_complete || report.catalog_is_partial || !report.repair.groups().is_empty() {
        return Err(Error::new(
            Phase::Validate,
            "incomplete or repairable projection",
        ));
    }
    if let Some(bad) = report
        .forms
        .iter()
        .find(|f| f.scope == Scope::Blocked || !f.diagnostics.is_empty())
    {
        let owner = bad
            .winner
            .active_version()
            .and_then(|h| registry.version(h).ok())
            .and_then(|v| {
                let file = registry.plugin(v.plugin_idx)?;
                Some(format!(
                    "file={} record={} offset={} id={:08X}",
                    file.key.canonical_name(),
                    v.record_seq,
                    v.header_span.offset,
                    v.raw_form_id()
                ))
            })
            .unwrap_or_else(|| format!("{:?}", bad.form));
        return Err(Error::new(
            Phase::Validate,
            format!(
                "blocked {owner} diagnostics={} first={}",
                bad.diagnostics.len(),
                first_diagnostic(&registry, bad)
            ),
        ));
    }
    if let Some(f) = report.forms.iter().find(|f| {
        matches!(
            f.usage,
            UsageEvidence::Unavailable(
                ck_usage::Error::WrongSource | ck_usage::Error::StaleGeneration
            )
        )
    }) {
        return Err(Error::new(
            Phase::Usage,
            format!("unrelated evidence for {:?}", f.form),
        ));
    }
    let n = rows
        .iter()
        .try_fold(0usize, |a, r| {
            a.checked_add(match &r.outcome {
                InitOutcome::PartialFormList(v) => v.len(),
                _ => 0,
            })
        })
        .ok_or_else(|| Error::new(Phase::Publish, "slot count overflow"))?;
    let charge = registry
        .memory()
        .used_total_bytes()
        .checked_add(size_of::<Snapshot>() as u64)
        .and_then(|n| n.checked_add(array_charge::<Form>(rows.len())?))
        .and_then(|v| v.checked_add(array_charge::<Slot>(n)?))
        .filter(|&n| n <= free)
        .ok_or_else(|| Error::new(Phase::Publish, "retained byte budget exceeded"))?;
    let mut slots = Vec::with_capacity(n);
    let forms = report
        .forms
        .into_iter()
        .zip(rows)
        .map(|(f, r)| {
            let start = slots.len();
            if let InitOutcome::PartialFormList(v) = &r.outcome {
                slots.extend(v.iter().map(|s| Slot {
                    raw: s.raw_id,
                    target: s.target,
                }));
            }
            Form {
                handle: f.form,
                winner: f.winner,
                scope: f.scope,
                usage: f.usage,
                slots: start..slots.len(),
            }
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();
    gate(Progress::Begin(Phase::Publish))?;
    for (p, original) in plugins.iter().zip(&snaps) {
        if p.source.identity() != original.source_identity() {
            return Err(Error::new(
                Phase::Publish,
                "source identity no longer matches inspected generation",
            ));
        }
        validate_for_publication(p.source).map_err(at(Phase::Publish))?;
    }
    if let Some(t) = tables {
        for table in verified {
            table.bind(t.catalog).map_err(at(Phase::Publish))?;
        }
    }
    Ok(Snapshot {
        generation,
        registry,
        forms,
        slots: slots.into_boxed_slice(),
        tables: table_coverage,
        charge,
        stage,
    })
}

#[cfg(test)]
mod generation_tests {
    use super::*;

    #[test]
    fn allocation_stops_without_wrapping_or_reusing_last_token() {
        let counter = AtomicU64::new(u64::MAX - 1);
        assert_eq!(
            allocate_key_generation(&counter).unwrap().raw(),
            u64::MAX - 1
        );
        assert_eq!(
            allocate_key_generation(&counter).unwrap_err().phase,
            Phase::Keys
        );
        assert_eq!(
            allocate_key_generation(&counter).unwrap_err().phase,
            Phase::Keys
        );
        assert_eq!(counter.load(Ordering::Relaxed), u64::MAX);
    }
}
