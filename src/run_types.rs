use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    NotRun,
    Passed,
    Failed,
    Skipped,
    Blocked,
}

impl ResultStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRun => "not_run",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Open,
    Closed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    Closed,
    UnknownCase(String),
    ResultExists { revision: u64 },
    ResultMissing,
    RevisionConflict { expected: u64, actual: u64 },
    RevisionExhausted,
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("Closed runs cannot be changed"),
            Self::UnknownCase(id) => write!(f, "Case {id} is not in this run"),
            Self::ResultExists { revision } => write!(
                f,
                "Result already exists at revision {revision}; explicit overwrite is required"
            ),
            Self::ResultMissing => f.write_str("No result exists to overwrite"),
            Self::RevisionConflict { expected, actual } => write!(
                f,
                "Result revision conflict: expected {expected}, current {actual}"
            ),
            Self::RevisionExhausted => f.write_str("Result revision cannot be incremented"),
        }
    }
}

impl std::error::Error for RunError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionSource {
    Manual,
    Agent,
    Automation,
}

impl ExecutionSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Agent => "agent",
            Self::Automation => "automation",
        }
    }
}
