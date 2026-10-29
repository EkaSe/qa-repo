use std::{
    collections::{BTreeSet, HashMap},
    fmt, fs, io,
    ops::Range,
    path::{Component, Path, PathBuf},
};

use crate::{DiagnosticKind, Identity, ParsedDocument, parse_document};

#[derive(Debug)]
pub struct CatalogDocument {
    /// Path relative to the managed directory, not the repository root.
    pub path: PathBuf,
    pub source: String,
    pub parsed: ParsedDocument,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CatalogDiagnosticKind {
    Document(DiagnosticKind),
    MissingId,
    DuplicateId {
        id: String,
        first_path: PathBuf,
        first_range: Range<usize>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct CatalogDiagnostic {
    pub path: PathBuf,
    pub source_range: Range<usize>,
    pub kind: CatalogDiagnosticKind,
}

/// A full read-only load. Empty diagnostics do not establish publication validity.
#[derive(Debug)]
pub struct Catalog {
    pub documents: Vec<CatalogDocument>,
    pub diagnostics: Vec<CatalogDiagnostic>,
    pub scope: ValidationScope,
    pub mode: ValidationMode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ValidationMode {
    #[default]
    Draft,
    Publish,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ValidationScope {
    ManagedDirectory,
    SelectedFiles(Vec<PathBuf>),
}

impl Catalog {
    /// Apply local policy within this catalog's scope. No allocation/history or
    /// immutable Git-state checks are performed. Reapplying a mode is safe.
    pub fn validate(&mut self, mode: ValidationMode) {
        self.diagnostics
            .retain(|diagnostic| !matches!(diagnostic.kind, CatalogDiagnosticKind::MissingId));
        self.mode = mode;
        if mode == ValidationMode::Publish {
            for document in &self.documents {
                if !self.is_selected(&document.path) {
                    continue;
                }
                for case in &document.parsed.cases {
                    if case.identity == Identity::Unassigned {
                        let range = case.comment_ranges.first().cloned().unwrap_or_else(|| {
                            document.parsed.items[case.item_index].marker_range.clone()
                        });
                        self.diagnostics.push(CatalogDiagnostic {
                            path: document.path.clone(),
                            source_range: range,
                            kind: CatalogDiagnosticKind::MissingId,
                        });
                    }
                }
            }
        }
        self.diagnostics.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then(left.source_range.start.cmp(&right.source_range.start))
        });
    }

    /// All documents stay loaded as identity context even when not selected.
    pub fn is_selected(&self, path: &Path) -> bool {
        match &self.scope {
            ValidationScope::ManagedDirectory => true,
            ValidationScope::SelectedFiles(paths) => paths.iter().any(|selected| selected == path),
        }
    }
}

#[derive(Debug)]
pub enum CatalogReadErrorKind {
    InvalidManagedDirectory,
    InvalidSelection,
    LinkOrReparsePoint,
    UnsupportedFileType,
    NotDirectory,
    Io(io::Error),
}

#[derive(Debug)]
pub struct CatalogReadError {
    pub path: PathBuf,
    pub kind: CatalogReadErrorKind,
}

impl fmt::Display for CatalogReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match &self.kind {
            CatalogReadErrorKind::InvalidManagedDirectory => {
                "Managed directory must be a nonempty repository-relative path without parent components"
            }
            CatalogReadErrorKind::LinkOrReparsePoint => {
                "Links and Windows reparse points are not permitted"
            }
            CatalogReadErrorKind::UnsupportedFileType => {
                "Only regular files and directories are permitted"
            }
            CatalogReadErrorKind::NotDirectory => "Expected a directory",
            CatalogReadErrorKind::InvalidSelection => {
                "Selection requires existing lowercase .md files with exact managed-relative paths, without parent traversal or repeated paths"
            }
            CatalogReadErrorKind::Io(error) => {
                return write!(f, "{}: {error}", self.path.display());
            }
        };
        write!(f, "{}: {message}", self.path.display())
    }
}

impl std::error::Error for CatalogReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            CatalogReadErrorKind::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// Load all lowercase .md files under one repository-relative managed directory.
///
/// Rejects links in the managed path and its descendants, including non-Markdown
/// entries. The caller-selected repository root is the trusted anchor. Working
/// trees must be stable: metadata checks are not race-proof or a Git snapshot.
/// No source files are modified. I/O failures never return a partial catalog.
pub fn read_catalog(
    repository_root: &Path,
    managed_directory: &Path,
) -> Result<Catalog, CatalogReadError> {
    let components: Vec<_> = managed_directory.components().collect();
    if components.is_empty()
        || components
            .iter()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(CatalogReadError {
            path: managed_directory.to_owned(),
            kind: CatalogReadErrorKind::InvalidManagedDirectory,
        });
    }
    let mut root = repository_root.to_owned();
    for component in components {
        root.push(component);
        let metadata = inspect(&root)?;
        if !metadata.is_dir() {
            return Err(CatalogReadError {
                path: root,
                kind: CatalogReadErrorKind::NotDirectory,
            });
        }
    }

    // Discovery is independent of parsing/validation so future selected-file
    // loads can reuse the same document and global-ID validation stages.
    let paths = discover(&root)?;
    let mut documents = Vec::new();
    for relative in paths {
        let path = root.join(&relative);
        let metadata = inspect(&path)?;
        if !metadata.is_file() {
            return Err(CatalogReadError {
                path,
                kind: CatalogReadErrorKind::UnsupportedFileType,
            });
        }
        let source = fs::read_to_string(&path).map_err(|error| io_error(&path, error))?;
        let parsed = parse_document(&source);
        documents.push(CatalogDocument {
            path: relative,
            source,
            parsed,
        });
    }
    Ok(validate_documents(documents))
}

