use ck_fields::{FieldPath, LocalizedStringOwned, LocalizedStringView, LocalizedTableKind};
use ck_masters::{PluginKey, SourceRevision};
use ck_resources::LanguageTag;

use crate::{Error, TableRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldOrigin<'a> {
    pub plugin: &'a PluginKey,
    pub revision: Option<SourceRevision>,
    pub record_seq: u64,
    pub path: FieldPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringReference<'a> {
    origin: FieldOrigin<'a>,
    id: u32,
    kind: LocalizedTableKind,
    raw_bytes: [u8; 4],
}

impl<'a> StringReference<'a> {
    pub fn origin(&self) -> FieldOrigin<'a> {
        self.origin
    }
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn kind(&self) -> LocalizedTableKind {
        self.kind
    }
    pub fn raw_bytes(&self) -> [u8; 4] {
        self.raw_bytes
    }

    pub fn table_request(&self, language: LanguageTag) -> Result<TableRequest, Error> {
        Ok(TableRequest {
            plugin: self.origin.plugin.clone(),
            revision: self.origin.revision.ok_or(Error::UnknownPluginRevision)?,
            kind: self.kind,
            language,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum StringField<'a> {
    Inline {
        origin: FieldOrigin<'a>,
        raw_bytes: &'a [u8],
    },
    Localized(StringReference<'a>),
}

impl<'a> StringField<'a> {
    pub fn from_view(
        origin: FieldOrigin<'a>,
        value: &LocalizedStringView<'a>,
    ) -> Result<Self, Error> {
        match value {
            LocalizedStringView::Inline { raw_bytes } => Ok(Self::Inline { origin, raw_bytes }),
            LocalizedStringView::StringId {
                id,
                table,
                source_plugin,
                source_revision,
                raw_bytes,
            } => Self::reference(
                origin,
                *id,
                *table,
                source_plugin,
                *source_revision,
                *raw_bytes,
            ),
        }
    }

    pub fn from_owned(
        origin: FieldOrigin<'a>,
        value: &'a LocalizedStringOwned,
    ) -> Result<Self, Error> {
        match value {
            LocalizedStringOwned::Inline { raw_bytes } => Ok(Self::Inline { origin, raw_bytes }),
            LocalizedStringOwned::StringId {
                id,
                table,
                source_plugin,
                source_revision,
                raw_bytes,
            } => Self::reference(
                origin,
                *id,
                *table,
                source_plugin,
                *source_revision,
                *raw_bytes,
            ),
        }
    }

    fn reference(
        origin: FieldOrigin<'a>,
        id: u32,
        kind: LocalizedTableKind,
        plugin: &PluginKey,
        revision: Option<SourceRevision>,
        raw_bytes: [u8; 4],
    ) -> Result<Self, Error> {
        if origin.plugin != plugin || origin.revision != revision {
            return Err(Error::FieldSourceMismatch);
        }
        if id != u32::from_le_bytes(raw_bytes) {
            return Err(Error::FieldIdMismatch);
        }
        Ok(Self::Localized(StringReference {
            origin,
            id,
            kind,
            raw_bytes,
        }))
    }
}
