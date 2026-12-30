use ck_fields::{FieldPath, LocalizedStringView, LocalizedTableKind as Kind};
use ck_format::{FourCc, HedrFields};
use ck_io::{ByteSource, ImmutabilityGuarantee, MemorySource, SourceGeneration, SourceIdentity};
use ck_masters::{
    parse_plugin_key, resolve_standalone, CatalogCandidate, LoadOrderPlan, MasterPolicy,
    NamePolicyVersion, PluginCatalog, PluginKey, PluginMetadata, PluginSelection, SelectionEntry,
    SourceRevision,
};
use ck_resources::{
    AbsenceReason, AmbiguityReason, AmbiguousResource, ArchiveId, ArchiveTieOrder, Ba2Archive,
    Ba2FormatType, Ba2SupportPolicy, Ba2VerificationStatus, Ba2Version, ConfigVersion,
    EntryCompression, InvalidationReason, LanguageScope, LanguageTag, LooseEntryId,
    PathPolicyVersion, PolicyProvenance, PrecedencePolicy, ResourceCatalog, ResourceDomain,
    ResourceErrorKind, ResourceLimits, ResourceOperation, ResourceOrigin, ResourcePath,
    StandalonePrecedencePolicy, StandaloneSourceOrder, TexturePolicy,
};
use ck_strings::{
    BoundTable, Error, FieldOrigin, IdStatus, LoadOutcome, LoadedTable, StringField,
    StringReference, TableOptions, TableRequest,
};

pub const POLICY: PathPolicyVersion = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
pub const TARGET_PLUGIN: &str = "Beacon.Synthetic.esp";
pub const MASTER_PLUGIN: &str = "Relay.Synthetic.esm";
pub const AUX_PLUGIN: &str = "Aux.Synthetic.esp";
pub const ARCHIVE_ZZZ: &str = "ZZZ_First - Main.ba2";
pub const ARCHIVE_AAA: &str = "AAA_Second - Main.ba2";
pub const ARCHIVE_SCOPED_FR: &str = "Scoped_FR - Main.ba2";
pub const LOOSE_EN_PATH: &str = "Strings/Beacon.Synthetic_en.STRINGS";
pub const ZZZ_EN_PATH: &str = "STRINGS\\BEACON.SYNTHETIC_EN.STRINGS";
pub const AAA_EN_PATH: &str = "strings/beacon.synthetic_en.strings";

pub struct ArchiveExpect<'a> {
    pub archive_id: ArchiveId,
    pub archive_name: &'a str,
    pub attach_index: usize,
    pub version: Ba2Version,
    pub entry_raw_name: &'a str,
    pub identity: &'a SourceIdentity,
    pub compression: EntryCompression,
    pub logical_len: u64,
}

pub fn lang(tag: &str) -> LanguageTag {
    LanguageTag::parse(tag).unwrap()
}

pub fn plugin_key(name: &str) -> PluginKey {
    parse_plugin_key(name.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap()
}

pub fn make_catalog(active_language: &str) -> ResourceCatalog {
    ResourceCatalog::new(
        POLICY,
        lang(active_language),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    )
}

pub fn make_plan(plugins: &[(&str, u32, SourceRevision)], selected: &[&str]) -> LoadOrderPlan {
    let candidates = plugins
        .iter()
        .map(|(name, flags, rev)| {
            let meta = PluginMetadata::synthetic(
                *flags,
                HedrFields {
                    version_bits: 1.0f32.to_bits(),
                    num_records: 0,
                    next_form_id: 0x800,
                },
                &[],
            );
            CatalogCandidate::new(name.as_bytes().to_vec(), meta).with_revision(*rev)
        })
        .collect();
    let catalog =
        PluginCatalog::build(candidates, NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let selection = PluginSelection::new(
        selected
            .iter()
            .map(|name| SelectionEntry::selected(name.as_bytes().to_vec()))
            .collect(),
    );
    resolve_standalone(&catalog, &selection, &MasterPolicy::fallout4_default()).unwrap()
}

pub fn table_request(plugin: &str, revision: u64, kind: Kind, language: &str) -> TableRequest {
    TableRequest {
        plugin: plugin_key(plugin),
        revision: SourceRevision(revision),
        kind,
        language: lang(language),
    }
}

pub fn string_ref<'a>(
    plugin: &'a PluginKey,
    revision: SourceRevision,
    kind: Kind,
    id: u32,
) -> StringReference<'a> {
    let origin = FieldOrigin {
        plugin,
        revision: Some(revision),
        record_seq: 17,
        path: FieldPath::root(FourCc(*b"FULL"), 0),
    };
    let view = LocalizedStringView::StringId {
        id,
        table: kind,
        source_plugin: plugin.clone(),
        source_revision: Some(revision),
        raw_bytes: id.to_le_bytes(),
    };
    match StringField::from_view(origin, &view).unwrap() {
        StringField::Localized(reference) => reference,
        StringField::Inline { .. } => panic!("expected localized reference"),
    }
}

