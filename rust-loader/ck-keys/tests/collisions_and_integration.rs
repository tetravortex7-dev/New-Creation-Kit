mod common;

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

use ck_format::{walk_plugin, Limits, SubrecordPolicy, WalkEvent, FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_keys::{
    KeyError, KeyProfile, KeySession, LocalFormNumber, RawFormContext, RuntimeFormId,
    SessionGeneration, StableFormKey, UnresolvedStatus,
};
use ck_masters::{
    extract_plugin_metadata_from_bytes, CatalogCandidate, MasterPolicy, NamePolicyVersion,
    PluginCatalog, PluginSelection, SourceRevision,
};

use common::{
    build_session, build_standalone_plan, build_supplied_plan, esm, esp, hedr_v10, make_exact_key,
    make_key,
};

#[derive(Default)]
struct ConstantHasher;

impl Hasher for ConstantHasher {
    fn finish(&self) -> u64 {
        42
    }

    fn write(&mut self, _bytes: &[u8]) {}
}

#[derive(Default, Clone, Copy)]
struct ConstantBuildHasher;

impl BuildHasher for ConstantBuildHasher {
    type Hasher = ConstantHasher;

    fn build_hasher(&self) -> Self::Hasher {
        ConstantHasher
    }
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for &b in bytes {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn build_plugin_bytes_with_records(
    flags: u32,
    masters: &[&str],
    records: &[([u8; 4], u32)],
) -> Vec<u8> {
    let mut tes4_payload = Vec::new();
    tes4_payload.extend_from_slice(b"HEDR");
    tes4_payload.extend_from_slice(&12u16.to_le_bytes());
    hedr_v10().write_to(&mut tes4_payload);

    for m in masters {
        let mut raw = m.as_bytes().to_vec();
        raw.push(0);
        tes4_payload.extend_from_slice(b"MAST");
        tes4_payload.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        tes4_payload.extend_from_slice(&raw);
        tes4_payload.extend_from_slice(b"DATA");
        tes4_payload.extend_from_slice(&8u16.to_le_bytes());
        tes4_payload.extend_from_slice(&0u64.to_le_bytes());
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(tes4_payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&131u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&tes4_payload);

    for &(tag, form_id) in records {
        out.extend_from_slice(&tag);
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&form_id.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&131u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

#[test]
fn name_hash_collisions_and_forced_constant_hasher_preserve_full_key_equality() {
    let colliding_a = "costarring.esp";
    let colliding_b = "liquid.esp";
    assert_eq!(fnv1a_32(b"costarring"), fnv1a_32(b"liquid"));
    assert_eq!(
        fnv1a_32(colliding_a.as_bytes()),
        fnv1a_32(colliding_b.as_bytes())
    );

    let policy = MasterPolicy::fallout4_default();
    let profile = KeyProfile::fallout4_confirmed_external(0x001);
    let plan = build_supplied_plan(
        vec![esp(colliding_a, &[], 1), esp(colliding_b, &[], 2)],
        &[colliding_a, colliding_b],
        &[colliding_a, colliding_b],
        &policy,
    );
    let session = build_session(&plan, 1, profile);
    let local = LocalFormNumber::from_regular_24(0x0000_0801).expect("local");
    let ka = StableFormKey::new(make_key(colliding_a), local);
    let kb = StableFormKey::new(make_key(colliding_b), local);
    assert_ne!(ka, kb);

    let rta = session.stable_to_runtime(&ka).expect("rta");
    let rtb = session.stable_to_runtime(&kb).expect("rtb");
    assert_ne!(rta, rtb);
    assert_eq!(session.runtime_to_stable(rta).expect("back a"), ka);
    assert_eq!(session.runtime_to_stable(rtb).expect("back b"), kb);

    let mut forced_map: HashMap<StableFormKey, u32, ConstantBuildHasher> =
        HashMap::with_hasher(ConstantBuildHasher);
    forced_map.insert(ka.clone(), 1);
    forced_map.insert(kb.clone(), 2);
    assert_eq!(forced_map.len(), 2);
    assert_eq!(forced_map.get(&ka), Some(&1));
    assert_eq!(forced_map.get(&kb), Some(&2));
}

#[test]
fn malformed_profiles_tampered_plans_and_policy_mismatch_errors() {
    let policy = MasterPolicy::fallout4_default();
    let plan = build_standalone_plan(
        vec![esm("Base.esm", &[], 1), esp("Mod.esp", &["Base.esm"], 2)],
        &["Mod.esp"],
        &policy,
    );

    assert!(matches!(
        KeySession::build(
            &plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative().with_regular_local_bits(0),
        ),
        Err(KeyError::InvalidProfile { .. })
    ));
    assert!(matches!(
        KeySession::build(
            &plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative().with_regular_local_bits(25),
        ),
        Err(KeyError::InvalidProfile { .. })
    ));
    assert!(matches!(
        KeySession::build(
            &plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_confirmed_external(0x001).with_light_local_bits(13),
        ),
        Err(KeyError::InvalidProfile { .. })
    ));
    assert!(matches!(
        KeySession::build(
            &plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative().with_max_regular_slot(0xFE),
        ),
        Err(KeyError::InvalidProfile { .. })
    ));
    assert!(matches!(
        KeySession::build(
            &plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative().with_max_light_slot(0x1000),
        ),
        Err(KeyError::InvalidProfile { .. })
    ));

    let mut bad_total = plan.clone();
    bad_total.slot_counts.total_count = 99;
    assert!(matches!(
        KeySession::build(
            &bad_total,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative(),
        ),
        Err(KeyError::InvalidPlanStructure { .. })
    ));

    let mut dup_plan = plan.clone();
    dup_plan.ordered_plugins[1].key = dup_plan.ordered_plugins[0].key.clone();
    assert!(matches!(
        KeySession::build(
            &dup_plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative(),
        ),
        Err(KeyError::DuplicatePluginInPlan { .. })
    ));

    let mut bad_topo = plan.clone();
    bad_topo.ordered_plugins[1].masters[0].target_plan_index = 1;
    assert!(matches!(
        KeySession::build(
            &bad_topo,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative(),
        ),
        Err(KeyError::InvalidPlanStructure { .. })
    ));

    let session = build_session(&plan, 1, KeyProfile::fallout4_candidate_conservative());
    let wrong_policy_key = make_exact_key("Base.esm");
    assert_eq!(
        session.plugin_by_key(&wrong_policy_key),
        Err(KeyError::PolicyMismatch {
            session_policy: NamePolicyVersion::AsciiCaseInsensitiveV1,
            requested_policy: NamePolicyVersion::ExactAsciiV1,
        })
    );
    assert_eq!(
        session.plugin_by_key(&make_key("Missing.esp")),
        Err(KeyError::PluginNotInSession {
            plugin: make_key("Missing.esp"),
        })
    );

    let mut custom_policy = MasterPolicy::fallout4_default();
    custom_policy.slot_limits.max_masters_per_plugin = 254;
    custom_policy.slot_limits.max_regular_plugins = 300;
    let mut many_cands = Vec::with_capacity(255);
    let mut many_names = Vec::with_capacity(254);
    for i in 0..254 {
        let name = format!("M{:03}.esm", i);
        many_cands.push(esm(&name, &[], i as u64 + 1));
        many_names.push(name);
    }
    let mrefs: Vec<&str> = many_names.iter().map(String::as_str).collect();
    many_cands.push(esp("TooManyMasters.esp", &mrefs, 999));
    let oversized_plan = build_standalone_plan(many_cands, &["TooManyMasters.esp"], &custom_policy);
    assert!(matches!(
        KeySession::build(
            &oversized_plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative(),
        ),
        Err(KeyError::MasterTableExceedsRegularRange {
            master_count: 254,
            max_allowed: 253,
            ..
        })
    ));
}

#[test]
fn end_to_end_bytes_format_masters_keys_integration() {
    let base_bytes =
        build_plugin_bytes_with_records(FILE_FLAG_ESM, &[], &[(*b"WEAP", 0x0001_0001)]);
    let light_bytes = build_plugin_bytes_with_records(
        FILE_FLAG_ESL,
        &["Fallout4.esm"],
        &[
            (*b"WEAP", 0x0001_0001),
            (*b"MISC", 0x0100_0801),
            (*b"ACTI", 0x0200_0802),
        ],
    );

    let limits = Limits::load_lab_default();
    let base_meta = extract_plugin_metadata_from_bytes(&base_bytes, limits).expect("base meta");
    let light_meta = extract_plugin_metadata_from_bytes(&light_bytes, limits).expect("light meta");

    let policy = MasterPolicy::fallout4_default();
    let catalog = PluginCatalog::build(
        vec![
            CatalogCandidate::new(b"Fallout4.esm".as_slice(), base_meta)
                .with_revision(SourceRevision(1)),
            CatalogCandidate::new(b"MiniPatch.esl".as_slice(), light_meta)
                .with_revision(SourceRevision(2)),
        ],
        policy.name_policy,
    )
    .expect("catalog");

    let selection = PluginSelection::from_names(["MiniPatch.esl"]);
    let plan = ck_masters::validate_supplied_order_strs(
        &catalog,
        &selection,
        &["Fallout4.esm", "MiniPatch.esl"],
        &policy,
    )
    .expect("supplied plan");

    let session = KeySession::build(
        &plan,
        SessionGeneration::new(7),
        KeyProfile::fallout4_confirmed_external(0x001),
    )
    .expect("session");

    let light_key = make_key("MiniPatch.esl");
    let resolver = session.plugin_resolver(&light_key).expect("resolver");

    let mut walked_form_ids = Vec::new();
    walk_plugin(
        &light_bytes,
        limits,
        SubrecordPolicy::AllowOpaque,
        |event| {
            if let WalkEvent::Record(rec) = event {
                if rec.seq > 0 {
                    walked_form_ids.push((rec.header.record_type, rec.seq, rec.header.form_id));
                }
            }
            Ok(())
        },
    )
    .expect("walk");

    assert_eq!(walked_form_ids.len(), 3);

    let r0 = resolver
        .resolve_u32(
            walked_form_ids[0].2,
            RawFormContext::record_definition(
                Some(walked_form_ids[0].0),
                Some(walked_form_ids[0].1),
            ),
        )
        .expect("r0");
    let k0 = r0.stable_key().expect("k0");
    assert_eq!(k0.namespace(), &make_key("Fallout4.esm"));
    assert_eq!(k0.local().raw(), 0x0001_0001);
    assert_eq!(
        session.stable_to_runtime(k0).expect("rt0").raw(),
        0x0001_0001
    );

    let r1 = resolver
        .resolve_u32(
            walked_form_ids[1].2,
            RawFormContext::record_definition(
                Some(walked_form_ids[1].0),
                Some(walked_form_ids[1].1),
            ),
        )
        .expect("r1");
    let k1 = r1.stable_key().expect("k1");
    assert_eq!(k1.namespace(), &light_key);
    assert_eq!(k1.local().raw(), 0x0000_0801);
    let rt1 = session.stable_to_runtime(k1).expect("rt1");
    assert_eq!(
        rt1,
        RuntimeFormId::from_boundary_u32(SessionGeneration::new(7), 0xFE00_0801)
    );
    assert_eq!(session.runtime_to_stable(rt1).expect("rt1 back"), *k1);

    let r2 = resolver
        .resolve_u32(
            walked_form_ids[2].2,
            RawFormContext::record_definition(
                Some(walked_form_ids[2].0),
                Some(walked_form_ids[2].1),
            ),
        )
        .expect("r2");
    assert_eq!(
        r2.unresolved_status(),
        Some(&UnresolvedStatus::MasterIndexOutOfRange {
            raw_index: 2,
            master_count: 1,
        })
    );
}
