use ck_document::Error;

pub(crate) fn format_error(err: &Error) -> String {
    match err {
        Error::GmstLookup(e) => format!("error=GmstLookup reason={e:?}"),
        Error::OwnForm(e) => format!("error=OwnForm reason={e:?}"),
        Error::Creation(e) => format!("error=Creation reason={e:?}"),
        Error::GlobEdid(e) => format!("error=GlobEdid reason={e:?}"),
        Error::FlstEdit(e) => format!("error=FlstEdit reason={e:?}"),
        Error::NoDocument => "error=NoDocument".into(),
        Error::StaleRevision => "error=StaleRevision".into(),
        Error::StaleCursor => "error=StaleCursor".into(),
        Error::CursorFilterMismatch => "error=CursorFilterMismatch".into(),
        Error::StaleHandle => "error=StaleHandle".into(),
        Error::FormNotFound => "error=FormNotFound".into(),
        Error::NoSelection => "error=NoSelection".into(),
        Error::InvalidQuery(msg) => format!("error=InvalidQuery detail={msg:?}"),
        Error::BatchReplayBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => format!(
            "error=BatchReplayBudgetExceeded requested_bytes={requested_bytes} budget_bytes={budget_bytes}"
        ),
        Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => format!(
            "error=ResultBudgetExceeded requested_bytes={requested_bytes} budget_bytes={budget_bytes}"
        ),
        Error::MalformedRecord(err) => format!(
            "error=MalformedRecord type={} internal_version={} plugin={} record_seq={} header_offset={} kind={:?} detail={:?}",
            err.record_type,
            err.internal_version,
            err.plugin,
            err.record_seq,
            err.header_offset,
            err.kind,
            err.detail
        ),
        Error::UnsavedChanges => "error=UnsavedChanges".into(),
        Error::InvalidSelection(msg) => format!("error=InvalidSelection detail={msg:?}"),
        Error::SourceBudgetExceeded {
            plugin,
            size,
            remaining,
        } => format!(
            "error=SourceBudgetExceeded plugin={plugin:?} size={size} remaining={remaining}"
        ),
        Error::SourceLoad { plugin, detail } => {
            format!("error=SourceLoad plugin={plugin:?} detail={detail:?}")
        }
        Error::Cancelled { phase, diagnostics } => format!(
            "error=Cancelled phase={phase:?} phases_started={} validation_samples={}",
            diagnostics.phases_started.len(),
            diagnostics.validation_samples.len()
        ),
        Error::OpenFailed {
            phase,
            detail,
            diagnostics,
        } => {
            let counts = diagnostics.scope_counts.unwrap_or_default();
            format!(
                "error=OpenFailed phase={phase:?} detail={detail:?} blocked={} diagnostics={} samples={}",
                counts.blocked,
                counts.diagnostics,
                diagnostics.validation_samples.len()
            )
        }
        Error::Edit(e) => format!("error=Edit reason={e:?}"),
        Error::Save(e) => format!("error=Save reason={e:?}"),
        Error::ReopenFailedAfterSave { saved, source } => format!(
            "error=ReopenFailedAfterSave saved={:?} inner=({})",
            saved.output,
            format_error(source)
        ),
        Error::RevisionExhausted => "error=RevisionExhausted".into(),
        Error::Unsupported(f) => format!("error=Unsupported feature={f:?}"),
    }
}
