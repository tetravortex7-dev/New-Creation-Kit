use ck_document::{
    AllPendingChangesQuery, CancelControl, Document, DocumentConfig, Error, FlstEditError,
    FormHandle, IncomingReferenceCoverage, LoadProfile, OpenRequest, OutgoingQuery, OutgoingSource,
    OwnFormError, PendingChange, PendingScope, Phase, PluginInput, ProjectionValidation,
    SaveAsRequest, Scope, MAX_FLST_SLOTS,
};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

include!("register_c32/oracle.rs");
include!("register_c32/invalid.rs");
include!("register_c32/capacity.rs");
include!("register_c32/cli_workflow.rs");
