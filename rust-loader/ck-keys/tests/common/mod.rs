#![allow(dead_code)]

use ck_format::{HedrFields, FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_masters::{
    parse_plugin_key, resolve_standalone, validate_supplied_order_strs, CatalogCandidate,
    LoadOrderPlan, MasterPolicy, NamePolicyVersion, PluginCatalog, PluginKey, PluginMetadata,
    PluginSelection, SourceRevision,
};

pub fn hedr_v10() -> HedrFields {
    HedrFields {
        version_bits: 1.0_f32.to_bits(),
        num_records: 0,
        next_form_id: 0x0000_0800,
    }
}

pub fn hedr_v095(num_records: u32) -> HedrFields {
    HedrFields {
        version_bits: 0.95_f32.to_bits(),
        num_records,
        next_form_id: 0x0000_0800,
    }
}

pub fn make_key(name: &str) -> PluginKey {
    parse_plugin_key(name.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1)
        .expect("valid test plugin key")
}

pub fn make_exact_key(name: &str) -> PluginKey {
    parse_plugin_key(name.as_bytes(), NamePolicyVersion::ExactAsciiV1)
        .expect("valid exact test plugin key")
}

pub fn candidate(
    name: &str,
    flags: u32,
    hedr: HedrFields,
    masters: &[&str],
    revision: Option<u64>,
) -> CatalogCandidate {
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
    let meta = PluginMetadata::synthetic(flags, hedr, &refs);
    let cand = CatalogCandidate::new(name.as_bytes(), meta);
    match revision {
        Some(r) => cand.with_revision(SourceRevision(r)),
        None => cand,
    }
}

pub fn esm(name: &str, masters: &[&str], revision: u64) -> CatalogCandidate {
    candidate(name, FILE_FLAG_ESM, hedr_v10(), masters, Some(revision))
}

pub fn esp(name: &str, masters: &[&str], revision: u64) -> CatalogCandidate {
    candidate(name, 0, hedr_v10(), masters, Some(revision))
}

pub fn esl(name: &str, masters: &[&str], revision: u64) -> CatalogCandidate {
    candidate(name, FILE_FLAG_ESL, hedr_v10(), masters, Some(revision))
}

pub fn hybrid_esm_esl(name: &str, masters: &[&str], revision: u64) -> CatalogCandidate {
    candidate(
        name,
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        hedr_v10(),
        masters,
        Some(revision),
    )
}

pub fn build_standalone_plan(
    candidates: Vec<CatalogCandidate>,
    selected: &[&str],
    policy: &MasterPolicy,
) -> LoadOrderPlan {
    let catalog = PluginCatalog::build(candidates, policy.name_policy).expect("valid catalog");
    let selection = PluginSelection::from_names(selected.iter().copied());
    resolve_standalone(&catalog, &selection, policy).expect("valid standalone plan")
}

pub fn build_supplied_plan(
    candidates: Vec<CatalogCandidate>,
    selected: &[&str],
    supplied_order: &[&str],
    policy: &MasterPolicy,
) -> LoadOrderPlan {
    let catalog = PluginCatalog::build(candidates, policy.name_policy).expect("valid catalog");
    let selection = PluginSelection::from_names(selected.iter().copied());
    validate_supplied_order_strs(&catalog, &selection, supplied_order, policy)
        .expect("valid supplied plan")
}

pub fn build_session(plan: &LoadOrderPlan, gen: u64, profile: KeyProfile) -> KeySession {
    KeySession::build(plan, SessionGeneration::new(gen), profile).expect("valid key session")
}
