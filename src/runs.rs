use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    ops::Range,
    path::{Component, PathBuf},
    sync::Arc,
};

use serde_json::Value;

use crate::{
    CatalogDiagnostic, CatalogDocument, GitCatalog, Identity, ValidationMode, ValidationScope,
    catalog::{SourceDocument, parse_catalog},
};

/// An immutable catalog the trusted caller identifies as the current accepted
/// published state. Construction checks content, not branch membership or DB state.
#[derive(Debug, Clone)]
pub struct AcceptedCatalog {
    snapshot: Arc<CatalogSnapshot>,
}

#[derive(Debug)]
struct CatalogSnapshot {
    commit_id: String,
    documents: Vec<CatalogDocument>,
    cases: Vec<CaseSnapshot>,
}

#[derive(Debug)]
pub struct CaseSnapshot {
    id: String,
    document_index: usize,
    source_range: Range<usize>,
}

impl CaseSnapshot {
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Index into AcceptedCatalog::documents(), including surrounding instructions.
    pub fn document_index(&self) -> usize {
        self.document_index
    }
    /// Original UTF-8 byte range of this complete case, including nested steps.
    pub fn source_range(&self) -> Range<usize> {
        self.source_range.clone()
    }
}

#[derive(Debug)]
pub enum AcceptedCatalogError {
    InvalidCommitId,
    PartialCatalog,
    InvalidDocumentPath(PathBuf),
    DuplicateDocumentPath(PathBuf),
    InvalidCatalog(Vec<CatalogDiagnostic>),
}

impl fmt::Display for AcceptedCatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCommitId => f.write_str("Accepted source requires a full Git commit ID"),
            Self::PartialCatalog => {
                f.write_str("Accepted source requires a complete managed catalog")
            }
            Self::InvalidDocumentPath(path) => write!(
                f,
                "Invalid managed-relative Markdown path: {}",
                path.display()
            ),
            Self::DuplicateDocumentPath(path) => {
                write!(f, "Repeated document path: {}", path.display())
            }
            Self::InvalidCatalog(diagnostics) => write!(
                f,
                "Accepted source has {} publication-blocking content errors",
                diagnostics.len()
            ),
        }
    }
}

impl std::error::Error for AcceptedCatalogError {}

impl AcceptedCatalog {
    /// The caller must supply the stored accepted published commit and matching
    /// Git-read content. No arbitrary-revision run-creation operation is provided.
    /// Rebuilds parsed state because the loader's public catalog is mutable.
    pub fn from_published(source: GitCatalog) -> Result<Self, AcceptedCatalogError> {
        if !matches!(source.commit_id.len(), 40 | 64)
            || !source
                .commit_id
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(AcceptedCatalogError::InvalidCommitId);
        }
        if source.catalog.scope != ValidationScope::ManagedDirectory {
            return Err(AcceptedCatalogError::PartialCatalog);
        }
        let mut paths = BTreeSet::new();
        let mut inputs = Vec::new();
        for document in source.catalog.documents {
            let path = document.path;
            if path.components().next().is_none()
                || path
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_)))
                || path.extension().is_none_or(|extension| extension != "md")
            {
                return Err(AcceptedCatalogError::InvalidDocumentPath(path));
            }
            if !paths.insert(path.clone()) {
                return Err(AcceptedCatalogError::DuplicateDocumentPath(path));
            }
            inputs.push(SourceDocument {
                path,
                source: document.source,
            });
        }
        let mut catalog = parse_catalog(inputs);
        catalog.validate(ValidationMode::Publish);
        if !catalog.diagnostics.is_empty() {
            return Err(AcceptedCatalogError::InvalidCatalog(catalog.diagnostics));
        }
        let mut cases = Vec::new();
        for (document_index, document) in catalog.documents.iter().enumerate() {
            for candidate in &document.parsed.cases {
                let Identity::Assigned(id) = &candidate.identity else {
                    unreachable!("Publish validation requires valid assigned identities");
                };
                cases.push(CaseSnapshot {
                    id: id.clone(),
                    document_index,
                    source_range: document.parsed.items[candidate.item_index]
                        .source_range
                        .clone(),
                });
            }
        }
        Ok(Self {
            snapshot: Arc::new(CatalogSnapshot {
                commit_id: source.commit_id,
                documents: catalog.documents,
                cases,
            }),
        })
    }

    pub fn commit_id(&self) -> &str {
        &self.snapshot.commit_id
    }
    pub fn documents(&self) -> &[CatalogDocument] {
        &self.snapshot.documents
    }
    pub fn cases(&self) -> &[CaseSnapshot] {
        &self.snapshot.cases
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    Passed,
    Failed,
    Skipped,
    Blocked,
}

