use ck_document::{
    AllPendingChangesQuery, CancelControl, Document, DocumentConfig, Error, OpenRequest,
    PendingChange, PendingScope, Phase, PluginInput, SaveAsRequest, TypedInspectionPayload,
};
use ck_edit::CreateGlobError as Failure;
use ck_fields::{build_misc_v131_edid_candidate, misc_v131_edid, GlobEdidError, FOURCC_MISC};
use ck_io::{sha256, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

include!("register_c33/oracle.rs");
include!("register_c33/invalid.rs");
include!("register_c33/cli_workflow.rs");
