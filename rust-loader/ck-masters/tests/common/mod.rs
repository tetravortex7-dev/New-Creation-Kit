#![allow(dead_code)]

use ck_format::{HedrFields, FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_masters::{CatalogCandidate, PluginMetadata, SourceRevision};

pub fn default_hedr() -> HedrFields {
    HedrFields {
        version_bits: 1.0_f32.to_bits(),
        num_records: 0,
        next_form_id: 0x0000_0800,
    }
}

pub fn build_tes4_bytes(
    flags: u32,
    hedr: HedrFields,
    masters: &[(&[u8], Option<u64>)],
    extra_subrecords: &[([u8; 4], &[u8])],
    trailing_bytes: &[u8],
) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(b"HEDR");
    payload.extend_from_slice(&12u16.to_le_bytes());
    hedr.write_to(&mut payload);

    for (raw_name, data_opt) in masters {
        payload.extend_from_slice(b"MAST");
        let len = u16::try_from(raw_name.len()).expect("test MAST fits in u16");
        payload.extend_from_slice(&len.to_le_bytes());
        payload.extend_from_slice(raw_name);
        if let Some(val) = data_opt {
            payload.extend_from_slice(b"DATA");
            payload.extend_from_slice(&8u16.to_le_bytes());
            payload.extend_from_slice(&val.to_le_bytes());
        }
    }

    for (tag, body) in extra_subrecords {
        payload.extend_from_slice(tag);
        let len = u16::try_from(body.len()).expect("test subrecord fits in u16");
        payload.extend_from_slice(&len.to_le_bytes());
        payload.extend_from_slice(body);
    }

    let mut out = Vec::with_capacity(24 + payload.len() + trailing_bytes.len());
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&131u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(trailing_bytes);
    out
}

pub fn esm_candidate(name: &str, masters: &[&str]) -> CatalogCandidate {
    let raw_masters: Vec<(Vec<u8>, Option<u64>)> = masters
        .iter()
        .map(|m| {
            let mut b = m.as_bytes().to_vec();
            b.push(0);
            (b, Some(0))
        })
        .collect();
    let refs: Vec<(&[u8], Option<u64>)> = raw_masters
        .iter()
        .map(|(b, d)| (b.as_slice(), *d))
        .collect();
    CatalogCandidate::new(
        name.as_bytes(),
        PluginMetadata::synthetic(FILE_FLAG_ESM, default_hedr(), &refs),
    )
}

pub fn esp_candidate(name: &str, masters: &[&str]) -> CatalogCandidate {
    let raw_masters: Vec<(Vec<u8>, Option<u64>)> = masters
        .iter()
        .map(|m| {
            let mut b = m.as_bytes().to_vec();
            b.push(0);
            (b, Some(0))
        })
        .collect();
    let refs: Vec<(&[u8], Option<u64>)> = raw_masters
        .iter()
        .map(|(b, d)| (b.as_slice(), *d))
        .collect();
    CatalogCandidate::new(
        name.as_bytes(),
        PluginMetadata::synthetic(0, default_hedr(), &refs),
    )
}

pub fn esl_esp_candidate(name: &str, masters: &[&str]) -> CatalogCandidate {
    let raw_masters: Vec<(Vec<u8>, Option<u64>)> = masters
        .iter()
        .map(|m| {
            let mut b = m.as_bytes().to_vec();
            b.push(0);
            (b, Some(0))
        })
        .collect();
    let refs: Vec<(&[u8], Option<u64>)> = raw_masters
        .iter()
        .map(|(b, d)| (b.as_slice(), *d))
        .collect();
    CatalogCandidate::new(
        name.as_bytes(),
        PluginMetadata::synthetic(FILE_FLAG_ESL, default_hedr(), &refs),
    )
}

pub fn candidate_with_flags(
    name: &str,
    flags: u32,
    raw_masters: &[(&[u8], Option<u64>)],
    revision: Option<u64>,
) -> CatalogCandidate {
    let meta = PluginMetadata::synthetic(flags, default_hedr(), raw_masters);
    let cand = CatalogCandidate::new(name.as_bytes(), meta);
    match revision {
        Some(rev) => cand.with_revision(SourceRevision(rev)),
        None => cand,
    }
}
