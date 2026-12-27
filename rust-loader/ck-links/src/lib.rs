mod avif_246;
mod native;
pub use native::{BaseFingerprint, Builtin, Target};
use std::collections::HashMap;
use std::ops::Range;

use ck_fields::{
    FieldEntryOwned, FieldPath, FieldValueOwned, FormIdFact, OpaqueBlockReason, RecordBodyOwned,
    SchemaCoverage,
};
use ck_format::FourCc;
use ck_keys::{NamespaceRelation, RawFormContext, RawResolution, StableFormKey};
use ck_store::{
    FormHandle, FormRegistry, HandleError, PluginIngestState, VersionHandle, VersionParseState,
    VersionRecord, WinnerOutcome, WinnerPolicy,
};

#[derive(Debug, Default)]
pub struct ExpectedTypes(HashMap<(FourCc, u16, FieldPath), FourCc>);

impl ExpectedTypes {
    pub fn insert(
        &mut self,
        source: FourCc,
        internal_version: u16,
        path: FieldPath,
        target: FourCc,
    ) -> Option<FourCc> {
        self.0.insert((source, internal_version, path), target)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinkError {
    IncompatibleNative(&'static str),
    Handle(HandleError),
    InvalidSource(VersionHandle),
    InvalidReference {
        source: VersionHandle,
        path: FieldPath,
        element: Option<usize>,
    },
}

impl From<HandleError> for LinkError {
    fn from(error: HandleError) -> Self {
        Self::Handle(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Builtin(Builtin),
    Null,
    UnresolvedId,
    AbsentFromRegistry,
    AbsentFromPartialRegistry,
    Winner(WinnerOutcome),
    TypeMismatch {
        winner: VersionHandle,
        actual: FourCc,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Link<'a> {
    pub source: VersionHandle,
    pub path: FieldPath,
    pub element: Option<usize>,
    pub fact: &'a FormIdFact,
    pub expected: Option<FourCc>,
    pub status: Resolution,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Coverage {
    NoActiveWinner,
    FieldsNotRetained(VersionParseState),
    OpaqueRecord(OpaqueBlockReason),
    Parsed {
        schema: SchemaCoverage,
        opaque_fields: Vec<FieldPath>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldPresence {
    NoActiveWinner,
    NotRetained,
    OpaqueRecord,
    NotPresentInParsedRecord,
    OpaqueField,
    KnownNonReference,
    ScalarReference,
    ReferenceArray { elements: usize },
}

#[derive(Debug)]
pub struct SourceLinks {
    pub winner: WinnerOutcome,
    pub coverage: Coverage,
    range: Range<usize>,
}

enum Rows {
    Dense(Vec<Option<SourceLinks>>),
    Sparse(HashMap<FormHandle, SourceLinks>),
}

impl Rows {
    fn new(forms: &[FormHandle]) -> Self {
        if forms
            .iter()
            .all(|h| (h.slot_index() as usize) < forms.len())
        {
            Self::Dense((0..forms.len()).map(|_| None).collect())
        } else {
            Self::Sparse(HashMap::with_capacity(forms.len()))
        }
    }

    fn insert(&mut self, h: FormHandle, row: SourceLinks) {
        match self {
            Self::Dense(rows) => {
                assert!(rows[h.slot_index() as usize].replace(row).is_none());
            }
            Self::Sparse(rows) => {
                rows.insert(h, row);
            }
        }
    }

    fn get(&self, h: FormHandle) -> &SourceLinks {
        match self {
            Self::Dense(rows) => rows[h.slot_index() as usize].as_ref().unwrap(),
            Self::Sparse(rows) => &rows[&h],
        }
    }

    fn get_mut(&mut self, h: FormHandle) -> &mut SourceLinks {
        match self {
            Self::Dense(rows) => rows[h.slot_index() as usize].as_mut().unwrap(),
            Self::Sparse(rows) => rows.get_mut(&h).unwrap(),
        }
    }
}

pub struct LinkGraph<'a> {
    registry: &'a FormRegistry,
    sources: Rows,
    links: Vec<Link<'a>>,
    reverse: HashMap<&'a StableFormKey, Vec<usize>>,
    native: Option<native::Profile>,
    incomplete_catalog: bool,
}

impl<'a> LinkGraph<'a> {
    pub fn build(
        registry: &'a FormRegistry,
        policy: &WinnerPolicy,
        types: &ExpectedTypes,
    ) -> Result<Self, LinkError> {
        Self::build_inner(registry, policy, types, None)
    }

    pub fn build_ck_246(
        registry: &'a FormRegistry,
        policy: &WinnerPolicy,
        types: &ExpectedTypes,
        source: &dyn ck_io::ByteSource,
    ) -> Result<Self, LinkError> {
        Self::build_ck_246_prepared(registry, policy, types, source, None)
    }

    pub fn build_ck_246_prepared(
        registry: &'a FormRegistry,
        policy: &WinnerPolicy,
        types: &ExpectedTypes,
        source: &dyn ck_io::ByteSource,
        fingerprint: Option<BaseFingerprint<'_>>,
    ) -> Result<Self, LinkError> {
        let native = native::Profile::verify(registry, policy, source, fingerprint)?;
        Self::build_inner(registry, policy, types, Some(native))
    }

    fn build_inner(
        registry: &'a FormRegistry,
        policy: &WinnerPolicy,
        types: &ExpectedTypes,
        native: Option<native::Profile>,
    ) -> Result<Self, LinkError> {
        let forms = registry.forms_in_canonical_key_order();
        let mut graph = Self {
            registry,
            native,
            sources: Rows::new(forms),
            links: Vec::new(),
            reverse: HashMap::new(),
            incomplete_catalog: !registry.unkeyed_records_in_load_order().is_empty()
                || registry
                    .plugins()
                    .iter()
                    .any(|p| p.ingest_state != PluginIngestState::Completed),
        };
        for &form in forms {
            graph.sources.insert(
                form,
                SourceLinks {
                    winner: registry.resolve_winner(form, policy)?,
                    coverage: Coverage::NoActiveWinner,
                    range: 0..0,
                },
            );
        }
        for &form in forms {
            if let Some(vh) = graph.sources.get(form).winner.active_version() {
                let start = graph.links.len();
                let coverage = graph.collect(registry.version(vh)?, types)?;
                let row = graph.sources.get_mut(form);
                row.coverage = coverage;
                row.range = start..graph.links.len();
            }
        }
        Ok(graph)
    }

    pub fn replace(
        &mut self,
        registry: &'a FormRegistry,
        policy: &WinnerPolicy,
        types: &ExpectedTypes,
    ) -> Result<(), LinkError> {
        *self = Self::build(registry, policy, types)?;
        Ok(())
    }

    pub fn registry(&self) -> &'a FormRegistry {
        self.registry
    }

    pub fn catalog_is_partial(&self) -> bool {
        self.incomplete_catalog
    }

    pub fn row(&self, handle: FormHandle) -> Result<&SourceLinks, HandleError> {
        self.registry.form(handle)?;
        Ok(self.sources.get(handle))
    }

    pub fn direct(&self, handle: FormHandle) -> Result<&[Link<'a>], HandleError> {
        Ok(&self.links[self.row(handle)?.range.clone()])
    }

    pub fn field_presence(
        &self,
        source: FormHandle,
        path: FieldPath,
    ) -> Result<FieldPresence, HandleError> {
        let Some(winner) = self.row(source)?.winner.active_version() else {
            return Ok(FieldPresence::NoActiveWinner);
        };
        let Some(fields) = self.registry.version(winner)?.retained_fields() else {
            return Ok(FieldPresence::NotRetained);
        };
        let RecordBodyOwned::Parsed { entries, .. } = &fields.body else {
            return Ok(FieldPresence::OpaqueRecord);
        };
        Ok(match entries.iter().find(|entry| entry.path() == path) {
            None => FieldPresence::NotPresentInParsedRecord,
            Some(FieldEntryOwned::Opaque(_)) => FieldPresence::OpaqueField,
            Some(FieldEntryOwned::Known {
                value: FieldValueOwned::FormIdRef(_),
                ..
            }) => FieldPresence::ScalarReference,
            Some(FieldEntryOwned::Known {
                value: FieldValueOwned::FormIdArray(array),
                ..
            }) => FieldPresence::ReferenceArray {
                elements: array.len(),
            },
            Some(FieldEntryOwned::Known { .. }) => FieldPresence::KnownNonReference,
        })
    }

    pub fn links(&self) -> &[Link<'a>] {
        &self.links
    }

    pub fn incoming(&self, key: &StableFormKey) -> impl Iterator<Item = &Link<'a>> {
        self.reverse
            .get(key)
            .into_iter()
            .flatten()
            .map(|&index| &self.links[index])
    }

    fn collect(
        &mut self,
        version: &'a VersionRecord,
        types: &ExpectedTypes,
    ) -> Result<Coverage, LinkError> {
        let Some(fields) = version.retained_fields() else {
            return Ok(Coverage::FieldsNotRetained(version.parse_state));
        };
        let plugin = self
            .registry
            .plugin(version.plugin_idx)
            .ok_or(LinkError::InvalidSource(version.handle))?;
        let form = self.registry.form(version.form_handle)?;
        let header = fields
            .form_id
            .as_form()
            .ok_or(LinkError::InvalidSource(version.handle))?;
        if fields.plugin_key != plugin.key
            || fields.source_revision != plugin.revision
            || fields.source_slot != plugin.slot
            || fields.record_seq != version.record_seq
            || fields.header != version.raw_header
            || fields.span_space != version.span_space
            || header.raw.source_plugin() != &plugin.key
            || header.raw.source_revision() != plugin.revision
            || header.raw.raw() != version.raw_form_id()
            || header.source_slot != plugin.slot
            || header.raw != *header.resolution.raw()
            || header.stable_key() != Some(&form.stable_key)
            || header.session_key != Some(form.session_key)
        {
            return Err(LinkError::InvalidSource(version.handle));
        }
        let (schema_coverage, entries) = match &fields.body {
            RecordBodyOwned::OpaqueRecord { reason, .. } => {
                return Ok(Coverage::OpaqueRecord(*reason))
            }
            RecordBodyOwned::Parsed {
                schema_coverage,
                entries,
            } => (schema_coverage, entries),
        };
        let mut opaque_fields = Vec::new();
        for entry in entries {
            let (path, framing, facts, array) = match entry {
                FieldEntryOwned::Opaque(o) => {
                    opaque_fields.push(o.path);
                    continue;
                }
                FieldEntryOwned::Known {
                    path,
                    framing,
                    value: FieldValueOwned::FormIdRef(f),
                } => (*path, framing, std::slice::from_ref(f), false),
                FieldEntryOwned::Known {
                    path,
                    framing,
                    value: FieldValueOwned::FormIdArray(fs),
                } => (*path, framing, fs.as_slice(), true),
                _ => continue,
            };
            let expected = types
                .0
                .get(&(version.record_type(), fields.header.internal_version, path))
                .copied();
            for (i, fact) in facts.iter().enumerate() {
                let element = array.then_some(i);
                let invalid = || LinkError::InvalidReference {
                    source: version.handle,
                    path,
                    element,
                };
                let offset = u64::try_from(i)
                    .ok()
                    .and_then(|i| i.checked_mul(4))
                    .and_then(|d| framing.data_span.offset.checked_add(d))
                    .ok_or_else(invalid)?;
                let context = RawFormContext::field_reference(
                    Some(version.record_type()),
                    Some(framing.tag),
                    Some(version.record_seq),
                    Some(offset),
                );
                if fact.raw.context() != context
                    || fact.source_slot != plugin.slot
                    || !fact.raw.same_mast_context(&header.raw)
                    || fact.resolution.raw() != &fact.raw
                    || framing.space != fields.span_space
                    || path.leaf().tag != framing.tag
                {
                    return Err(invalid());
                }
                let status = match &fact.resolution {
                    RawResolution::Null { .. }
                        if fact.session_key.is_none() && fact.raw_u32() == 0 =>
                    {
                        Resolution::Null
                    }
                    RawResolution::Unresolved { .. } if fact.session_key.is_none() => {
                        if let Some(target) = self.native.as_ref().and_then(|n| {
                            n.globals.get(&fact.raw_u32()).filter(|_| {
                                n.owner == version.handle
                                    && framing.tag.0 == *b"LNAM"
                                    && matches!(
                                        fact.resolution,
                                        RawResolution::Unresolved {
                                            status:
                                                ck_keys::UnresolvedStatus::MasterIndexOutOfRange {
                                                    raw_index: 1,
                                                    master_count: 0
                                                },
                                            ..
                                        }
                                    )
                            })
                        }) {
                            let form = self.registry.form(*target)?;
                            self.reverse
                                .entry(&form.stable_key)
                                .or_default()
                                .push(self.links.len());
                            let winner = self.sources.get(*target).winner;
                            match (expected, winner.active_version()) {
                                (Some(wanted), Some(v))
                                    if self.registry.version(v)?.record_type() != wanted =>
                                {
                                    Resolution::TypeMismatch {
                                        winner: v,
                                        actual: self.registry.version(v)?.record_type(),
                                    }
                                }
                                _ => Resolution::Winner(winner),
                            }
                        } else {
                            Resolution::UnresolvedId
                        }
                    }
                    RawResolution::Resolved(r) => {
                        let session = fact.session_key.ok_or_else(invalid)?;
                        let namespace = self
                            .registry
                            .plugin_by_key(r.stable_key.namespace())
                            .ok_or_else(invalid)?;
                        let raw = &fact.raw;
                        let index = usize::from(raw.high_byte());
                        let masters = raw.mast_version().masters();
                        let namespace_matches = match r.relation {
                            NamespaceRelation::SelfPlugin => {
                                index == masters.len() && namespace.key == plugin.key
                            }
                            NamespaceRelation::Master { mast_index } => {
                                index == mast_index && masters.get(index) == Some(&namespace.key)
                            }
                        };
                        if !namespace_matches
                            || raw.low_24() != session.local().raw()
                            || session.plugin_slot() != namespace.slot
                            || session.local() != r.stable_key.local()
                            || session.class() != r.target_class
                            || r.provenance.id_namespace != *r.stable_key.namespace()
                            || r.provenance.layer_plugin != plugin.key
                        {
                            return Err(invalid());
                        }
                        let status = match self
                            .registry
                            .form_handle_by_session_key(session)
                            .map_err(|_| invalid())?
                        {
                            None if self.incomplete_catalog => {
                                Resolution::AbsentFromPartialRegistry
                            }
                            None => self
                                .native
                                .as_ref()
                                .and_then(|_| Builtin::from_key(&r.stable_key))
                                .filter(|b| expected.is_none_or(|t| t == b.kind()))
                                .map_or(Resolution::AbsentFromRegistry, Resolution::Builtin),
                            Some(handle) => {
                                let winner = self.sources.get(handle).winner;
                                match (expected, winner.active_version()) {
                                    (Some(wanted), Some(v))
                                        if self.registry.version(v)?.record_type() != wanted =>
                                    {
                                        Resolution::TypeMismatch {
                                            winner: v,
                                            actual: self.registry.version(v)?.record_type(),
                                        }
                                    }
                                    _ => Resolution::Winner(winner),
                                }
                            }
                        };
                        self.reverse
                            .entry(&r.stable_key)
                            .or_default()
                            .push(self.links.len());
                        status
                    }
                    _ => return Err(invalid()),
                };
                self.links.push(Link {
                    source: version.handle,
                    path,
                    element,
                    fact,
                    expected,
                    status,
                });
            }
        }
        Ok(Coverage::Parsed {
            schema: *schema_coverage,
            opaque_fields,
        })
    }
}
