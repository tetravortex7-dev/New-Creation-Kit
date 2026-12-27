mod common;

use ck_fields::{
    run_prep_fields, FieldStreamEvent, MaterializeBudget, OpaqueRetention, SchemaRegistry,
    FALLOUT4_INTERNAL_VERSION, FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{KeyProfile, SessionGeneration};
use ck_masters::{parse_plugin_key, NamePolicyVersion};
use ck_prep::Config;
use ck_store::{
    FieldRetentionPolicy, FormRegistry, FormRegistryBuilder, RegistryErrorKind, RegistryLimits,
};
use common::{build_bundle, default_hedr, group, record, subrecord, tes4_record, TestBundle};

fn ingest(bundle: &TestBundle, limits: RegistryLimits) -> Result<FormRegistry, RegistryErrorKind> {
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let binding = bundle.bindings()[0];
    let ctx = binding.context();
    let mut builder =
        FormRegistryBuilder::new(&bundle.plan, &bundle.session, &bundle.trusted, limits)
            .map_err(|e| e.kind)?;
    builder.begin_plugin(ctx).map_err(|e| e.kind)?;
    let mut error = None;
    let result = run_prep_fields(Config::default(), &schema, &[binding], |event| {
        let result = match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                builder.push_begin_group(ctx, frame).map(|_| ())
            }
            FieldStreamEvent::Record {
                position,
                mut facts,
                ..
            } => {
                if facts.record_seq == 1 {
                    let detached =
                        parse_plugin_key(b"BASE.ESM", NamePolicyVersion::AsciiCaseInsensitiveV1)
                            .unwrap();
                    assert_eq!(detached, facts.plugin_key);
                    facts.plugin_key = detached;
                }
                builder.push_record_view(ctx, &facts, position.event)
            }
            FieldStreamEvent::EndGroup { event, .. } => {
                builder.push_end_group(ctx, event).map(|_| ())
            }
        };
        if let Err(e) = result {
            error = Some(e.kind);
            Ok(false)
        } else {
            Ok(true)
        }
    });
    if let Some(e) = error {
        assert!(builder.is_poisoned());
        return Err(e);
    }
    result.unwrap();
    builder.finish_plugin(ctx).map_err(|e| e.kind)?;
    builder.build().map_err(|e| e.kind)
}

#[test]
fn detached_alias_retained_in_store_is_budgeted_without_losing_raw_spelling() {
    let mut bytes = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    bytes.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &record(
            FOURCC_LCTN,
            0,
            0x801,
            FALLOUT4_INTERNAL_VERSION,
            &subrecord(FOURCC_EDID, b"Loc\0"),
        ),
    ));
    let bundle = build_bundle(
        &[("Base.esm", 1, &bytes, false)],
        SessionGeneration::new(811),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let limits = RegistryLimits {
        field_retention: FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::SpanOnly,
            materialize_budget: MaterializeBudget::with_limits(4096, 256 * 1024),
        },
        ..Default::default()
    };
    let reg = ingest(&bundle, limits).unwrap();
    let version = reg.version(reg.versions_in_load_order()[0]).unwrap();
    let retained = version.retained_fields().unwrap();
    assert_eq!(retained.plugin_key.raw_name(), "BASE.ESM");
    assert_eq!(
        reg.form(version.form_handle)
            .unwrap()
            .stable_key
            .namespace()
            .raw_name(),
        "Base.esm"
    );
    assert!(
        retained.plugin_key.logical_backing_bytes()
            > 2 * retained.plugin_key.raw_name().len() as u64
    );
    let exact = reg.memory().used_total_bytes();
    assert_eq!(
        ingest(
            &bundle,
            RegistryLimits {
                max_total_memory_bytes: exact,
                ..limits
            }
        )
        .unwrap()
        .memory()
        .used_total_bytes(),
        exact
    );
    assert!(matches!(
        ingest(
            &bundle,
            RegistryLimits {
                max_total_memory_bytes: exact - 1,
                ..limits
            }
        )
        .unwrap_err(),
        RegistryErrorKind::MemoryBudgetExceeded { .. }
    ));
}
