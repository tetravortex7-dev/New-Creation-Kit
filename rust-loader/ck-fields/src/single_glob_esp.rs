use ck_format::{ByteSpan, HedrFields, Limits, FOURCC_HEDR, HEDR_DATA_SIZE};
use ck_io::{MemorySource, SourceGeneration};
use ck_keys::{
    CompleteFormOccupancy, KeyError, KeyProfile, KeySession, SessionGeneration, StableFormKey,
};
use ck_masters::{
    empty_esp, resolve_standalone, MasterError, MasterPolicy, PluginCatalog, PluginSelection,
};

use crate::{
    build_glob_v131_group_candidate, inspect_plugin_source, FieldError, GlobCandidateError,
    TrustedPlanSnapshot, FALLOUT4_INTERNAL_VERSION,
};

const FIRST_LOCAL: u32 = 0x800;
const HEADER_BYTES: usize = 42;
const TOP_LEVEL_GROUPS: u32 = 1;
const CHILD_RECORDS: u32 = 1;

#[derive(Debug, PartialEq, Eq)]
pub struct SingleGlobEsp {
    pub key: StableFormKey,
    pub bytes: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SingleGlobEspError {
    Header(empty_esp::Error),
    Binding(FieldError),
    Plan(MasterError),
    Session(KeyError),
    Group(GlobCandidateError),
    UnexpectedLayout,
    SizeOverflow,
    OutputLimit { required: usize, limit: usize },
    AllocationFailed,
}

pub fn build_single_glob_esp(
    destination: &str,
    edid: &str,
    fltv: f32,
    max_bytes: usize,
) -> Result<SingleGlobEsp, SingleGlobEspError> {
    use SingleGlobEspError::*;

    let empty = empty_esp::EmptyEsp {
        destination,
        internal_version: FALLOUT4_INTERNAL_VERSION,
        version_bits: 1.0f32.to_bits(),
        next_form_id: FIRST_LOCAL,
        masters: &[],
    }
    .serialize(HEADER_BYTES)
    .map_err(Header)?;
    if empty.len() != HEADER_BYTES {
        return Err(UnexpectedLayout);
    }
    let source = MemorySource::from_vec(empty, SourceGeneration::new(1));
    let snapshot = inspect_plugin_source(
        &source,
        destination.as_bytes(),
        None,
        Limits::load_lab_default(),
    )
    .map_err(Binding)?;
    let metadata = snapshot.metadata();
    if metadata.hedr_span != ByteSpan::new(30, 12)
        || metadata.subrecord_count != 1
        || !metadata.masters.is_empty()
        || metadata.hedr.num_records != 0
        || metadata.hedr.next_form_id != FIRST_LOCAL
    {
        return Err(UnexpectedLayout);
    }
    let policy = MasterPolicy::default();
    let catalog = PluginCatalog::build(vec![snapshot.to_catalog_candidate()], policy.name_policy)
        .map_err(Plan)?;
    let selection = PluginSelection::new(Vec::new()).with_active(destination);
    let plan = resolve_standalone(&catalog, &selection, &policy).map_err(Plan)?;
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .map_err(Session)?;
    let trusted = TrustedPlanSnapshot::build(
        &plan,
        &session,
        policy.mast_nul_policy,
        std::slice::from_ref(&snapshot),
    )
    .map_err(Binding)?;
    let [own] = session.plugins() else {
        return Err(UnexpectedLayout);
    };
    let context = trusted
        .bind_source(&session, &own.key, &source)
        .map_err(Binding)?
        .context();
    let occupancy = CompleteFormOccupancy {
        active: &[],
        deleted: &[],
        reserved: &[],
    };
    let group = build_glob_v131_group_candidate(context, FIRST_LOCAL, occupancy, edid, fltv)
        .map_err(Group)?;
    let required = HEADER_BYTES
        .checked_add(group.bytes.len())
        .filter(|n| (108..=362).contains(n))
        .ok_or(SizeOverflow)?;
    if required > max_bytes {
        return Err(OutputLimit {
            required,
            limit: max_bytes,
        });
    }
    let hedr = HedrFields {
        version_bits: metadata.hedr.version_bits,
        num_records: TOP_LEVEL_GROUPS + CHILD_RECORDS,
        next_form_id: group.key.local().raw().checked_add(1).ok_or(SizeOverflow)?,
    };
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(required)
        .map_err(|_| AllocationFailed)?;
    metadata.header.write_to(&mut bytes);
    bytes.extend_from_slice(&FOURCC_HEDR.0);
    bytes.extend_from_slice(&HEDR_DATA_SIZE.to_le_bytes());
    hedr.write_to(&mut bytes);
    if bytes.len() != HEADER_BYTES {
        return Err(UnexpectedLayout);
    }
    bytes.extend_from_slice(&group.bytes);
    Ok(SingleGlobEsp {
        key: group.key,
        bytes,
    })
}
