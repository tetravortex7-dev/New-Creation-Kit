use std::collections::BTreeMap;

use crate::error::{MasterError, MasterErrorKind};
use crate::identity::{parse_plugin_key, NamePolicyVersion, PluginKey, SourceRevision};
use crate::metadata::PluginMetadata;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CatalogPluginId(pub usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCandidate {
    pub raw_name: Vec<u8>,
    pub revision: Option<SourceRevision>,
    pub metadata: PluginMetadata,
}

impl CatalogCandidate {
    pub fn new(raw_name: impl Into<Vec<u8>>, metadata: PluginMetadata) -> Self {
        Self {
            raw_name: raw_name.into(),
            revision: None,
            metadata,
        }
    }

    pub fn with_revision(mut self, revision: SourceRevision) -> Self {
        self.revision = Some(revision);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPlugin {
    pub id: CatalogPluginId,
    pub key: PluginKey,
    pub revision: Option<SourceRevision>,
    pub metadata: PluginMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogLookup {
    ExactMatch(CatalogPluginId),
    CaseFoldedMatch {
        id: CatalogPluginId,
        catalog_raw: String,
    },
    CaseMismatch {
        catalog_raw: String,
    },
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCatalog {
    policy: NamePolicyVersion,
    plugins: Vec<CatalogPlugin>,
    by_ascii_folded: BTreeMap<String, CatalogPluginId>,
}

impl PluginCatalog {
    pub fn build(
        candidates: Vec<CatalogCandidate>,
        policy: NamePolicyVersion,
    ) -> Result<Self, MasterError> {
        let mut plugins: Vec<CatalogPlugin> = Vec::with_capacity(candidates.len());
        let mut by_ascii_folded: BTreeMap<String, CatalogPluginId> = BTreeMap::new();

        for candidate in candidates {
            let key = parse_plugin_key(&candidate.raw_name, policy).map_err(|reason| {
                MasterError::new(MasterErrorKind::InvalidPluginName {
                    raw_bytes: candidate.raw_name.clone(),
                    reason,
                })
            })?;

            let folded = key.ascii_folded().into_owned();
            if let Some(&existing_id) = by_ascii_folded.get(&folded) {
                let existing = &plugins[existing_id.0];
                if existing.key.raw_name() == key.raw_name() {
                    return Err(MasterError::new(
                        MasterErrorKind::DuplicateCatalogCandidate {
                            first_raw: existing.key.raw_name().to_owned(),
                            duplicate_raw: key.raw_name().to_owned(),
                        },
                    ));
                }
                return Err(MasterError::new(MasterErrorKind::CatalogCaseCollision {
                    first_raw: existing.key.raw_name().to_owned(),
                    colliding_raw: key.raw_name().to_owned(),
                }));
            }

            let id = CatalogPluginId(plugins.len());
            by_ascii_folded.insert(folded, id);
            plugins.push(CatalogPlugin {
                id,
                key,
                revision: candidate.revision,
                metadata: candidate.metadata,
            });
        }

        Ok(Self {
            policy,
            plugins,
            by_ascii_folded,
        })
    }

    pub const fn policy(&self) -> NamePolicyVersion {
        self.policy
    }

    pub fn len(&self) -> usize {
        self.plugins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }

    pub fn plugins(&self) -> &[CatalogPlugin] {
        &self.plugins
    }

    pub fn get(&self, id: CatalogPluginId) -> &CatalogPlugin {
        &self.plugins[id.0]
    }

    pub fn lookup_key(&self, key: &PluginKey) -> Result<CatalogLookup, MasterError> {
        if key.policy() != self.policy {
            return Err(MasterError::new(MasterErrorKind::PolicyMismatch {
                catalog_policy: self.policy,
                requested_policy: key.policy(),
            }));
        }
        let folded = key.ascii_folded();
        let Some(&id) = self.by_ascii_folded.get(folded.as_ref()) else {
            return Ok(CatalogLookup::NotFound);
        };
        let entry = &self.plugins[id.0];
        if entry.key.raw_name() == key.raw_name() {
            Ok(CatalogLookup::ExactMatch(id))
        } else {
            match self.policy {
                NamePolicyVersion::AsciiCaseInsensitiveV1 => Ok(CatalogLookup::CaseFoldedMatch {
                    id,
                    catalog_raw: entry.key.raw_name().to_owned(),
                }),
                NamePolicyVersion::ExactAsciiV1 => Ok(CatalogLookup::CaseMismatch {
                    catalog_raw: entry.key.raw_name().to_owned(),
                }),
            }
        }
    }

    pub fn lookup_raw(&self, raw_bytes: &[u8]) -> Result<CatalogLookup, MasterError> {
        let key = parse_plugin_key(raw_bytes, self.policy).map_err(|reason| {
            MasterError::new(MasterErrorKind::InvalidPluginName {
                raw_bytes: raw_bytes.to_vec(),
                reason,
            })
        })?;
        self.lookup_key(&key)
    }
}
