//! Monotonic decimal allocation and guarded, source-preserving working-file edits.
use std::{
    cmp::Ordering,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::{
    AllocationMode, Catalog, Identity, ValidationMode,
    error::{Error, error},
    storage_fs,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyAllocationSeed {
    version: u32,
    #[serde(rename = "branch")]
    _branch: String,
    commit_id: String,
}

fn read_legacy_seed(common: &Path) -> Result<Option<LegacyAllocationSeed>, Error> {
    let path = common.join("qar-local.json");
    let _held = storage_fs::lock(&common.join("qar-local.lock"))?;
    if !storage_fs::regular_if_present(&path)? {
        return Ok(None);
    }
    let accepted: LegacyAllocationSeed = serde_json::from_slice(&fs::read(path).map_err(io_error)?)
        .map_err(|cause| error("invalid_legacy_seed", cause.to_string()))?;
    if accepted.version != 1
        || !matches!(accepted.commit_id.len(), 40 | 64)
        || !accepted
            .commit_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(error(
            "invalid_legacy_seed",
            "Legacy allocation seed requires version 1 and a full lowercase commit hash",
        ));
    }
    Ok(Some(accepted))
}

pub const MAX_ALLOCATION: u32 = 100_000;

pub(crate) fn valid_counter(value: &str) -> bool {
    value == "0" || crate::identity::valid_id(value)
}

pub(crate) fn compare(left: &str, right: &str) -> Ordering {
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

pub(crate) fn maximum(left: &str, right: &str) -> String {
    if compare(left, right).is_lt() {
        right
    } else {
        left
    }
    .to_owned()
}

fn increment(value: &str) -> String {
    let mut bytes = value.as_bytes().to_vec();
    for digit in bytes.iter_mut().rev() {
        if *digit < b'9' {
            *digit += 1;
            return String::from_utf8(bytes).expect("decimal ASCII");
        }
        *digit = b'0';
    }
    bytes.insert(0, b'1');
    String::from_utf8(bytes).expect("decimal ASCII")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allocation {
    pub first: String,
    pub last: String,
    pub count: u32,
}

impl Allocation {
    pub fn above(floor: &str, count: u32) -> Result<Self, Error> {
        if !valid_counter(floor) || !(1..=MAX_ALLOCATION).contains(&count) {
            return Err(error(
                "invalid_allocation",
                "Expected a canonical nonnegative decimal floor and count 1..=100000",
            ));
        }
        let first = increment(floor);
        let mut last = first.clone();
        for _ in 1..count {
            last = increment(&last);
        }
        Ok(Self { first, last, count })
    }
}

pub(crate) fn catalog_floor(catalog: &Catalog) -> String {
    catalog
        .documents
        .iter()
        .flat_map(|document| {
            document.parsed.cases.iter().filter_map(|case| {
                case.id_range
                    .as_ref()
                    .map(|range| &document.source[range.clone()])
            })
        })
        .fold("0".to_owned(), |floor, id| maximum(&floor, id))
}

fn io_error(cause: std::io::Error) -> Error {
    error("allocation_io", cause.to_string())
}
fn changed() -> Error {
    error(
        "source_changed",
        "Catalog or configuration changed; inspect the files and run fix again",
    )
}

fn regular(path: &Path) -> Result<fs::Metadata, Error> {
    let metadata =
        crate::filesystem::inspect(path).map_err(|e| error("unsafe_path", e.to_string()))?;
    if !metadata.is_file() {
        return Err(error("unsafe_path", "Expected a regular file"));
    }
    Ok(metadata)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Counter {
    version: u32,
    last_id: String,
    #[serde(default)]
    legacy_seed_reconciled: bool,
}

#[derive(Debug, Serialize)]
pub struct FixReport {
    pub mode: AllocationMode,
    pub assigned: u32,
    pub changed_files: Vec<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allocation: Option<Allocation>,
}

/// Holds the shared clone's advisory lock across reading, allocation, and edits.
/// Non-cooperating editors are detected by byte comparisons, not an OS-wide CAS.
pub struct FixSession {
    root: PathBuf,
    common: PathBuf,
    managed: PathBuf,
    config_source: Vec<u8>,
    mode: AllocationMode,
    catalog: Catalog,
    count: u32,
    selected: Option<(PathBuf, usize)>,
    replacing: bool,
    _lock: storage_fs::LockGuard,
}

/// Owns one persisted reservation and its catalog lock until applied or dropped.
/// It cannot be constructed from a caller-supplied range or applied twice.
///
/// ```compile_fail
/// fn reuse(reservation: qar::allocation::ReservedFix) {
///     let _ = reservation.apply();
///     let _ = reservation.apply();
/// }
/// ```
pub struct ReservedFix {
    session: FixSession,
    allocation: Option<Allocation>,
}

impl std::fmt::Debug for ReservedFix {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ReservedFix")
            .field("allocation", &self.allocation)
            .finish_non_exhaustive()
    }
}

impl ReservedFix {
    pub fn allocation(&self) -> Option<&Allocation> {
        self.allocation.as_ref()
    }

    pub fn apply(self) -> Result<FixReport, Error> {
        self.session.apply(AllocationMode::Offline, self.allocation)
    }
}

impl FixSession {
    pub fn open(start: &Path) -> Result<Self, Error> {
        Self::load(start, false)
    }

    pub fn copied_case(
        start: &Path,
        file: &Path,
        case_index: usize,
        expected_hash: &str,
    ) -> Result<Self, Error> {
        Self::load(start, true)?.select_case(file, case_index, expected_hash)
    }

    fn load(start: &Path, replacing: bool) -> Result<Self, Error> {
        let root =
            crate::git_worktree_root(start).map_err(|e| error("git_read_failed", e.to_string()))?;
        let root = storage_fs::checked_directory(&root)?;
        let common = crate::git::local_repository(&root, "qar-allocation-discovery")
            .map_err(|e| error("git_read_failed", e.to_string()))?;
        let common = storage_fs::checked_directory(&common)?;
        let held = storage_fs::lock(&common.join("qar-allocation.lock"))?;
        crate::read_repository_config(&root)
            .map_err(|e| error("invalid_configuration", e.to_string()))?
            .ok_or_else(|| error("not_initialized", "Run qar init before qar fix"))?;
        let config_source = fs::read(root.join("qar.toml")).map_err(io_error)?;
        // Parse the exact bytes retained for subsequent change detection.
        let config = crate::RepositoryConfig::parse(
            std::str::from_utf8(&config_source)
                .map_err(|_| error("invalid_configuration", "qar.toml must be UTF-8"))?,
        )
        .map_err(|e| error("invalid_configuration", e.to_string()))?;
        let managed = config.managed_directory().to_owned();
        let catalog = crate::read_catalog(&root, &managed)
            .map_err(|e| error("catalog_read_failed", e.to_string()))?;
        if catalog
            .diagnostics
            .iter()
            .any(|issue| !replacing || !is_duplicate(&issue.kind))
        {
            return Err(error(
                "invalid_catalog",
                "Catalog has blocking diagnostics; run qar validate before fix",
            ));
        }
        let count = catalog
            .documents
            .iter()
            .flat_map(|d| &d.parsed.cases)
            .filter(|case| case.identity == Identity::Unassigned)
            .count();
        if count > MAX_ALLOCATION as usize {
            return Err(error(
                "allocation_too_large",
                "A fix supports at most 100000 unassigned cases",
            ));
        }
        let session = Self {
            root,
            common,
            managed,
            config_source,
            mode: config.allocation_mode(),
            catalog,
            count: count as u32,
            selected: None,
            replacing,
            _lock: held,
        };
        session.check_sources()?;
        if session.count > 0 && !replacing {
            let provisional = Allocation::above(&session.floor(), session.count)?;
            session.edited_catalog(&provisional)?;
        }
        Ok(session)
    }

    pub fn mode(&self) -> AllocationMode {
        self.mode
    }

    /// Narrow allocation while retaining complete-catalog identity checks.
    pub fn select_case(
        mut self,
        file: &Path,
        case_index: usize,
        expected_hash: &str,
    ) -> Result<Self, Error> {
        let document = self
            .catalog
            .documents
            .iter()
            .find(|document| document.path == file)
            .ok_or_else(|| {
                error(
                    "invalid_selection",
                    "Select an existing managed Markdown file",
                )
            })?;
        if crate::source_fingerprint(&document.source) != expected_hash {
            return Err(changed());
        }
        let candidate = document
            .parsed
            .cases
            .get(case_index)
            .ok_or_else(|| error("invalid_selection", "The selected case no longer exists"))?;
        if self.replacing {
            let id = candidate
                .id_range
                .as_ref()
                .map(|range| &document.source[range.clone()])
                .ok_or_else(|| error("not_duplicate", "Select an existing duplicated ID"))?;
            let occurrences = self
                .catalog
                .documents
                .iter()
                .flat_map(|document| {
                    document.parsed.cases.iter().filter(|case| {
                        case.id_range
                            .as_ref()
                            .is_some_and(|range| &document.source[range.clone()] == id)
                    })
                })
                .count();
            if occurrences < 2 {
                return Err(error("not_duplicate", "The selected case ID is unique"));
            }
        } else if candidate.identity != Identity::Unassigned {
            return Err(error(
                "already_assigned",
                "The selected case already has an ID",
            ));
        }
        self.selected = Some((document.path.clone(), case_index));
        self.count = 1;
        let provisional = Allocation::above(&self.floor(), 1)?;
        self.edited_catalog(&provisional)?;
        Ok(self)
    }
    pub fn count(&self) -> u32 {
        self.count
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn floor(&self) -> String {
        catalog_floor(&self.catalog)
    }

    fn check_sources(&self) -> Result<(), Error> {
        regular(&self.root.join("qar.toml"))?;
        if fs::read(self.root.join("qar.toml")).map_err(io_error)? != self.config_source {
            return Err(changed());
        }
        let current = crate::read_catalog(&self.root, &self.managed)
            .map_err(|e| error("catalog_read_failed", e.to_string()))?;
        if current.documents.len() != self.catalog.documents.len()
            || current
                .documents
                .iter()
                .zip(&self.catalog.documents)
                .any(|(now, before)| now.path != before.path || now.source != before.source)
        {
            return Err(changed());
        }
        Ok(())
    }

    pub fn allocate_offline(self) -> Result<ReservedFix, Error> {
        let allocation = self.reserve_offline()?;
        Ok(ReservedFix {
            session: self,
            allocation,
        })
    }

    fn reserve_offline(&self) -> Result<Option<Allocation>, Error> {
        if self.count == 0 {
            return Ok(None);
        }
        self.check_sources()?;
        let path = self.common.join("qar-allocation.json");
        let mut floor = self.floor();
        let mut reconciled = false;
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                regular(&path)?;
                let counter: Counter = serde_json::from_slice(&fs::read(&path).map_err(io_error)?)
                    .map_err(|_| {
                        error(
                            "invalid_counter",
                            "Offline allocation counter is invalid; do not reset it blindly",
                        )
                    })?;
                if !matches!(counter.version, 1 | 2)
                    || (counter.version == 2 && !counter.legacy_seed_reconciled)
                    || !valid_counter(&counter.last_id)
                {
                    return Err(error(
                        "invalid_counter",
                        "Unsupported or invalid offline allocation counter",
                    ));
                }
                reconciled = counter.legacy_seed_reconciled;
                floor = maximum(&floor, &counter.last_id);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(io_error(e)),
        }
        if !reconciled && let Some(accepted) = read_legacy_seed(&self.common)? {
            let mut source =
                crate::read_configured_git_catalog(&self.root, None, &accepted.commit_id)
                    .map_err(|e| error("git_read_failed", e.to_string()))?;
            source.catalog.validate(ValidationMode::Publish);
            if !source.catalog.diagnostics.is_empty() {
                return Err(error(
                    "invalid_legacy_seed",
                    "Legacy counter seed fails validation; preserve it and inspect before allocation",
                ));
            }
            floor = maximum(&floor, &catalog_floor(&source.catalog));
        }
        let allocation = Allocation::above(&floor, self.count)?;
        let counter = Counter {
            version: 2,
            last_id: allocation.last.clone(),
            legacy_seed_reconciled: true,
        };
        let bytes = serde_json::to_vec_pretty(&counter)
            .map_err(|e| error("invalid_counter", e.to_string()))?;
        storage_fs::atomic_file(&self.common, "qar-allocation.json", &bytes)?;
        Ok(Some(allocation))
    }

    fn edited_catalog(&self, allocation: &Allocation) -> Result<Catalog, Error> {
        if allocation.count != self.count
            || !crate::identity::valid_id(&allocation.first)
            || !crate::identity::valid_id(&allocation.last)
            || compare(&allocation.first, &self.floor()).is_le()
        {
            return Err(error(
                "invalid_allocation",
                "Allocation does not match the current catalog",
            ));
        }
        let mut next = allocation.first.clone();
        let mut sources = Vec::new();
        for doc in &self.catalog.documents {
            if self.replacing {
                let (selected_path, case_index) = self.selected.as_ref().ok_or_else(|| {
                    error(
                        "invalid_selection",
                        "Select a copied case before allocation",
                    )
                })?;
                let source = if selected_path == &doc.path {
                    crate::editing::replace_id(&doc.source, *case_index, &next)
                        .map_err(|cause| error("edit_failed", cause.to_string()))?
                } else {
                    doc.source.clone()
                };
                if selected_path == &doc.path {
                    next = increment(&next);
                }
                sources.push(crate::catalog::SourceDocument {
                    path: doc.path.clone(),
                    source,
                });
                continue;
            }
            let mut values = Vec::new();
            for (index, case) in doc.parsed.cases.iter().enumerate() {
                if case.identity == Identity::Unassigned
                    && self
                        .selected
                        .as_ref()
                        .is_none_or(|(path, selected)| path == &doc.path && *selected == index)
                {
                    values.push((index, next.clone()));
                    next = increment(&next);
                }
            }
            let assignments: Vec<_> = values
                .iter()
                .map(|(index, id)| crate::AssignId {
                    case_index: *index,
                    id,
                })
                .collect();
            let source = crate::assign_ids(&doc.source, &assignments)
                .map_err(|e| error("edit_failed", e.to_string()))?;
            sources.push(crate::catalog::SourceDocument {
                path: doc.path.clone(),
                source,
            });
        }
        if next != increment(&allocation.last) {
            return Err(error(
                "invalid_allocation",
                "Allocation range is inconsistent",
            ));
        }
        let mut edited = crate::catalog::parse_catalog(sources);
        edited.validate(if self.selected.is_some() {
            ValidationMode::Draft
        } else {
            ValidationMode::Publish
        });
        if edited
            .diagnostics
            .iter()
            .any(|issue| !self.replacing || !is_duplicate(&issue.kind))
        {
            return Err(error(
                "edit_failed",
                "Edited catalog fails publish validation",
            ));
        }
        Ok(edited)
    }

    fn apply(
        self,
        mode: AllocationMode,
        allocation: Option<Allocation>,
    ) -> Result<FixReport, Error> {
        let mut report = FixReport {
            mode,
            assigned: 0,
            changed_files: Vec::new(),
            allocation,
        };
        if self.count == 0 {
            if report.allocation.is_some() {
                return Err(error("invalid_allocation", "No allocation expected"));
            }
            self.check_sources()?;
            return Ok(report);
        }
        let allocation = report
            .allocation
            .as_ref()
            .ok_or_else(|| error("invalid_allocation", "Missing allocation"))?;
        let edited = self.edited_catalog(allocation)?;
        self.check_sources()?;
        for (before, after) in self.catalog.documents.iter().zip(&edited.documents) {
            if before.source == after.source {
                continue;
            }
            let path = self.root.join(&self.managed).join(&before.path);
            if let Err(cause) =
                replace_source(&path, before.source.as_bytes(), after.source.as_bytes())
            {
                return Err(error(
                    cause.code,
                    format!(
                        "{}: {}; already changed {:?}. Allocated IDs remain consumed; inspect files before retrying",
                        before.path.display(),
                        cause.message,
                        report.changed_files
                    ),
                ));
            }
            report.changed_files.push(before.path.clone());
        }
        report.assigned = self.count;
        Ok(report)
    }
}

fn is_duplicate(kind: &crate::CatalogDiagnosticKind) -> bool {
    matches!(
        kind,
        crate::CatalogDiagnosticKind::DuplicateId { .. }
            | crate::CatalogDiagnosticKind::Document(crate::DiagnosticKind::DuplicateId)
    )
}

fn replace_source(path: &Path, expected: &[u8], bytes: &[u8]) -> Result<(), Error> {
    let parent = path
        .parent()
        .ok_or_else(|| error("unsafe_path", "Missing parent"))?;
    storage_fs::checked_directory(parent)?;
    let metadata = regular(path)?;
    if fs::read(path).map_err(io_error)? != expected {
        return Err(changed());
    }
    if metadata.permissions().readonly() {
        return Err(error(
            "readonly_source",
            "Cannot replace a read-only source file",
        ));
    }
    let temporary = parent.join(format!(".qar-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(io_error)?;
        file.write_all(bytes).map_err(io_error)?;
        file.set_permissions(metadata.permissions())
            .map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        drop(file);
        storage_fs::checked_directory(parent)?;
        regular(path)?;
        if fs::read(path).map_err(io_error)? != expected {
            return Err(changed());
        }
        fs::rename(&temporary, path).map_err(io_error)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_ranges_cross_machine_integer_limits_without_truncation() {
        let range = Allocation::above("999999999999999999999999999999999999999", 2).unwrap();
        assert_eq!(range.first, "1000000000000000000000000000000000000000");
        assert_eq!(range.last, "1000000000000000000000000000000000000001");
        assert_eq!(maximum("99", "100"), "100");
        for invalid in ["", "00", "-1", "01", "1.0", "１"] {
            assert!(Allocation::above(invalid, 1).is_err());
        }
        assert!(Allocation::above("0", 0).is_err());
        assert!(Allocation::above("0", MAX_ALLOCATION + 1).is_err());
    }
}