impl ResultStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct CaseResult {
    status: ResultStatus,
    details: Option<Value>,
    revision: u64,
}

impl CaseResult {
    pub fn status(&self) -> ResultStatus {
        self.status
    }
    pub fn details(&self) -> Option<&Value> {
        self.details.as_ref()
    }
    pub fn revision(&self) -> u64 {
        self.revision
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

/// One in-memory run; exclusive mutable access serializes mutations. A future
/// service must coordinate concurrent access and persistence transactionally.
#[derive(Debug)]
pub struct Run {
    catalog: AcceptedCatalog,
    state: RunState,
    results: BTreeMap<String, CaseResult>,
}

impl Run {
    /// Includes every case; clones only the immutable snapshot's Arc handle.
    pub fn new(catalog: &AcceptedCatalog) -> Self {
        Self {
            catalog: catalog.clone(),
            state: RunState::Open,
            results: BTreeMap::new(),
        }
    }

    pub fn catalog(&self) -> &AcceptedCatalog {
        &self.catalog
    }
    pub fn state(&self) -> RunState {
        self.state
    }
    pub fn results(&self) -> &BTreeMap<String, CaseResult> {
        &self.results
    }
    pub fn result(&self, id: &str) -> Option<&CaseResult> {
        self.results.get(id)
    }

    pub fn record_result(
        &mut self,
        id: &str,
        status: ResultStatus,
        details: Option<Value>,
    ) -> Result<&CaseResult, RunError> {
        self.check_write(id)?;
        if let Some(result) = self.results.get(id) {
            return Err(RunError::ResultExists {
                revision: result.revision,
            });
        }
        self.results.insert(
            id.to_owned(),
            CaseResult {
                status,
                details,
                revision: 1,
            },
        );
        Ok(&self.results[id])
    }

    /// Replaces status and all details only if the current revision matches.
    /// Failed writes leave both contents and revision unchanged. No history is kept.
    pub fn overwrite_result(
        &mut self,
        id: &str,
        expected_revision: u64,
        status: ResultStatus,
        details: Option<Value>,
    ) -> Result<&CaseResult, RunError> {
        self.check_write(id)?;
        let previous = self.results.get(id).ok_or(RunError::ResultMissing)?;
        if previous.revision != expected_revision {
            return Err(RunError::RevisionConflict {
                expected: expected_revision,
                actual: previous.revision,
            });
        }
        let revision = previous
            .revision
            .checked_add(1)
            .ok_or(RunError::RevisionExhausted)?;
        self.results.insert(
            id.to_owned(),
            CaseResult {
                status,
                details,
                revision,
            },
        );
        Ok(&self.results[id])
    }

    /// Unexecuted cases do not prevent closure. There is no reopening operation.
    pub fn close(&mut self) -> Result<(), RunError> {
        if self.state == RunState::Closed {
            return Err(RunError::Closed);
        }
        self.state = RunState::Closed;
        Ok(())
    }

    fn check_write(&self, id: &str) -> Result<(), RunError> {
        if self.state == RunState::Closed {
            return Err(RunError::Closed);
        }
        if !self.catalog.cases().iter().any(|case| case.id == id) {
            return Err(RunError::UnknownCase(id.to_owned()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_exhaustion_rejects_the_write_without_losing_the_current_result() {
        let catalog = parse_catalog(vec![SourceDocument {
            path: "a.md".into(),
            source: "- [ ] Case <!-- test id=1 -->\n".into(),
        }]);
        let accepted = AcceptedCatalog::from_published(GitCatalog {
            commit_id: "1234567890abcdef1234567890abcdef12345678".into(),
            catalog,
        })
        .unwrap();
        let mut run = Run::new(&accepted);
        run.record_result("1", ResultStatus::Passed, None).unwrap();
        run.results.get_mut("1").unwrap().revision = u64::MAX;
        assert_eq!(
            run.overwrite_result("1", u64::MAX, ResultStatus::Failed, None),
            Err(RunError::RevisionExhausted)
        );
        assert_eq!(run.result("1").unwrap().revision(), u64::MAX);
        assert_eq!(run.result("1").unwrap().status(), ResultStatus::Passed);
    }
}
