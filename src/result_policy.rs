//! Pure transition checks shared by in-memory, PostgreSQL, and directory runs.
use crate::{RunError, RunState};

pub(crate) fn writable(state: RunState, member: bool, id: &str) -> Result<(), RunError> {
    if state == RunState::Closed {
        return Err(RunError::Closed);
    }
    if !member {
        return Err(RunError::UnknownCase(id.into()));
    }
    Ok(())
}

pub(crate) fn next_revision(
    current: Option<u64>,
    expected: Option<u64>,
    ceiling: u64,
) -> Result<u64, RunError> {
    match (current, expected) {
        (None, None) => Ok(1),
        (Some(revision), None) => Err(RunError::ResultExists { revision }),
        (None, Some(_)) => Err(RunError::ResultMissing),
        (Some(actual), Some(expected)) if actual != expected => {
            Err(RunError::RevisionConflict { expected, actual })
        }
        (Some(actual), Some(_)) => actual
            .checked_add(1)
            .filter(|value| *value <= ceiling)
            .ok_or(RunError::RevisionExhausted),
    }
}
