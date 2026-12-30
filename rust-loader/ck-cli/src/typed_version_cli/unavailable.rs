use super::{format_supported_versions, lists_observed_versions};
use crate::catalog_cli::format_winner_outcome;
use ck_document::{TypedInspectionUnavailable, TypedVersionUnavailable};

pub(crate) fn append_inspector_unavailable(
    lines: &mut Vec<String>,
    reason: &TypedInspectionUnavailable,
) {
    match reason {
        TypedInspectionUnavailable::Inactive { winner, reason } => {
            lines.push(format!(
                "cmd=typed_unavailable kind=inactive winner={} reason={reason}",
                format_winner_outcome(*winner)
            ));
        }
        TypedInspectionUnavailable::Blocked { reason } => {
            lines.push(format!(
                "cmd=typed_unavailable kind=blocked reason={reason}"
            ));
        }
        TypedInspectionUnavailable::UnsupportedRecordType {
            record_type,
            internal_version,
            reason,
        } => {
            lines.push(format!(
                "cmd=typed_unavailable kind=unsupported_record_type type={record_type} version={internal_version} reason={reason}"
            ));
        }
        TypedInspectionUnavailable::UnsupportedInternalVersion {
            record_type,
            internal_version,
            supported_version,
            supported_versions,
            reason,
        } => {
            if lists_observed_versions(&record_type.0) {
                lines.push(format!(
                    "cmd=typed_unavailable kind=unsupported_version type={record_type} version={internal_version} supported_versions={} reason={reason}",
                    format_supported_versions(supported_versions)
                ));
            } else {
                lines.push(format!(
                    "cmd=typed_unavailable kind=unsupported_version type={record_type} version={internal_version} supported_version={supported_version} reason={reason}"
                ));
            }
        }
    }
}

pub(super) fn append_version_unavailable(
    lines: &mut Vec<String>,
    prefix: &str,
    reason: &TypedVersionUnavailable,
) {
    match reason {
        TypedVersionUnavailable::Blocked { reason } => {
            lines.push(format!(
                "cmd=typed_version_unavailable {prefix}kind=blocked reason={reason}"
            ));
        }
        TypedVersionUnavailable::IgnoredVersion { reason } => {
            lines.push(format!(
                "cmd=typed_version_unavailable {prefix}kind=ignored_version reason={reason}"
            ));
        }
        TypedVersionUnavailable::DeletedVersion {
            is_tombstone,
            reason,
        } => {
            lines.push(format!(
                "cmd=typed_version_unavailable {prefix}kind=deleted_version tombstone={is_tombstone} reason={reason}"
            ));
        }
        TypedVersionUnavailable::UnsupportedRecordType {
            record_type,
            internal_version,
            reason,
        } => {
            lines.push(format!(
                "cmd=typed_version_unavailable {prefix}kind=unsupported_record_type type={record_type} version={internal_version} reason={reason}"
            ));
        }
        TypedVersionUnavailable::UnsupportedInternalVersion {
            record_type,
            internal_version,
            supported_version,
            supported_versions,
            reason,
        } => {
            if lists_observed_versions(&record_type.0) {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=unsupported_version type={record_type} version={internal_version} supported_versions={} reason={reason}",
                    format_supported_versions(supported_versions)
                ));
            } else {
                lines.push(format!(
                    "cmd=typed_version_unavailable {prefix}kind=unsupported_version type={record_type} version={internal_version} supported_version={supported_version} reason={reason}"
                ));
            }
        }
    }
}
