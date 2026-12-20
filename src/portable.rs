//! Portable v1 run data. No PostgreSQL row IDs or machine paths belong here.
use crate::{
    AcceptedCatalog, GitCatalog, ResultStatus, RunError, RunState,
    catalog::{SourceDocument, parse_catalog},
};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::PathBuf,
    time::SystemTime,
};
use uuid::Uuid;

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
pub(crate) fn invalid(message: impl Into<String>) -> Error {
    error("invalid_archive", message)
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
pub fn now() -> String {
    DateTime::<Utc>::from(SystemTime::now()).to_rfc3339_opts(SecondsFormat::Micros, true)
}
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
pub(crate) fn add_source(
    sources: &mut BTreeMap<String, String>,
    source: &str,
) -> Result<String, Error> {
    let digest = hash(source.as_bytes());
    if let Some(previous) = sources.get(&digest) {
        if previous != source {
            return Err(error(
                "hash_collision",
                "Different sources have the same digest",
            ));
        }
    } else {
        sources.insert(digest.clone(), source.into());
    }
    Ok(digest)
}
pub(crate) fn timestamp(value: &str) -> Result<(), Error> {
    let parsed = DateTime::parse_from_rfc3339(value)
        .map_err(|_| invalid("Timestamp must be RFC3339 UTC"))?;
    if parsed.offset().local_minus_utc() != 0 {
        return Err(invalid("Timestamp must use UTC"));
    }
    Ok(())
}
pub(crate) fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn path(value: &str) -> bool {
    !value.is_empty()
        && !value
            .chars()
            .any(|c| c.is_control() || c == '\\' || c == ':')
        && value.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.eq_ignore_ascii_case(".git")
        })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub path: String,
    pub hash: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub document_path: String,
    pub source_start: usize,
    pub source_end: usize,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionVersion {
    Unknown,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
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

pub(crate) enum SourceUpdate {
    Explicit(Option<ExecutionSource>),
    Viewer,
}

pub(crate) struct ResultUpdate {
    pub status: ResultStatus,
    pub details: Option<Value>,
    pub expected: Option<u64>,
    pub attribution: Option<crate::local_identity::Attribution>,
    pub source: SourceUpdate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ResultRecord {
    pub case_id: String,
    pub status: ResultStatus,
    pub details: Option<Value>,
    pub revision: u64,
    pub execution_version: ExecutionVersion,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_source: Option<ExecutionSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<crate::local_identity::Attribution>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format_version: u32,
    pub id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub commit_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_branch: Option<String>,
    /// Original run source when import verifies its documents against a later commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_commit_id: Option<String>,
    pub managed_directory: String,
    pub index_version: u32,
    pub created_at: String,
    pub closed_at: Option<String>,
    pub documents: Vec<Document>,
    pub cases: Vec<Case>,
    pub results: Vec<ResultRecord>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub manifest: Manifest,
    pub sources: BTreeMap<String, String>,
}

impl Manifest {
    /// Passed, failed, skipped, blocked, and not-run counts without source reads.
    pub fn progress_counts(&self) -> [usize; 5] {
        let mut counts = [0; 5];
        for result in &self.results {
            let index = match result.status {
                crate::ResultStatus::Passed => 0,
                crate::ResultStatus::Failed => 1,
                crate::ResultStatus::Skipped => 2,
                crate::ResultStatus::Blocked => 3,
                crate::ResultStatus::NotRun => 4,
            };
            counts[index] += 1;
        }
        counts[4] += self.cases.len().saturating_sub(self.results.len());
        counts
    }
    /// Check the index without reading document bodies. Full publish/source
    /// validation remains the responsibility of Bundle::validate.
    pub(crate) fn validate_metadata(&self) -> Result<(), Error> {
        if !matches!(self.format_version, 1..=6)
            || self.index_version != 1
            || !path(&self.managed_directory)
        {
            return Err(invalid("Unsupported manifest or managed directory"));
        }
        if let Some(name) = &self.name
            && (self.format_version < 3
                || name.trim().is_empty()
                || name.chars().any(char::is_control))
        {
            return Err(invalid(
                "Run names require version 3 and a nonempty single-line label",
            ));
        }
        if let Some(branch) = &self.source_branch
            && (self.format_version < 4 || !crate::config::valid_branch(branch))
        {
            return Err(invalid(
                "Branch provenance requires version 4 and a relative branch name",
            ));
        }
        for id in std::iter::once(&self.commit_id).chain(self.origin_commit_id.iter()) {
            if !matches!(id.len(), 40 | 64)
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(invalid("Invalid commit hash"));
            }
        }
        timestamp(&self.created_at)?;
        if let Some(closed) = &self.closed_at {
            timestamp(closed)?;
        }
        let mut paths = BTreeSet::new();
        for doc in &self.documents {
            if !path(&doc.path)
                || !doc.path.ends_with(".md")
                || !valid_hash(&doc.hash)
                || !paths.insert(doc.path.as_str())
            {
                return Err(invalid("Invalid document index"));
            }
        }
        let mut ids = BTreeSet::new();
        for case in &self.cases {
            if !crate::identity::valid_id(&case.id)
                || !paths.contains(case.document_path.as_str())
                || case.source_start >= case.source_end
                || !ids.insert(case.id.as_str())
            {
                return Err(invalid("Invalid case index"));
            }
        }
        let mut results = BTreeSet::new();
        for result in &self.results {
            if result.execution_source.is_some()
                && (self.format_version < 6 || result.status == ResultStatus::NotRun)
            {
                return Err(invalid(
                    "Execution source requires archive version 6 and an outcome",
                ));
            }
            if let Some(attribution) = &result.attribution {
                if self.format_version < 2 {
                    return Err(invalid("Attribution requires archive version 2"));
                }
                attribution.validate()?;
                if attribution.requires_v5() && self.format_version < 5 {
                    return Err(invalid("Service attribution requires archive version 5"));
                }
            }
            if !ids.contains(result.case_id.as_str())
                || !results.insert(result.case_id.as_str())
                || result.revision == 0
                || result.revision > i64::MAX as u64
            {
                return Err(invalid("Invalid result membership/revision"));
            }
        }
        Ok(())
    }
}

impl Bundle {
    pub fn from_accepted(source: &AcceptedCatalog, managed: &str) -> Result<Self, Error> {
        let mut sources = BTreeMap::new();
        let mut documents = Vec::new();
        for document in source.documents() {
            let name = document
                .path
                .to_str()
                .ok_or_else(|| invalid("Document path must be UTF-8"))?;
            let name = if cfg!(windows) {
                name.replace('\\', "/")
            } else {
                name.to_owned()
            };
            let digest = add_source(&mut sources, &document.source)?;
            documents.push(Document {
                path: name,
                hash: digest,
            });
        }
        let mut cases = Vec::new();
        for case in source.cases() {
            let range = case.source_range();
            cases.push(Case {
                id: case.id().into(),
                document_path: documents[case.document_index()].path.clone(),
                source_start: range.start,
                source_end: range.end,
            });
        }
        documents.sort_by(|a, b| a.path.cmp(&b.path));
        cases.sort_by(|a, b| a.id.cmp(&b.id));
        let run = Self {
            manifest: Manifest {
                format_version: 1,
                id: Uuid::new_v4(),
                name: None,
                commit_id: source.commit_id().into(),
                origin_commit_id: None,
                source_branch: None,
                managed_directory: managed.into(),
                index_version: 1,
                created_at: now(),
                closed_at: None,
                documents,
                cases,
                results: Vec::new(),
            },
            sources,
        };
        run.validate()?;
        Ok(run)
    }

    pub fn state(&self) -> RunState {
        if self.manifest.closed_at.is_some() {
            RunState::Closed
        } else {
            RunState::Open
        }
    }

    /// Content validation does not prove agreement with Git. Service import
    /// verifies exact source against a commit in the target repository separately.
    pub fn validate(&self) -> Result<(), Error> {
        self.manifest.validate_metadata()?;
        let m = &self.manifest;
        if !path(&m.managed_directory) {
            return Err(invalid("Invalid managed directory"));
        }
        if m.commit_id != m.commit_id.to_ascii_lowercase() {
            return Err(invalid("Commit hash must be lowercase"));
        }
        if m.origin_commit_id.as_deref().is_some_and(|id| {
            !matches!(id.len(), 40 | 64)
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) {
            return Err(invalid("Origin must be a full lowercase commit hash"));
        }
        timestamp(&m.created_at)?;
        if let Some(value) = &m.closed_at {
            timestamp(value)?;
        }
        let mut paths = BTreeSet::new();
        let mut hashes = BTreeSet::new();
        let mut inputs = Vec::new();
        for document in &m.documents {
            if !path(&document.path)
                || !document.path.ends_with(".md")
                || !paths.insert(&document.path)
                || !valid_hash(&document.hash)
            {
                return Err(invalid("Invalid or repeated document path/hash"));
            }
            hashes.insert(document.hash.as_str());
            let source = self
                .sources
                .get(&document.hash)
                .ok_or_else(|| invalid("Missing document contents"))?;
            if hash(source.as_bytes()) != document.hash {
                return Err(invalid("Document contents do not match their hash"));
            }
            inputs.push(SourceDocument {
                path: PathBuf::from(&document.path),
                source: source.clone(),
            });
        }
        if hashes.len() != self.sources.len()
            || self
                .sources
                .keys()
                .any(|key| !hashes.contains(key.as_str()))
        {
            return Err(invalid("Unreferenced sources in bundle"));
        }
        let accepted = AcceptedCatalog::from_published(GitCatalog {
            commit_id: m.commit_id.clone(),
            catalog: parse_catalog(inputs),
        })
        .map_err(|cause| invalid(cause.to_string()))?;
        let mut expected = BTreeMap::new();
        for case in accepted.cases() {
            let range = case.source_range();
            let document = &accepted.documents()[case.document_index()];
            let name = document
                .path
                .to_str()
                .ok_or_else(|| invalid("Invalid document path"))?;
            let name = if cfg!(windows) {
                name.replace('\\', "/")
            } else {
                name.to_owned()
            };
            expected.insert(
                case.id().to_owned(),
                Case {
                    id: case.id().into(),
                    document_path: name,
                    source_start: range.start,
                    source_end: range.end,
                },
            );
        }
        let mut actual = BTreeMap::new();
        for case in &m.cases {
            if actual.insert(case.id.clone(), case.clone()).is_some() {
                return Err(invalid("Repeated case ID"));
            }
        }
        if actual != expected {
            return Err(invalid("Case index does not match exact Markdown source"));
        }
        let mut results = BTreeSet::new();
        for result in &m.results {
            if !actual.contains_key(&result.case_id)
                || !results.insert(&result.case_id)
                || result.revision == 0
                || result.revision > i64::MAX as u64
            {
                return Err(invalid("Invalid result membership/revision"));
            }
        }
        Ok(())
    }

    pub fn fingerprint(&self) -> Result<String, Error> {
        self.validate()?;
        let mut manifest = self.manifest.clone();
        manifest.format_version = if manifest
            .results
            .iter()
            .any(|result| result.execution_source.is_some())
        {
            6
        } else if manifest
            .results
            .iter()
            .any(|r| r.attribution.as_ref().is_some_and(|a| a.requires_v5()))
        {
            5
        } else if manifest.source_branch.is_some() {
            4
        } else if manifest.name.is_some() {
            3
        } else if manifest.results.iter().any(|r| r.attribution.is_some()) {
            2
        } else {
            1
        };
        manifest.documents.sort_by(|a, b| a.path.cmp(&b.path));
        manifest.cases.sort_by(|a, b| a.id.cmp(&b.id));
        manifest.results.sort_by(|a, b| a.case_id.cmp(&b.case_id));
        Ok(hash(
            &serde_json::to_vec(&manifest).map_err(|cause| invalid(cause.to_string()))?,
        ))
    }

    pub fn write_result(
        &mut self,
        id: &str,
        status: ResultStatus,
        details: Option<Value>,
        expected: Option<u64>,
    ) -> Result<ResultRecord, Error> {
        self.write_result_attributed(id, status, details, expected, None)
    }

    pub fn write_result_attributed(
        &mut self,
        id: &str,
        status: ResultStatus,
        details: Option<Value>,
        expected: Option<u64>,
        attribution: Option<crate::local_identity::Attribution>,
    ) -> Result<ResultRecord, Error> {
        self.update_result(
            id,
            ResultUpdate {
                status,
                details,
                expected,
                attribution,
                source: SourceUpdate::Explicit(None),
            },
        )
    }

    pub(crate) fn update_result(
        &mut self,
        id: &str,
        update: ResultUpdate,
    ) -> Result<ResultRecord, Error> {
        let ResultUpdate {
            status,
            details,
            expected,
            attribution,
            source,
        } = update;
        self.validate()?;
        if let Some(value) = &attribution {
            value.validate()?;
        }
        crate::result_policy::writable(
            self.state(),
            self.manifest.cases.iter().any(|case| case.id == id),
            id,
        )?;
        let current = self
            .manifest
            .results
            .iter()
            .find(|result| result.case_id == id);
        if expected == Some(0) {
            return Err(invalid("Expected revision must be positive"));
        }
        let revision = crate::result_policy::next_revision(
            current.map(|result| result.revision),
            expected,
            i64::MAX as u64,
        )?;
        let execution_source = if status == ResultStatus::NotRun {
            None
        } else {
            match source {
                SourceUpdate::Explicit(source) => source,
                SourceUpdate::Viewer => match current {
                    Some(result) if result.status == status => result.execution_source,
                    _ => Some(ExecutionSource::Manual),
                },
            }
        };
        let value = ResultRecord {
            case_id: id.into(),
            status,
            details,
            revision,
            execution_version: ExecutionVersion::Unknown,
            execution_source,
            attribution,
        };
        if value.attribution.is_some() {
            let version = if value.attribution.as_ref().is_some_and(|a| a.requires_v5()) {
                5
            } else {
                2
            };
            self.manifest.format_version = self.manifest.format_version.max(version);
        }
        if value.execution_source.is_some() {
            self.manifest.format_version = self.manifest.format_version.max(6);
        }
        self.manifest.results.retain(|result| result.case_id != id);
        self.manifest.results.push(value.clone());
        self.manifest
            .results
            .sort_by(|a, b| a.case_id.cmp(&b.case_id));
        Ok(value)
    }
    pub fn close(&mut self) -> Result<(), Error> {
        self.validate()?;
        crate::result_policy::writable(self.state(), true, "")?;
        self.manifest.closed_at = Some(now());
        Ok(())
    }
}
