use super::types::{TypedRecordError, TypedRecordErrorKind};
use crate::command::Error;
use crate::read_model::SharedName;
use ck_fields::{TypedInspectError, TypedInspectErrorKind};
use ck_store::VersionRecord;

pub(super) fn map_typed_inspect_error(
    err: TypedInspectError,
    ver: &VersionRecord,
    plugin: SharedName,
) -> Error {
    match err.kind {
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => Error::ResultBudgetExceeded {
            requested_bytes: usize::try_from(requested_bytes).unwrap_or(usize::MAX),
            budget_bytes: usize::try_from(budget_bytes).unwrap_or(usize::MAX),
        },
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } => Error::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        },
        other => {
            let kind = match other {
                TypedInspectErrorKind::UnsupportedSndrLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedSndrLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedSounLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedSounLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedAddnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedAddnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedTxstLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedTxstLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedTreeLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedTreeLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedDebrLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedDebrLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFlorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedFlorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedMsttLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedMsttLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedScolLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedScolLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedGrasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedGrasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFurnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedFurnLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedContLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedActiLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedActiLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedDoorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedDoorLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedStatLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedStatLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedMiscLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedMiscLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedNpcLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedNpcLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedClasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                } => TypedRecordErrorKind::UnsupportedClasLayout {
                    tag,
                    subrecord_index,
                    offset,
                    reason,
                },
                TypedInspectErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                } => TypedRecordErrorKind::UnsupportedFactLayout {
                    internal_version,
                    tag,
                    missing,
                },
                TypedInspectErrorKind::SourceMismatch
                | TypedInspectErrorKind::UnsupportedRecordType { .. }
                | TypedInspectErrorKind::UnsupportedInternalVersion { .. } => {
                    TypedRecordErrorKind::SourceBindingMismatch
                }
                TypedInspectErrorKind::DecodeFailed { offset } => {
                    TypedRecordErrorKind::DecodeFailed { offset }
                }
                TypedInspectErrorKind::MalformedSubrecordFraming { offset } => {
                    TypedRecordErrorKind::MalformedSubrecordFraming { offset }
                }
                TypedInspectErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset,
                } => TypedRecordErrorKind::DuplicateField {
                    tag,
                    subrecord_index,
                    offset,
                },
                TypedInspectErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual,
                    offset,
                } => TypedRecordErrorKind::WrongFieldWidth {
                    tag,
                    subrecord_index,
                    expected,
                    actual,
                    offset,
                },
                TypedInspectErrorKind::SubrecordCountLimitExceeded { limit } => {
                    TypedRecordErrorKind::SubrecordCountLimitExceeded { limit }
                }
                TypedInspectErrorKind::BodyBudgetExceeded { .. }
                | TypedInspectErrorKind::EdidBudgetExceeded { .. }
                | TypedInspectErrorKind::ResultBudgetExceeded { .. } => unreachable!(),
            };
            Error::MalformedRecord(TypedRecordError {
                record_type: ver.record_type(),
                internal_version: ver.raw_header.internal_version,
                plugin,
                record_seq: ver.record_seq,
                header_offset: ver.header_span.offset,
                kind,
                detail: err.detail,
            })
        }
    }
}