pub fn pack_table(kind: Kind, entries: &[(u32, &[u8])]) -> Vec<u8> {
    let mut dir = Vec::with_capacity(entries.len() * 8);
    let mut data = Vec::new();
    for (id, payload) in entries {
        dir.extend_from_slice(&id.to_le_bytes());
        dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        if kind != Kind::Strings {
            data.extend_from_slice(&((payload.len() + 1) as u32).to_le_bytes());
        }
        data.extend_from_slice(payload);
        data.push(0);
    }
    let mut out = Vec::with_capacity(8 + dir.len() + data.len());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&dir);
    out.extend_from_slice(&data);
    out
}

fn zlib_stored_block(data: &[u8]) -> Vec<u8> {
    let len = u16::try_from(data.len()).unwrap();
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let mut out = Vec::with_capacity(11 + data.len());
    out.extend_from_slice(&[0x78, 0x01, 0x01]);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    out
}

fn build_general_ba2(version: u32, entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut cursor = (24 + entries.len() * 36) as u64;
    let mut stored = Vec::with_capacity(entries.len());
    let mut offsets = Vec::with_capacity(entries.len());
    for (_, raw, compress) in entries {
        let unpacked = raw.len() as u32;
        let (bytes, packed) = if *compress {
            let z = zlib_stored_block(raw);
            let n = z.len() as u32;
            (z, n)
        } else {
            (raw.to_vec(), 0)
        };
        offsets.push(cursor);
        cursor += bytes.len() as u64;
        stored.push((bytes, packed, unpacked));
    }
    let name_table_offset = if entries.is_empty() { 0 } else { cursor };
    let mut out = Vec::new();
    out.extend_from_slice(b"BTDX");
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(b"GNRL");
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&name_table_offset.to_le_bytes());
    for (idx, (_, packed, unpacked)) in stored.iter().enumerate() {
        out.extend_from_slice(&((idx as u32) + 1).to_le_bytes());
        out.extend_from_slice(b"str\0");
        out.extend_from_slice(&0x2468_1357u32.to_le_bytes());
        out.extend_from_slice(&0x0010_0100u32.to_le_bytes());
        out.extend_from_slice(&offsets[idx].to_le_bytes());
        out.extend_from_slice(&packed.to_le_bytes());
        out.extend_from_slice(&unpacked.to_le_bytes());
        out.extend_from_slice(&0xBAAD_F00Du32.to_le_bytes());
    }
    for (bytes, _, _) in &stored {
        out.extend_from_slice(bytes);
    }
    for (path, _, _) in entries {
        let raw = path.as_bytes();
        out.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        out.extend_from_slice(raw);
    }
    out
}

