#![forbid(unsafe_code)]

mod field;
mod table;

use ck_fields::LocalizedTableKind;
use ck_io::CancelToken;
use ck_masters::{PluginKey, SourceRevision};
use ck_resources::{
    AmbiguousResource, DefiniteAbsence, LanguageTag, PathError, ReadOptions, ResolvedResource,
    ResourceCatalog, ResourceDomain, ResourceError, ResourceLookupOutcome, ResourceOperation,
    ResourcePath, ResourceRequest,
};

pub use field::{FieldOrigin, StringField, StringReference};
pub use table::{IdEntries, IdStatus, TableError, TableValue};

#[derive(Debug)]
pub enum Error {
    FieldSourceMismatch,
    FieldIdMismatch,
    UnknownPluginRevision,
    InvalidPluginName,
    InactiveSourceRevision,
    LanguageMismatch,
    ReferenceMismatch,
    Path(PathError),
    Resource(ResourceError),
    Table(TableError),
}

impl From<ResourceError> for Error {
    fn from(error: ResourceError) -> Self {
        Self::Resource(error)
    }
}
impl From<TableError> for Error {
    fn from(error: TableError) -> Self {
        Self::Table(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRequest {
    pub plugin: PluginKey,
    pub revision: SourceRevision,
    pub kind: LocalizedTableKind,
    pub language: LanguageTag,
}

impl TableRequest {
    fn validate(&self, catalog: &ResourceCatalog) -> Result<(), Error> {
        if &self.language != catalog.active_language() {
            return Err(Error::LanguageMismatch);
        }
        let active = catalog.attached_plugin_revisions();
        if !active.is_empty()
            && !active
                .iter()
                .any(|(k, r)| k == &self.plugin && *r == Some(self.revision))
        {
            return Err(Error::InactiveSourceRevision);
        }
        Ok(())
    }

    fn resource_request(&self, catalog: &ResourceCatalog) -> Result<ResourceRequest, Error> {
        let (stem, _) = self
            .plugin
            .raw_name()
            .rsplit_once('.')
            .ok_or(Error::InvalidPluginName)?;
        let extension = match self.kind {
            LocalizedTableKind::Strings => "STRINGS",
            LocalizedTableKind::DlStrings => "DLSTRINGS",
            LocalizedTableKind::IlStrings => "ILSTRINGS",
        };
        let path = format!("Strings/{}_{}.{}", stem, self.language.raw(), extension);
        let path = ResourcePath::parse(&path, catalog.path_policy()).map_err(Error::Path)?;
        Ok(ResourceRequest::new(
            ResourceDomain::Strings,
            ResourceOperation::ReadPayload,
            path,
            self.language.clone(),
        ))
    }

    pub fn load(
        self,
        catalog: &ResourceCatalog,
        options: TableOptions,
        cancel: Option<&CancelToken>,
    ) -> Result<LoadOutcome, Error> {
        table::check_cancel(cancel)?;
        self.validate(catalog)?;
        let request = self.resource_request(catalog)?;
        match catalog.resolve(&request)? {
            ResourceLookupOutcome::NotFound(resource) => Ok(LoadOutcome::Missing {
                request: self,
                resource,
            }),
            ResourceLookupOutcome::Ambiguous(resource) => Ok(LoadOutcome::Ambiguous {
                request: self,
                resource,
            }),
            ResourceLookupOutcome::Found(resource) => {
                let bytes = catalog.read_resolved(
                    &resource,
                    ReadOptions {
                        strict_publication: options.strict_publication,
                        verify_stamp: true,
                    },
                    cancel,
                )?;
                let index = table::Index::parse(bytes, self.kind, options.max_entries, cancel)?;
                Ok(LoadOutcome::Found(LoadedTable {
                    request: self,
                    resource,
                    index,
                    strict_publication: options.strict_publication,
                }))
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TableOptions {
    pub max_entries: u32,
    pub strict_publication: bool,
}

impl Default for TableOptions {
    fn default() -> Self {
        Self {
            max_entries: 1_000_000,
            strict_publication: true,
        }
    }
}

#[derive(Debug)]
pub enum LoadOutcome {
    Found(LoadedTable),
    Missing {
        request: TableRequest,
        resource: DefiniteAbsence,
    },
    Ambiguous {
        request: TableRequest,
        resource: AmbiguousResource,
    },
}

#[derive(Debug)]
pub struct LoadedTable {
    request: TableRequest,
    resource: ResolvedResource,
    index: table::Index,
    strict_publication: bool,
}

impl LoadedTable {
    pub fn request(&self) -> &TableRequest {
        &self.request
    }
    pub fn resource(&self) -> &ResolvedResource {
        &self.resource
    }
    pub fn entry_count(&self) -> usize {
        self.index.len()
    }

    pub fn bind<'a>(&'a self, catalog: &'a ResourceCatalog) -> Result<BoundTable<'a>, Error> {
        self.request.validate(catalog)?;
        catalog.verify_resolution(&self.resource, self.strict_publication)?;
        Ok(BoundTable { table: self })
    }
}

#[derive(Debug)]
pub struct BoundTable<'a> {
    table: &'a LoadedTable,
}

#[derive(Debug)]
pub struct ResolvedString<'field, 'table> {
    pub reference: StringReference<'field>,
    pub table_request: &'table TableRequest,
    pub resource: &'table ResolvedResource,
    pub entries: IdEntries<'table>,
}

impl<'table> BoundTable<'table> {
    pub fn lookup<'field>(
        &self,
        reference: StringReference<'field>,
    ) -> Result<ResolvedString<'field, 'table>, Error> {
        let request = &self.table.request;
        let origin = reference.origin();
        if origin.plugin != &request.plugin
            || origin.revision != Some(request.revision)
            || reference.kind() != request.kind
        {
            return Err(Error::ReferenceMismatch);
        }
        Ok(ResolvedString {
            reference,
            table_request: request,
            resource: &self.table.resource,
            entries: self.table.index.lookup(reference.id()),
        })
    }
}
