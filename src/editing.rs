use std::{collections::HashSet, fmt};

use crate::{Diagnostic, Identity, identity::valid_id, parse_document};
use sha2::{Digest, Sha256};

/// Fingerprint editor-visible text while preserving exact source bytes for edits.
pub fn source_fingerprint(source: &str) -> String {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    Sha256::digest(normalized)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A caller-supplied ID for an unassigned case in the current document.
#[derive(Debug)]
pub struct AssignId<'a> {
    /// Index into parse_document(source).cases, not the checkbox item vector.
    pub case_index: usize,
    pub id: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    SourceDiagnostics(Vec<Diagnostic>),
    UnknownCase(usize),
    AlreadyAssigned(usize),
    RepeatedTarget(usize),
    InvalidId(String),
    ResultDiagnostics(Vec<Diagnostic>),
    StructureChanged,
}

impl fmt::Display for EditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceDiagnostics(_) => {
                formatter.write_str("Source contains blocking diagnostics")
            }
            Self::UnknownCase(index) => write!(formatter, "No case exists at index {index}"),
            Self::AlreadyAssigned(index) => write!(formatter, "Case {index} already has an ID"),
            Self::RepeatedTarget(index) => {
                write!(formatter, "Case {index} is targeted more than once")
            }
            Self::InvalidId(id) => write!(formatter, "Invalid numeric ID: {id}"),
            Self::ResultDiagnostics(_) => {
                formatter.write_str("Edited document contains blocking diagnostics")
            }
            Self::StructureChanged => formatter.write_str(
                "ID insertion changed Markdown structure or failed to attach an identity",
            ),
        }
    }
}

impl std::error::Error for EditError {}

/// Return minimally edited Markdown, or an error without changing the input.
///
/// Parses this exact source internally, never accepting external/stale ranges.
/// Assignments may target a subset of cases, in any order. Existing IDs cannot
/// be changed. Project-wide ID allocation/reservation and file-write concurrency
/// remain the caller's responsibility; this function does not access files.
pub fn assign_ids(source: &str, assignments: &[AssignId<'_>]) -> Result<String, EditError> {
    let parsed = parse_document(source);
    if !parsed.diagnostics.is_empty() {
        return Err(EditError::SourceDiagnostics(parsed.diagnostics));
    }
    let mut targets = HashSet::new();
    let mut edits = Vec::new();
    for assignment in assignments {
        let case = parsed
            .cases
            .get(assignment.case_index)
            .ok_or(EditError::UnknownCase(assignment.case_index))?;
        if !targets.insert(assignment.case_index) {
            return Err(EditError::RepeatedTarget(assignment.case_index));
        }
        if case.identity != Identity::Unassigned {
            return Err(EditError::AlreadyAssigned(assignment.case_index));
        }
        if !valid_id(assignment.id) {
            return Err(EditError::InvalidId(assignment.id.to_owned()));
        }
        if let Some(range) = case.comment_ranges.first() {
            // Insert inside the placeholder instead of normalizing its spaces.
            let comment = &source[range.clone()];
            let offset = range.start + comment.find("test").unwrap() + "test".len();
            edits.push((offset, format!(" id={}", assignment.id)));
        } else {
            let item = &parsed.items[case.item_index];
            let start = item.marker_range.end;
            let end = source[start..]
                .find(['\r', '\n'])
                .map_or(source.len(), |n| start + n);
            let line = source[start..end].trim_end_matches([' ', '\t']);
            let mut offset = start + line.len();
            // Preserve the alternative Markdown hard break: a terminal unescaped backslash.
            let backslashes = line.bytes().rev().take_while(|byte| *byte == b'\\').count();
            if backslashes % 2 == 1 {
                offset -= 1;
            }
            edits.push((offset, format!(" <!-- test id={} -->", assignment.id)));
        }
    }
    edits.sort_by_key(|(offset, _)| std::cmp::Reverse(*offset));
    let mut output = source.to_owned();
    for (offset, text) in edits {
        output.insert_str(offset, &text);
    }

    let reparsed = parse_document(&output);
    if !reparsed.diagnostics.is_empty() {
        return Err(EditError::ResultDiagnostics(reparsed.diagnostics));
    }
    if parsed.items.len() != reparsed.items.len()
        || parsed.cases.len() != reparsed.cases.len()
        || parsed.items.iter().zip(&reparsed.items).any(|(old, new)| {
            old.parent != new.parent
                || source[old.marker_range.clone()] != output[new.marker_range.clone()]
        })
        || parsed
            .cases
            .iter()
            .zip(&reparsed.cases)
            .enumerate()
            .any(|(index, (old, new))| {
                match assignments
                    .iter()
                    .find(|assignment| assignment.case_index == index)
                {
                    Some(assignment) => {
                        new.identity != Identity::Assigned(assignment.id.to_owned())
                    }
                    None => old.identity != new.identity,
                }
            })
    {
        return Err(EditError::StructureChanged);
    }
    Ok(output)
}

/// Replace an existing numeric identity after the caller establishes duplication.
pub(crate) fn replace_id(source: &str, case_index: usize, id: &str) -> Result<String, EditError> {
    let parsed = parse_document(source);
    if parsed
        .diagnostics
        .iter()
        .any(|issue| issue.kind != crate::DiagnosticKind::DuplicateId)
    {
        return Err(EditError::SourceDiagnostics(parsed.diagnostics));
    }
    if !valid_id(id) {
        return Err(EditError::InvalidId(id.to_owned()));
    }
    let case = parsed
        .cases
        .get(case_index)
        .ok_or(EditError::UnknownCase(case_index))?;
    let range = case
        .id_range
        .clone()
        .ok_or(EditError::UnknownCase(case_index))?;
    let mut output = source.to_owned();
    output.replace_range(range, id);
    let after = parse_document(&output);
    if after.cases.len() != parsed.cases.len()
        || after.items.len() != parsed.items.len()
        || after.cases[case_index].identity != Identity::Assigned(id.to_owned())
        || parsed
            .items
            .iter()
            .zip(&after.items)
            .any(|(before, after)| {
                before.parent != after.parent
                    || source[before.marker_range.clone()] != output[after.marker_range.clone()]
            })
    {
        return Err(EditError::StructureChanged);
    }
    Ok(output)
}
