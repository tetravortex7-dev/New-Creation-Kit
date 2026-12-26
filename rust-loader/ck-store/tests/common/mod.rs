#![allow(dead_code)]

use std::io::Write;

use ck_fields::{
    inspect_plugin_source, Cardinality, ExtractLimits, FieldKind, FieldRule, OrderConstraint,
    PluginPrepBinding, PluginSourceSnapshot, RecordSchema, SchemaCoverage, SchemaRegistry,
    SchemaRegistryBuilder, TrustedPlanSnapshot, VersionSpec, FALLOUT4_INTERNAL_VERSION,
    FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::{
    FourCc, HedrFields, Limits, FOURCC_DATA, FOURCC_GRUP, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4,
    FOURCC_XXXX, RECORD_FLAG_COMPRESSED,
};
use ck_io::{MemorySource, SourceGeneration};
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_masters::{
    parse_plugin_key, resolve_standalone, LoadOrderPlan, MasterPolicy, NamePolicyVersion,
    PluginCatalog, PluginKey, PluginSelection, SelectionEntry, SourceRevision,
};
use ck_prep::Config as PrepConfig;
use ck_store::{build_registry_from_prep, FormRegistry, PrepRegistrySummary, RegistryLimits};
use flate2::write::ZlibEncoder;
use flate2::Compression;

pub const FOURCC_MISC: FourCc = FourCc(*b"MISC");
pub const FOURCC_WRLD: FourCc = FourCc(*b"WRLD");
pub const FOURCC_CELL: FourCc = FourCc(*b"CELL");
pub const FOURCC_REFR: FourCc = FourCc(*b"REFR");
pub const FOURCC_DIAL: FourCc = FourCc(*b"DIAL");
pub const FOURCC_INFO: FourCc = FourCc(*b"INFO");

pub struct TestBundle {
    pub sources: Vec<MemorySource>,
    pub snapshots: Vec<PluginSourceSnapshot>,
    pub plan: LoadOrderPlan,
    pub session: KeySession,
    pub trusted: TrustedPlanSnapshot,
    pub keys: Vec<PluginKey>,
}

impl TestBundle {
    pub fn bindings(&self) -> Vec<PluginPrepBinding<'_>> {
        self.plan
            .ordered_plugins
            .iter()
            .map(|resolved| {
                let idx = self
                    .keys
                    .iter()
                    .position(|k| k == &resolved.key)
                    .expect("source index");
                self.trusted
                    .bind_source(&self.session, &resolved.key, &self.sources[idx])
                    .expect("bind source")
            })
            .collect()
    }

    pub fn build_registry(
        &self,
        schema_registry: &SchemaRegistry,
        prep_config: PrepConfig,
        limits: RegistryLimits,
    ) -> PrepRegistrySummary {
        let bindings = self.bindings();
        build_registry_from_prep(
            &self.plan,
            &self.session,
            &self.trusted,
            &bindings,
            schema_registry,
            prep_config,
            ExtractLimits::default(),
            limits,
        )
        .expect("build registry from prep")
    }

    pub fn build_registry_default(&self, schema_registry: &SchemaRegistry) -> FormRegistry {
        self.build_registry(
            schema_registry,
            PrepConfig::default(),
            RegistryLimits::default(),
        )
        .registry
    }
}

pub fn subrecord(tag: FourCc, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + data.len());
    out.extend_from_slice(&tag.0);
    let len = u16::try_from(data.len()).expect("short subrecord length");
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(data);
    out
}

pub fn subrecord_xxxx(tag: FourCc, raw_short_len: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + data.len());
    out.extend_from_slice(&FOURCC_XXXX.0);
    out.extend_from_slice(&4u16.to_le_bytes());
    let ext_len = u32::try_from(data.len()).expect("u32 extended length");
    out.extend_from_slice(&ext_len.to_le_bytes());
    out.extend_from_slice(&tag.0);
    out.extend_from_slice(&raw_short_len.to_le_bytes());
    out.extend_from_slice(data);
    out
}

pub fn record(
    record_type: FourCc,
    flags: u32,
    form_id: u32,
    internal_version: u16,
    body: &[u8],
) -> Vec<u8> {
    record_with_meta(
        record_type,
        flags,
        form_id,
        0x1234,
        0x5678,
        internal_version,
        0x9ABC,
        body,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn record_with_meta(
    record_type: FourCc,
    flags: u32,
    form_id: u32,
    timestamp: u16,
    vc_info: u16,
    internal_version: u16,
    unknown: u16,
    body: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + body.len());
    out.extend_from_slice(&record_type.0);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&timestamp.to_le_bytes());
    out.extend_from_slice(&vc_info.to_le_bytes());
    out.extend_from_slice(&internal_version.to_le_bytes());
    out.extend_from_slice(&unknown.to_le_bytes());
    out.extend_from_slice(body);
    out
}

