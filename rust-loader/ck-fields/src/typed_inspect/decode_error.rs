use super::*;

pub(super) fn map_decode_error(err: DecodeError) -> TypedInspectError {
    let detail = err.to_string();
    let kind = match err.kind {
        DecodeErrorKind::OutputBudgetExceeded { requested, limit }
        | DecodeErrorKind::CompressedStreamBudgetExceeded { requested, limit } => {
            TypedInspectErrorKind::BodyBudgetExceeded {
                requested_bytes: requested,
                budget_bytes: limit,
            }
        }
        DecodeErrorKind::SubrecordValidationFailed(fmt_err) => {
            TypedInspectErrorKind::MalformedSubrecordFraming {
                offset: fmt_err.offset,
            }
        }
        DecodeErrorKind::SourceBindingMismatch { .. }
        | DecodeErrorKind::SourceLengthMismatch { .. }
        | DecodeErrorKind::HeaderMismatch { .. }
        | DecodeErrorKind::EnvelopeMismatch { .. }
        | DecodeErrorKind::EnvelopeOutOfBounds { .. } => TypedInspectErrorKind::SourceMismatch,
        _ => TypedInspectErrorKind::DecodeFailed { offset: err.offset },
    };
    TypedInspectError::new(kind, detail)
}
