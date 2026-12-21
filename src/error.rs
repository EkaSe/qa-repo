use crate::RunError;
use std::fmt;

#[derive(Debug)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}
pub(crate) fn error(code: &'static str, message: impl Into<String>) -> Error {
    Error {
        code,
        message: message.into(),
    }
}
impl From<RunError> for Error {
    fn from(value: RunError) -> Self {
        let code = match value {
            RunError::Closed => "run_closed",
            RunError::UnknownCase(_) => "unknown_case",
            RunError::ResultExists { .. } => "result_exists",
            RunError::ResultMissing => "result_missing",
            RunError::RevisionConflict { .. } => "revision_conflict",
            RunError::RevisionExhausted => "revision_exhausted",
        };
        error(code, value.to_string())
    }
}