pub fn compressed_record(
    record_type: FourCc,
    flags: u32,
    form_id: u32,
    internal_version: u16,
    uncompressed_body: &[u8],
) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(uncompressed_body).unwrap();
    let compressed = encoder.finish().unwrap();
    let mut payload = Vec::with_capacity(4 + compressed.len());
    payload.extend_from_slice(&(uncompressed_body.len() as u32).to_le_bytes());
    payload.extend_from_slice(&compressed);
    record(
        record_type,
        flags | RECORD_FLAG_COMPRESSED,
        form_id,
        internal_version,
        &payload,
    )
}

pub fn group(label: [u8; 4], group_type: i32, children: &[u8]) -> Vec<u8> {
    let total_size = u32::try_from(24 + children.len()).expect("group size u32");
    let mut out = Vec::with_capacity(total_size as usize);
    out.extend_from_slice(&FOURCC_GRUP.0);
    out.extend_from_slice(&total_size.to_le_bytes());
    out.extend_from_slice(&label);
    out.extend_from_slice(&group_type.to_le_bytes());
    out.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    out.extend_from_slice(children);
    out
}

pub fn tes4_record(
    flags: u32,
    hedr: HedrFields,
    masters: &[(&[u8], Option<u64>)],
    extra_subrecords: &[u8],
) -> Vec<u8> {
    let mut body = Vec::new();
    let mut hedr_bytes = Vec::with_capacity(12);
    hedr.write_to(&mut hedr_bytes);
    body.extend_from_slice(&subrecord(FOURCC_HEDR, &hedr_bytes));
    for (name, data) in masters {
        body.extend_from_slice(&subrecord(FOURCC_MAST, name));
        if let Some(val) = data {
            body.extend_from_slice(&subrecord(FOURCC_DATA, &val.to_le_bytes()));
        }
    }
    body.extend_from_slice(extra_subrecords);
    record(FOURCC_TES4, flags, 0, FALLOUT4_INTERNAL_VERSION, &body)
}

pub fn default_hedr(num_records: u32, next_form_id: u32) -> HedrFields {
    HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records,
        next_form_id,
    }
}

pub fn memory_source(bytes: Vec<u8>, gen: u64) -> MemorySource {
    MemorySource::from_vec(bytes, SourceGeneration::new(gen))
}

pub fn schema_with_edid_types(types: &[FourCc]) -> SchemaRegistry {
    let mut builder = SchemaRegistryBuilder::from_fallout4_proven();
    for &ty in types {
        builder = builder
            .with_schema(RecordSchema::new(
                ty,
                VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
                SchemaCoverage::Partial,
                vec![FieldRule::root(
                    FOURCC_EDID,
                    FieldKind::EditorId,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::Any,
                )],
            ))
            .expect("valid EDID test schema");
    }
    builder.build()
}

pub fn experimental_lctn_and_misc_schema() -> SchemaRegistry {
    schema_with_edid_types(&[FOURCC_LCTN, FOURCC_MISC])
}

pub fn build_bundle(
    plugins: &[(&str, u64, &[u8], bool)],
    generation: SessionGeneration,
    profile: KeyProfile,
) -> TestBundle {
    let policy = MasterPolicy::default();
    let mast_nul = policy.mast_nul_policy;
    let mut sources = Vec::with_capacity(plugins.len());
    let mut snapshots = Vec::with_capacity(plugins.len());
    let mut candidates = Vec::with_capacity(plugins.len());
    let mut entries = Vec::with_capacity(plugins.len());
    let mut keys = Vec::with_capacity(plugins.len());

    for (idx, &(name, rev, bytes, is_active)) in plugins.iter().enumerate() {
        let src = memory_source(bytes.to_vec(), 2000 + (idx as u64) * 31);
        let snap = inspect_plugin_source(
            &src,
            name.as_bytes(),
            Some(SourceRevision(rev)),
            Limits::load_lab_default(),
        )
        .expect("inspect plugin source");
        let key = parse_plugin_key(name.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1)
            .expect("valid plugin name");
        candidates.push(snap.to_catalog_candidate());
        entries.push(SelectionEntry {
            raw_name: name.as_bytes().to_vec(),
            is_active,
        });
        sources.push(src);
        snapshots.push(snap);
        keys.push(key);
    }

    let catalog = PluginCatalog::build(candidates, NamePolicyVersion::AsciiCaseInsensitiveV1)
        .expect("catalog");
    let selection = PluginSelection::new(entries);
    let plan = resolve_standalone(&catalog, &selection, &policy).expect("load order plan");
    let session = KeySession::build(&plan, generation, profile).expect("key session");
    let trusted =
        TrustedPlanSnapshot::build(&plan, &session, mast_nul, &snapshots).expect("trusted plan");

    TestBundle {
        sources,
        snapshots,
        plan,
        session,
        trusted,
        keys,
    }
}