/// Validate selected files using full current working-tree identity context.
/// Reports selected errors/conflicts and blocking unselected metadata errors
/// that could hide identities. Missing/deleted paths are not deletion operations.
pub fn read_selected_catalog(
    repository_root: &Path,
    managed_directory: &Path,
    files: &[PathBuf],
) -> Result<Catalog, CatalogReadError> {
    let mut selected = BTreeSet::new();
    if files.is_empty() {
        return Err(CatalogReadError {
            path: managed_directory.to_owned(),
            kind: CatalogReadErrorKind::InvalidSelection,
        });
    }
    for path in files {
        if path.components().next().is_none()
            || path
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
            || path.extension().is_none_or(|extension| extension != "md")
            || !selected.insert(path.clone())
        {
            return Err(CatalogReadError {
                path: path.clone(),
                kind: CatalogReadErrorKind::InvalidSelection,
            });
        }
    }
    let mut catalog = read_catalog(repository_root, managed_directory)?;
    for path in &selected {
        if !catalog
            .documents
            .iter()
            .any(|document| &document.path == path)
        {
            return Err(CatalogReadError {
                path: path.clone(),
                kind: CatalogReadErrorKind::InvalidSelection,
            });
        }
    }
    catalog.diagnostics = catalog
        .diagnostics
        .into_iter()
        .filter_map(|mut diagnostic| {
            if selected.contains(&diagnostic.path) {
                return Some(diagnostic);
            }
            match &mut diagnostic.kind {
                CatalogDiagnosticKind::DuplicateId {
                    first_path,
                    first_range,
                    ..
                } if selected.contains(first_path) => {
                    std::mem::swap(&mut diagnostic.path, first_path);
                    std::mem::swap(&mut diagnostic.source_range, first_range);
                    Some(diagnostic)
                }
                CatalogDiagnosticKind::Document(kind) if *kind != DiagnosticKind::DuplicateId => {
                    Some(diagnostic)
                }
                _ => None,
            }
        })
        .collect();
    catalog.diagnostics.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then(left.source_range.start.cmp(&right.source_range.start))
    });
    catalog.scope = ValidationScope::SelectedFiles(selected.into_iter().collect());
    Ok(catalog)
}

fn discover(root: &Path) -> Result<Vec<PathBuf>, CatalogReadError> {
    let mut pending = vec![PathBuf::new()];
    let mut files = Vec::new();
    while let Some(relative) = pending.pop() {
        let directory = root.join(&relative);
        inspect(&directory)?;
        let mut entries = fs::read_dir(&directory)
            .map_err(|error| io_error(&directory, error))?
            .map(|entry| {
                entry
                    .map(|entry| entry.path())
                    .map_err(|error| io_error(&directory, error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        entries.sort();
        for path in entries {
            let metadata = inspect(&path)?;
            let relative = path
                .strip_prefix(root)
                .expect("Directory entry belongs to discovery root")
                .to_owned();
            if metadata.is_dir() {
                pending.push(relative);
            } else if metadata.is_file() {
                if path.extension().is_some_and(|extension| extension == "md") {
                    files.push(relative);
                }
            } else {
                return Err(CatalogReadError {
                    path,
                    kind: CatalogReadErrorKind::UnsupportedFileType,
                });
            }
        }
    }
    files.sort();
    Ok(files)
}

fn validate_documents(documents: Vec<CatalogDocument>) -> Catalog {
    let mut diagnostics = Vec::new();
    let mut identities: HashMap<String, (PathBuf, Range<usize>)> = HashMap::new();
    for document in &documents {
        for diagnostic in &document.parsed.diagnostics {
            let kind = diagnostic.kind;
            diagnostics.push(CatalogDiagnostic {
                path: document.path.clone(),
                source_range: diagnostic.source_range.clone(),
                kind: CatalogDiagnosticKind::Document(kind),
            });
        }
        for case in &document.parsed.cases {
            if let Some(range) = case.id_range.clone() {
                let id = &document.source[range.clone()];
                if let Some((first_path, first_range)) = identities.get(id) {
                    if first_path == &document.path {
                        continue;
                    }
                    diagnostics.push(CatalogDiagnostic {
                        path: document.path.clone(),
                        source_range: range,
                        kind: CatalogDiagnosticKind::DuplicateId {
                            id: id.to_owned(),
                            first_path: first_path.clone(),
                            first_range: first_range.clone(),
                        },
                    });
                } else {
                    identities.insert(id.to_owned(), (document.path.clone(), range));
                }
            }
        }
    }
    diagnostics.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then(left.source_range.start.cmp(&right.source_range.start))
    });
    Catalog {
        documents,
        diagnostics,
        scope: ValidationScope::ManagedDirectory,
        mode: ValidationMode::Draft,
    }
}

fn inspect(path: &Path) -> Result<fs::Metadata, CatalogReadError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| io_error(path, error))?;
    if is_link(&metadata) {
        return Err(CatalogReadError {
            path: path.to_owned(),
            kind: CatalogReadErrorKind::LinkOrReparsePoint,
        });
    }
    Ok(metadata)
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn io_error(path: &Path, error: io::Error) -> CatalogReadError {
    CatalogReadError {
        path: path.to_owned(),
        kind: CatalogReadErrorKind::Io(error),
    }
}
