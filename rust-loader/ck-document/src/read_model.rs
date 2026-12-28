use crate::command::Error;
use ck_fields::SchemaCoverage;
use ck_format::FourCc;
use ck_store::{FormRegistry, FormTypeState, VersionParseState, VersionRecord, WinnerOutcome};
use std::fmt;
use std::mem::size_of;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

pub const MAX_RESULT_ALLOCATION_BYTES: usize = 1 << 20;
pub const MAX_CONFLICTING_TYPES_SHOWN: usize = 16;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SharedName(Arc<str>);

impl SharedName {
    pub(crate) fn from_str(value: &str) -> Self {
        Self(Arc::from(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for SharedName {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<str> for SharedName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SharedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for SharedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl PartialEq<str> for SharedName {
    fn eq(&self, other: &str) -> bool {
        &*self.0 == other
    }
}

impl PartialEq<&str> for SharedName {
    fn eq(&self, other: &&str) -> bool {
        &*self.0 == *other
    }
}

impl PartialEq<String> for SharedName {
    fn eq(&self, other: &String) -> bool {
        &*self.0 == other.as_str()
    }
}

pub(crate) fn builtin_fallout4_namespace() -> SharedName {
    static NAME: OnceLock<SharedName> = OnceLock::new();
    NAME.get_or_init(|| SharedName::from_str("fallout4.esm"))
        .clone()
}

pub(crate) fn unknown_plugin_name() -> SharedName {
    static NAME: OnceLock<SharedName> = OnceLock::new();
    NAME.get_or_init(|| SharedName::from_str("?")).clone()
}

pub(crate) struct ResultBudget {
    used: usize,
    limit: usize,
}

impl ResultBudget {
    pub(crate) const fn new(limit: usize) -> Self {
        Self { used: 0, limit }
    }

    pub(crate) fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        let next = self
            .used
            .checked_add(bytes)
            .ok_or(Error::ResultBudgetExceeded {
                requested_bytes: usize::MAX,
                budget_bytes: self.limit,
            })?;
        if next > self.limit {
            return Err(Error::ResultBudgetExceeded {
                requested_bytes: next,
                budget_bytes: self.limit,
            });
        }
        self.used = next;
        Ok(())
    }

    pub(crate) const fn used(&self) -> usize {
        self.used
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvenEditorIdStatus {
    Proven(String),
    BuiltinProfile(&'static str),
    Empty,
    Absent,
    UnavailableOpaqueRecord,
    UnavailableNotInSchema,
    UnavailableNoActiveWinner,
}

impl ProvenEditorIdStatus {
    pub fn as_proven_text(&self) -> Option<&str> {
        match self {
            Self::Proven(text) => Some(text.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormTypeSummary {
    Uniform(FourCc),
    Conflicting {
        first_type: FourCc,
        distinct_types: Vec<FourCc>,
        total_distinct_types: usize,
        truncated: bool,
    },
}

pub(crate) fn form_type_summary(
    type_state: &FormTypeState,
    budget: &mut ResultBudget,
) -> Result<FormTypeSummary, Error> {
    match type_state {
        FormTypeState::Uniform(ty) => Ok(FormTypeSummary::Uniform(*ty)),
        FormTypeState::Conflicting {
            first_type,
            distinct_types,
        } => {
            let total_distinct_types = distinct_types.len();
            let shown = total_distinct_types.min(MAX_CONFLICTING_TYPES_SHOWN);
            budget.charge(shown * size_of::<FourCc>())?;
            let mut out = Vec::with_capacity(shown);
            out.extend_from_slice(&distinct_types[..shown]);
            Ok(FormTypeSummary::Conflicting {
                first_type: *first_type,
                distinct_types: out,
                total_distinct_types,
                truncated: total_distinct_types > shown,
            })
        }
    }
}

pub(crate) fn proven_edid_for_version(
    ver: &VersionRecord,
    budget: &mut ResultBudget,
) -> Result<ProvenEditorIdStatus, Error> {
    if let Some(edid) = ver.editor_id() {
        if edid.is_empty_text() {
            Ok(ProvenEditorIdStatus::Empty)
        } else {
            let text = String::from_utf8_lossy(edid.text_bytes());
            budget.charge(text.len())?;
            Ok(ProvenEditorIdStatus::Proven(text.into_owned()))
        }
    } else {
        Ok(match ver.parse_state {
            VersionParseState::OpaqueRecord { .. } => ProvenEditorIdStatus::UnavailableOpaqueRecord,
            VersionParseState::Parsed {
                schema_coverage: SchemaCoverage::Partial,
                ..
            } => ProvenEditorIdStatus::UnavailableNotInSchema,
            VersionParseState::Parsed {
                schema_coverage: SchemaCoverage::Complete,
                ..
            } => ProvenEditorIdStatus::Absent,
        })
    }
}

pub(crate) fn proven_edid_for_form(
    reg: &FormRegistry,
    winner: WinnerOutcome,
    budget: &mut ResultBudget,
) -> Result<ProvenEditorIdStatus, Error> {
    match winner.active_version().and_then(|vh| reg.version(vh).ok()) {
        Some(ver) => proven_edid_for_version(ver, budget),
        None => Ok(ProvenEditorIdStatus::UnavailableNoActiveWinner),
    }
}
