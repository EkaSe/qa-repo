use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs, io,
    path::{Component, Path, PathBuf},
};

use crate::catalog::{SourceDocument, parse_catalog};
use crate::{Catalog, CatalogDiagnosticKind, DiagnosticKind, ValidationScope};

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
    read_catalog_overlaid(repository_root, managed_directory, BTreeMap::new())
}

/// Substitute editor text for existing managed Markdown files after discovery.
pub fn read_catalog_overlaid(
    repository_root: &Path,
    managed_directory: &Path,
    mut overlays: BTreeMap<PathBuf, String>,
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
        let source = match overlays.remove(&relative) {
            Some(source) => source,
            None => fs::read_to_string(&path).map_err(|error| io_error(&path, error))?,
        };

        documents.push(SourceDocument {
            path: relative,
            source,
        });
    }
    if let Some((path, _)) = overlays.into_iter().next() {
        return Err(CatalogReadError {
            path,
            kind: CatalogReadErrorKind::InvalidSelection,
        });
    }
    Ok(parse_catalog(documents))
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

pub(crate) fn inspect(path: &Path) -> Result<fs::Metadata, CatalogReadError> {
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
