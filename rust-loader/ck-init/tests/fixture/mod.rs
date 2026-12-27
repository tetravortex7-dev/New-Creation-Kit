use ck_fields::{
    inspect_plugin_source, MaterializeBudget, OpaqueRetention, RecordSchema, SchemaRegistryBuilder,
    TrustedPlanSnapshot,
};
use ck_format::{FourCc, HedrFields, Limits, FILE_FLAG_ESM, FOURCC_HEDR, FOURCC_TES4};
use ck_io::{MemorySource, SourceGeneration};
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_masters::{
    resolve_standalone, MasterPolicy, NamePolicyVersion, PluginCatalog, PluginSelection,
    SelectionEntry, SourceRevision,
};
use ck_store::{
    build_registry_from_prep, FieldRetentionPolicy, FormHandle, FormRegistry, RegistryLimits,
    StandaloneWinnerPolicy, WinnerPolicy,
};

pub fn sub(tag: FourCc, data: &[u8]) -> Vec<u8> {
    [
        &tag.0[..],
        &u16::try_from(data.len()).unwrap().to_le_bytes(),
        data,
    ]
    .concat()
}
pub fn record(tag: FourCc, id: u32, flags: u32, version: u16, body: &[u8]) -> Vec<u8> {
    [
        &tag.0[..],
        &u32::try_from(body.len()).unwrap().to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &version.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}
pub fn registry(
    groups: Vec<(FourCc, Vec<Vec<u8>>)>,
    schema: Option<RecordSchema>,
    retain: bool,
) -> FormRegistry {
    let mut hedr = Vec::new();
    HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records: groups.iter().map(|(_, v)| v.len() as u32).sum(),
        next_form_id: 0x800,
    }
    .write_to(&mut hedr);
    let mut bytes = record(FOURCC_TES4, 0, FILE_FLAG_ESM, 131, &sub(FOURCC_HEDR, &hedr));
    for (tag, records) in groups {
        let body = records.concat();
        bytes.extend(
            [
                &b"GRUP"[..],
                &u32::try_from(24 + body.len()).unwrap().to_le_bytes(),
                &tag.0,
                &[0; 12],
                &body,
            ]
            .concat(),
        );
    }
    let source = MemorySource::from_vec(bytes, SourceGeneration::new(1));
    let snap = inspect_plugin_source(
        &source,
        b"Projection.esm",
        Some(SourceRevision(7)),
        Limits::load_lab_default(),
    )
    .unwrap();
    let catalog = PluginCatalog::build(
        vec![snap.to_catalog_candidate()],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let selection = PluginSelection::new(vec![SelectionEntry {
        raw_name: b"Projection.esm".to_vec(),
        is_active: false,
    }]);
    let policy = MasterPolicy::default();
    let plan = resolve_standalone(&catalog, &selection, &policy).unwrap();
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(31),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let trusted =
        TrustedPlanSnapshot::build(&plan, &session, policy.mast_nul_policy, &[snap]).unwrap();
    let binding = trusted
        .bind_source(&session, &plan.ordered_plugins[0].key, &source)
        .unwrap();
    let builder = SchemaRegistryBuilder::from_fallout4_proven();
    let schema = match schema {
        Some(s) => builder.with_schema(s).unwrap().build(),
        None => builder.build(),
    };
    let mut limits = RegistryLimits::default();
    if retain {
        limits.field_retention = FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::SpanOnly,
            materialize_budget: MaterializeBudget::new(256 * 1024),
        };
    }
    build_registry_from_prep(
        &plan,
        &session,
        &trusted,
        &[binding],
        &schema,
        Default::default(),
        Default::default(),
        limits,
    )
    .unwrap()
    .registry
}
pub fn policy() -> WinnerPolicy {
    WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible())
}
pub fn handle(r: &FormRegistry, id: u32) -> FormHandle {
    *r.forms_in_canonical_key_order()
        .iter()
        .find(|&&h| {
            r.version(r.form(h).unwrap().versions[0])
                .unwrap()
                .raw_form_id()
                == id
        })
        .unwrap()
}
