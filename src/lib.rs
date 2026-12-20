//! Source-preserving checklist discovery and document-level identity diagnostics.
//! Includes read-only managed-directory loading and catalog diagnostics, not publication.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

pub mod allocation;
mod catalog;
mod config;
#[cfg(feature = "shared-service")]
pub mod credentials;
pub use config::{
    AllocationMode, ConfigError, InitResult, RepositoryConfig, find_repository_root,
    init_repository, read_repository_config,
};
mod editing;
mod filesystem;
mod git;
pub use catalog::{
    Catalog, CatalogDiagnostic, CatalogDiagnosticKind, CatalogDocument, ValidationMode,
    ValidationScope,
};
pub use filesystem::{CatalogReadError, CatalogReadErrorKind, read_catalog, read_selected_catalog};
pub use git::{
    GitCatalog, GitReadError, GitReadErrorKind, checkout_has_remote, git_worktree_root,
    read_configured_git_catalog, read_git_catalog,
};
pub mod directory;
mod http_error;
mod identity;
mod live_events;
pub mod local_identity;
pub mod local_workflow;
pub mod portable;
#[cfg(feature = "shared-service")]
pub mod remote_git;
mod result_policy;
mod runs;
#[cfg(feature = "shared-service")]
pub mod service;
mod shutdown;
// Preserve the original public module paths for callers while grouping their
// implementations under the service boundary.
#[cfg(feature = "shared-service")]
pub use service::{catalogs as local_runs, imports as run_import, results as persistent_results};
pub mod viewer;
pub use editing::{AssignId, EditError, assign_ids};
pub use identity::{
    CaseCandidate, Diagnostic, DiagnosticKind, Identity, ParsedDocument, parse_document,
};
pub use runs::{
    AcceptedCatalog, AcceptedCatalogError, CaseResult, CaseSnapshot, ResultStatus, Run, RunError,
    RunState,
};

/// A Markdown checkbox item. Checkbox state has no execution-result meaning.
#[derive(Debug, PartialEq, Eq)]
pub struct ChecklistItem {
    /// UTF-8 byte range of the complete Markdown list item, including children.
    pub source_range: Range<usize>,
    /// UTF-8 byte range of the checkbox marker itself.
    pub marker_range: Range<usize>,
    /// Index of the nearest enclosing checkbox in document order.
    /// None identifies a case; Some identifies a step within that case.
    pub parent: Option<usize>,
}

/// Discover checklist structure in one caller-supplied Markdown document.
///
/// Ranges refer exclusively to this exact source version. The caller retains
/// the source; this function neither reads files nor modifies content.
/// Identity comments are preserved as source, but are not interpreted yet.
/// Output is not evidence that a document is eligible for publication.
pub fn parse_checklist(source: &str) -> Vec<ChecklistItem> {
    let mut items: Vec<ChecklistItem> = Vec::new();
    // Each open Markdown list item may or may not contain a checkbox.
    let mut stack: Vec<(Range<usize>, Option<usize>)> = Vec::new();

    for (event, range) in Parser::new_ext(source, Options::ENABLE_TASKLISTS).into_offset_iter() {
        match event {
            Event::Start(Tag::Item) => stack.push((range, None)),
            Event::TaskListMarker(_) => {
                let parent = stack.iter().rev().find_map(|(_, index)| *index);
                if let Some((item_range, index)) = stack.last_mut() {
                    let next = items.len();
                    items.push(ChecklistItem {
                        source_range: item_range.clone(),
                        marker_range: range,
                        parent,
                    });
                    *index = Some(next);
                }
            }
            Event::End(TagEnd::Item) => {
                stack.pop();
            }
            _ => {}
        }
    }

    items
}
