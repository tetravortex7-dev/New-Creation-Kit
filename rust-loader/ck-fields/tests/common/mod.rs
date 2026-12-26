#![allow(dead_code)]

use std::io::Write;

use ck_format::{
    FourCc, HedrFields, Limits, FOURCC_DATA, FOURCC_GRUP, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4,
    FOURCC_XXXX, RECORD_FLAG_COMPRESSED,
};
use ck_io::{MemorySource, SourceGeneration};
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_masters::{
    extract_plugin_metadata_from_bytes, parse_plugin_key, resolve_standalone, CatalogCandidate,
    MasterPolicy, NamePolicyVersion, PluginCatalog, PluginKey, PluginSelection, SelectionEntry,
    SourceRevision,
};
use flate2::write::ZlibEncoder;
use flate2::Compression;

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
    let mut out = Vec::with_capacity(24 + body.len());
    out.extend_from_slice(&record_type.0);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&0x1234u16.to_le_bytes());
    out.extend_from_slice(&0x5678u16.to_le_bytes());
    out.extend_from_slice(&internal_version.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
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
    record(FOURCC_TES4, flags, 0, 131, &body)
}

pub fn default_hedr(num_records: u32, next_form_id: u32) -> HedrFields {
    HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records,
        next_form_id,
    }
}

pub fn build_session(
    plugins: &[(&str, u64, &[u8])],
    generation: SessionGeneration,
    profile: KeyProfile,
) -> (KeySession, Vec<PluginKey>) {
    let policy = MasterPolicy::default();
    let mut candidates = Vec::with_capacity(plugins.len());
    let mut entries = Vec::with_capacity(plugins.len());
    let mut keys = Vec::with_capacity(plugins.len());

    for &(name, rev, bytes) in plugins {
        let key = parse_plugin_key(name.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1)
            .expect("valid plugin name");
        let meta = extract_plugin_metadata_from_bytes(bytes, Limits::load_lab_default())
            .expect("valid TES4 metadata");
        candidates
            .push(CatalogCandidate::new(name.as_bytes(), meta).with_revision(SourceRevision(rev)));
        entries.push(SelectionEntry::selected(name.as_bytes()));
        keys.push(key);
    }

    let catalog = PluginCatalog::build(candidates, NamePolicyVersion::AsciiCaseInsensitiveV1)
        .expect("catalog");
    let selection = PluginSelection::new(entries);
    let plan = resolve_standalone(&catalog, &selection, &policy).expect("load order plan");
    let session = KeySession::build(&plan, generation, profile).expect("key session");
    (session, keys)
}

pub fn memory_source(bytes: Vec<u8>, gen: u64) -> MemorySource {
    MemorySource::from_vec(bytes, SourceGeneration::new(gen))
}