pub fn open_ba2(
    name: &str,
    version: u32,
    generation: u64,
    entries: &[(&str, &[u8], bool)],
) -> (Ba2Archive, SourceIdentity) {
    let source = MemorySource::from_vec(
        build_general_ba2(version, entries),
        SourceGeneration::new(generation),
    );
    let identity = source.identity().clone();
    let archive = Ba2Archive::open(
        name,
        Box::new(source),
        POLICY,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .unwrap();
    (archive, identity)
}

pub fn register_loose(
    catalog: &mut ResourceCatalog,
    path: &str,
    scope: LanguageScope,
    generation: u64,
    bytes: Vec<u8>,
) -> (LooseEntryId, SourceIdentity) {
    let source = MemorySource::from_vec(bytes, SourceGeneration::new(generation));
    let identity = source.identity().clone();
    let id = catalog.register_loose_source(
        ResourcePath::parse(path, POLICY).unwrap(),
        scope,
        Box::new(source),
    );
    (id, identity)
}

pub fn set_standalone(
    catalog: &mut ResourceCatalog,
    name: &str,
    version: u32,
    source_order: StandaloneSourceOrder,
    archive_tie_order: ArchiveTieOrder,
) -> PolicyProvenance {
    catalog.set_precedence_policy(PrecedencePolicy::StandaloneNonCk(
        StandalonePrecedencePolicy::new(name, version, source_order, archive_tie_order),
    ));
    PolicyProvenance::StandaloneNonCk {
        policy_name: name.to_string(),
        policy_version: version,
        source_order,
        archive_tie_order,
    }
}

pub fn load_found(catalog: &ResourceCatalog, req: &TableRequest) -> LoadedTable {
    match req
        .clone()
        .load(catalog, TableOptions::default(), None)
        .unwrap()
    {
        LoadOutcome::Found(table) => table,
        other => panic!("expected Found table, got {other:?}"),
    }
}

pub fn assert_ambiguous(
    catalog: &ResourceCatalog,
    req: &TableRequest,
    expected_reason: AmbiguityReason,
    expected_candidates: usize,
) -> AmbiguousResource {
    match req
        .clone()
        .load(catalog, TableOptions::default(), None)
        .unwrap()
    {
        LoadOutcome::Ambiguous { request, resource } => {
            assert_eq!(&request, req);
            assert_eq!(resource.reason, expected_reason);
            assert_eq!(resource.candidates.len(), expected_candidates);
            assert_eq!(resource.stamp, catalog.current_stamp());
            resource
        }
        other => panic!("expected Ambiguous, got {other:?}"),
    }
}

pub fn assert_missing_table(
    catalog: &ResourceCatalog,
    req: &TableRequest,
    expected_archives: Option<usize>,
) {
    match req
        .clone()
        .load(catalog, TableOptions::default(), None)
        .unwrap()
    {
        LoadOutcome::Missing { request, resource } => {
            assert_eq!(&request, req);
            assert_eq!(resource.reason, AbsenceReason::NotFoundInActiveSources);
            assert_eq!(resource.stamp.language, req.language);
            if let Some(n) = expected_archives {
                assert_eq!(resource.searched_archives, n);
            }
        }
        other => panic!("expected Missing, got {other:?}"),
    }
}

pub fn assert_stale_bind(
    table: &LoadedTable,
    catalog: &ResourceCatalog,
    matches_reason: impl FnOnce(&InvalidationReason) -> bool,
) {
    match table.bind(catalog) {
        Err(Error::Resource(err)) => match &err.kind {
            ResourceErrorKind::StaleResult { reason } => assert!(matches_reason(reason)),
            other => panic!("expected StaleResult, got {other:?}"),
        },
        other => panic!("expected stale resource error, got {other:?}"),
    }
}

pub fn assert_unique(
    bound: &BoundTable<'_>,
    table: &LoadedTable,
    req: &TableRequest,
    id: u32,
    expected: &[u8],
) {
    let resolved = bound
        .lookup(string_ref(&req.plugin, req.revision, req.kind, id))
        .unwrap();
    assert_eq!(resolved.table_request, req);
    assert_eq!(resolved.resource, table.resource());
    assert_eq!(resolved.entries.status(), IdStatus::Unique);
    assert_eq!(resolved.entries.values().next().unwrap().bytes, expected);
}

pub fn assert_missing(bound: &BoundTable<'_>, req: &TableRequest, id: u32) {
    let resolved = bound
        .lookup(string_ref(&req.plugin, req.revision, req.kind, id))
        .unwrap();
    assert_eq!(resolved.entries.status(), IdStatus::Missing);
    assert_eq!(resolved.entries.values().len(), 0);
}

pub fn assert_archive_winner(
    table: &LoadedTable,
    catalog: &ResourceCatalog,
    expected: &ArchiveExpect<'_>,
    candidate_count: usize,
    provenance: PolicyProvenance,
) {
    let res = table.resource();
    assert_eq!(res.domain, ResourceDomain::Strings);
    assert_eq!(res.operation, ResourceOperation::ReadPayload);
    assert_eq!(res.candidate_count, candidate_count);
    assert_eq!(res.policy_provenance, provenance);
    assert_eq!(res.stamp, catalog.current_stamp());
    assert_eq!(res.range.source_generation, expected.identity.generation());
    assert_eq!(
        res.range.source_instance_id,
        expected.identity.instance_id()
    );
    assert_eq!(res.range.compression, expected.compression);
    assert_eq!(res.range.logical_len, expected.logical_len);
    assert_eq!(
        res.range.immutability,
        ImmutabilityGuarantee::OwnedImmutableMemory
    );
    assert!(matches!(
        &res.origin,
        ResourceOrigin::ArchiveEntry {
            archive_id,
            archive_name,
            attach_index,
            version,
            format: Ba2FormatType::General,
            verification_status: Ba2VerificationStatus::UnverifiedAgainstRealLocalSamples,
            entry_index: 0,
            entry_raw_name,
            identity,
        } if *archive_id == expected.archive_id
            && archive_name == expected.archive_name
            && *attach_index == expected.attach_index
            && *version == expected.version
            && entry_raw_name == expected.entry_raw_name
            && identity == expected.identity
    ));
}
