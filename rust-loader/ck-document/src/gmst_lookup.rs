use crate::{
    Document, DocumentRevision, Error, FormSelection, GmstData, TypedVersionPayload,
    VersionSelector, MAX_RESULT_ALLOCATION_BYTES,
};
use ck_fields::{FieldPath, LocalizedStringView, LocalizedTableKind};
use ck_format::FourCc;
use ck_resources::{LanguageTag, LookupStamp, ResourceCatalog, ResourceLimits, ResourceOrigin};
use ck_strings::{FieldOrigin, IdStatus, LoadOutcome, StringField, TableOptions, TableRequest};

pub const MAX_GMST_TEXT_BYTES: usize = 4096;

#[derive(Debug)]
pub enum GmstLookupError {
    NotLocalizedString,
    MissingData,
    AmbiguousPluginStem,
    ResourceLimit,
    MissingTable,
    AmbiguousTable,
    ForeignArchive,
    Strings(ck_strings::Error),
}

impl From<ck_strings::Error> for Error {
    fn from(value: ck_strings::Error) -> Self {
        Self::GmstLookup(GmstLookupError::Strings(value))
    }
}

#[derive(Debug)]
pub struct GmstStringLookup {
    pub request: TableRequest,
    pub stamp: LookupStamp,
    pub record_seq: u64,
    pub version_index: usize,
    pub id: u32,
    pub status: IdStatus,
    pub rows: usize,
    pub bytes: Option<Vec<u8>>,
}

impl Document {
    pub fn lookup_gmst_string(
        &self,
        revision: &DocumentRevision,
        selection: &FormSelection,
        selector: VersionSelector,
        language: LanguageTag,
        catalog: &ResourceCatalog,
        max_bytes: usize,
    ) -> Result<GmstStringLookup, Error> {
        use GmstLookupError::*;
        let side = self
            .inspect_typed_version(revision, selection, selector)?
            .version;
        let TypedVersionPayload::GmstV131 { fields, .. } = side.payload else {
            return Err(Error::GmstLookup(NotLocalizedString));
        };
        let data = fields.data.ok_or(Error::GmstLookup(MissingData))?;
        let GmstData::LocalizedStringId(id) = data else {
            return Err(Error::GmstLookup(NotLocalizedString));
        };
        let reg = self.view().ok_or(Error::NoDocument)?.registry();
        let version = reg
            .version(side.provenance.handle)
            .map_err(|_| Error::StaleHandle)?;
        let plugin = reg.plugin(version.plugin_idx).ok_or(Error::StaleHandle)?;
        let stem = plugin.key.canonical_name().rsplit_once('.').map(|v| v.0);
        if reg.plugins().iter().any(|other| {
            other.key != plugin.key
                && other.key.canonical_name().rsplit_once('.').map(|v| v.0) == stem
        }) {
            return Err(Error::GmstLookup(AmbiguousPluginStem));
        }
        let origin = FieldOrigin {
            plugin: &plugin.key,
            revision: plugin.revision,
            record_seq: side.provenance.record_seq,
            path: FieldPath::root(FourCc(*b"DATA"), 0),
        };
        let field = LocalizedStringView::StringId {
            id: id.raw_u32(),
            table: LocalizedTableKind::Strings,
            source_plugin: plugin.key.clone(),
            source_revision: plugin.revision,
            raw_bytes: id.raw_bytes(),
        };
        let StringField::Localized(reference) = StringField::from_view(origin, &field)? else {
            return Err(Error::GmstLookup(NotLocalizedString));
        };
        let request = reference.table_request(language)?;
        if catalog.limits().max_read_bytes > ResourceLimits::default().max_read_bytes {
            return Err(Error::GmstLookup(ResourceLimit));
        }
        if catalog
            .attached_plugin_revisions()
            .iter()
            .map(|(k, r)| (k, *r))
            .ne(reg.plugins().iter().map(|p| (&p.key, p.revision)))
        {
            return Err(ck_strings::Error::InactiveSourceRevision.into());
        }
        let table = match request
            .clone()
            .load(catalog, TableOptions::default(), None)?
        {
            LoadOutcome::Missing { .. } => return Err(Error::GmstLookup(MissingTable)),
            LoadOutcome::Ambiguous { .. } => return Err(Error::GmstLookup(AmbiguousTable)),
            LoadOutcome::Found(table) => table,
        };
        if let ResourceOrigin::ArchiveEntry { archive_id, .. } = &table.resource().origin {
            if catalog
                .attached_plugin_for_archive(*archive_id)
                .is_some_and(|key| key != &plugin.key)
            {
                return Err(Error::GmstLookup(ForeignArchive));
            }
        }
        let result = table.bind(catalog)?.lookup(reference)?;
        let rows = result.entries.values().len();
        let budget_bytes = if rows > 1 {
            MAX_RESULT_ALLOCATION_BYTES
        } else {
            max_bytes.min(MAX_GMST_TEXT_BYTES)
        };
        let requested_bytes = result
            .entries
            .values()
            .fold(0usize, |n, v| n.saturating_add(v.bytes.len()));
        if requested_bytes > budget_bytes {
            return Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            });
        }
        let bytes = if rows == 1 {
            result.entries.values().next().map(|v| v.bytes.to_vec())
        } else {
            None
        };
        Ok(GmstStringLookup {
            request,
            stamp: result.resource.stamp.clone(),
            record_seq: origin.record_seq,
            version_index: side.provenance.version_index,
            id: reference.id(),
            status: result.entries.status(),
            rows,
            bytes,
        })
    }
}
