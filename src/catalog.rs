use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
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

/// Input supplied by a loader. Paths must be unique and managed-relative.
pub(crate) struct SourceDocument {
    pub path: PathBuf,
    pub source: String,
}

/// Source-independent catalog construction; no filesystem or Git access.
pub(crate) fn parse_catalog(mut sources: Vec<SourceDocument>) -> Catalog {
    sources.sort_by(|left, right| left.path.cmp(&right.path));
    let documents = sources
        .into_iter()
        .map(|input| {
            let parsed = parse_document(&input.source);
            CatalogDocument {
                path: input.path,
                source: input.source,
                parsed,
            }
        })
        .collect();
    validate_documents(documents)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_and_validates_a_catalog_from_owned_sources_without_io() {
        let first = "# Café\r\n- [ ] First <!-- test id=104 -->\r\n";
        let mut catalog = parse_catalog(vec![
            SourceDocument {
                path: "z.md".into(),
                source: "- [ ] Duplicate <!-- test id=104 -->\n- [ ] New <!-- test -->".into(),
            },
            SourceDocument {
                path: "a.md".into(),
                source: first.into(),
            },
        ]);
        assert_eq!(catalog.documents[0].path, Path::new("a.md"));
        assert_eq!(catalog.documents[0].source, first);
        assert_eq!(catalog.diagnostics.len(), 1);
        assert_eq!(catalog.diagnostics[0].path, Path::new("z.md"));
        assert!(matches!(
            catalog.diagnostics[0].kind,
            CatalogDiagnosticKind::DuplicateId { .. }
        ));
        catalog.validate(ValidationMode::Publish);
        assert_eq!(catalog.diagnostics.len(), 2);
        assert!(matches!(
            catalog.diagnostics[1].kind,
            CatalogDiagnosticKind::MissingId
        ));
    }

    #[test]
    fn source_independent_construction_accepts_empty_input() {
        let catalog = parse_catalog(Vec::new());
        assert!(catalog.documents.is_empty());
        assert!(catalog.diagnostics.is_empty());
        assert_eq!(catalog.mode, ValidationMode::Draft);
    }
}
