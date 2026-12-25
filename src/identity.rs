use std::{collections::HashMap, ops::Range};

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::{ChecklistItem, parse_checklist};

/// IDs are decimal identifiers, not arithmetic values; no machine-integer limit.
#[derive(Debug, PartialEq, Eq)]
pub enum Identity {
    Unassigned,
    Assigned(String),
    Invalid,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CaseCandidate {
    pub item_index: usize,
    pub identity: Identity,
    /// All associated metadata ranges, including invalid or multiple comments.
    pub comment_ranges: Vec<Range<usize>>,
    /// Present only when exactly one syntactically valid numeric ID was found.
    pub id_range: Option<Range<usize>>,
}

impl CaseCandidate {
    /// Opening-line instruction text without checkbox syntax or identity metadata.
    pub fn label(&self, source: &str, items: &[ChecklistItem]) -> String {
        let start = items[self.item_index].marker_range.end;
        let end = start
            + source[start..]
                .find(['\r', '\n'])
                .unwrap_or(source.len() - start);
        let mut label = source[start..end].to_owned();
        for range in self
            .comment_ranges
            .iter()
            .rev()
            .filter(|range| range.start >= start && range.end <= end)
        {
            label.replace_range(range.start - start..range.end - start, "");
        }
        label.trim().to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticKind {
    MalformedMetadata,
    MisplacedMetadata,
    MultipleMetadata,
    DuplicateId,
}

impl DiagnosticKind {
    pub fn message(&self) -> &'static str {
        match self {
            Self::MalformedMetadata => {
                "Expected <!-- test --> or <!-- test id=N --> with a positive decimal ID without leading zeros on one line"
            }
            Self::MisplacedMetadata => {
                "Test metadata must appear on a case's opening line, after its checkbox"
            }
            Self::MultipleMetadata => "A case must not contain multiple test metadata comments",
            Self::DuplicateId => "Test ID is already used by another case in this document",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub source_range: Range<usize>,
}

/// Document-level candidates and blocking errors, not catalog acceptance.
#[derive(Debug, PartialEq, Eq)]
pub struct ParsedDocument {
    pub items: Vec<ChecklistItem>,
    pub cases: Vec<CaseCandidate>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Interpret identity comments without modifying source or allocating IDs.
/// An empty diagnostics list does not establish project-wide publication validity.
pub fn parse_document(source: &str) -> ParsedDocument {
    let items = parse_checklist(source);
    let mut cases: Vec<_> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.parent.is_none())
        .map(|(item_index, _)| CaseCandidate {
            item_index,
            identity: Identity::Unassigned,
            comment_ranges: Vec::new(),
            id_range: None,
        })
        .collect();
    let mut diagnostics = Vec::new();
    let excluded = excluded_metadata_ranges(source);
    let mut cursor = 0;

    while let Some(relative) = source[cursor..].find("<!--") {
        let start = cursor + relative;
        cursor = start + 4;
        if excluded.iter().any(|range| range.contains(&start)) || escaped(source, start) {
            continue;
        }
        let closed = source[cursor..].find("-->").map(|offset| cursor + offset);
        let tail = &source[cursor..];
        let trimmed = tail.trim_start_matches([' ', '\t', '\r', '\n']);
        let is_test = trimmed.strip_prefix("test").is_some_and(|rest| {
            rest.is_empty()
                || rest.starts_with(|c: char| c.is_ascii_whitespace() || c == '-' || c == '=')
        });
        if !is_test {
            // An ordinary HTML comment owns its entire body, including examples.
            cursor = closed.map_or(source.len(), |end| end + 3);
            continue;
        }
        // Never consume subsequent lines while recovering an unclosed test marker.
        let line_end = source[cursor..]
            .find(['\r', '\n'])
            .map_or(source.len(), |n| cursor + n);
        let end = closed
            .filter(|end| *end <= line_end)
            .map_or(line_end, |end| end + 3);
        let range = start..end;
        cursor = end;
        let owner =
            items.iter().enumerate().rev().find(|(_, item)| {
                item.source_range.start <= start && start < item.source_range.end
            });
        let case_index = owner.and_then(|(mut index, item)| {
            let mut parent = item.parent;
            while let Some(next) = parent {
                index = next;
                parent = items[index].parent;
            }
            cases.iter().position(|case| case.item_index == index)
        });
        let valid_position = owner.is_some_and(|(_, item)| {
            item.parent.is_none()
                && start >= item.marker_range.end
                && !source[item.marker_range.end..start].contains(['\r', '\n'])
        });
        let parsed = parse_metadata(source, range.clone());
        if !valid_position {
            diagnostics.push(Diagnostic {
                kind: DiagnosticKind::MisplacedMetadata,
                source_range: range.clone(),
            });
        }
        if parsed.is_none() {
            diagnostics.push(Diagnostic {
                kind: DiagnosticKind::MalformedMetadata,
                source_range: range.clone(),
            });
        }
        if let Some(index) = case_index {
            let case = &mut cases[index];
            case.comment_ranges.push(range.clone());
            if case.comment_ranges.len() > 1 {
                diagnostics.push(Diagnostic {
                    kind: DiagnosticKind::MultipleMetadata,
                    source_range: range,
                });
            }
            if !valid_position || parsed.is_none() || case.comment_ranges.len() > 1 {
                case.identity = Identity::Invalid;
                case.id_range = None;
            } else if let Some((identity, id_range)) = parsed {
                case.identity = identity;
                case.id_range = id_range;
            }
        }
    }

    let mut seen: HashMap<String, usize> = HashMap::new();
    for index in 0..cases.len() {
        if let Identity::Assigned(id) = &cases[index].identity {
            if let Some(first) = seen.get(id).copied() {
                diagnostics.push(Diagnostic {
                    kind: DiagnosticKind::DuplicateId,
                    source_range: cases[index].id_range.clone().unwrap(),
                });
                cases[first].identity = Identity::Invalid;
                cases[index].identity = Identity::Invalid;
            } else {
                seen.insert(id.clone(), index);
            }
        }
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.source_range.start);
    ParsedDocument {
        items,
        cases,
        diagnostics,
    }
}

fn parse_metadata(source: &str, range: Range<usize>) -> Option<(Identity, Option<Range<usize>>)> {
    let comment = &source[range.clone()];
    let body = comment.strip_prefix("<!--")?.strip_suffix("-->")?;
    if body.contains(['\r', '\n']) {
        return None;
    }
    let body = body.trim_matches([' ', '\t']);
    if body == "test" {
        return Some((Identity::Unassigned, None));
    }
    let rest = body.strip_prefix("test")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let id = rest.trim_start_matches([' ', '\t']).strip_prefix("id=")?;
    if !valid_id(id) {
        return None;
    }
    let start = range.start + comment.find("id=")? + 3;
    Some((
        Identity::Assigned(id.to_owned()),
        Some(start..start + id.len()),
    ))
}

pub(crate) fn valid_id(id: &str) -> bool {
    matches!(id.as_bytes().first(), Some(b'1'..=b'9'))
        && id.bytes().all(|byte| byte.is_ascii_digit())
}

fn escaped(source: &str, start: usize) -> bool {
    source[..start]
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'\\')
        .count()
        % 2
        == 1
}

fn excluded_metadata_ranges(source: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut html_ranges: Vec<Range<usize>> = Vec::new();
    let mut code_block = false;
    let mut html_block = false;
    for (event, range) in Parser::new_ext(source, Options::ENABLE_TASKLISTS).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => {
                code_block = true;
                ranges.push(range);
            }
            Event::End(TagEnd::CodeBlock) => code_block = false,
            Event::Code(_) => ranges.push(range),
            _ if code_block => ranges.push(range),
            Event::Start(Tag::HtmlBlock) => {
                html_ranges.push(range);
                html_block = true;
            }
            Event::End(TagEnd::HtmlBlock) => html_block = false,
            Event::Html(_) | Event::InlineHtml(_) if !html_block => {
                // Block HTML may arrive one line at a time, including quoted
                // attributes that span lines. Scan contiguous events together.
                if let Some(previous) = html_ranges.last_mut().filter(|previous| {
                    previous.end <= range.start
                        && source.as_bytes()[previous.end..range.start]
                            .iter()
                            .all(u8::is_ascii_whitespace)
                }) {
                    previous.end = range.end;
                } else {
                    html_ranges.push(range);
                }
            }
            _ => {}
        }
    }
    for range in html_ranges {
        ranges.extend(html_tag_ranges(source, range));
    }
    ranges
}

/// Exclude tags (including quoted attributes), not comments between tags.
/// Markdown events identify HTML regions; this small scanner only locates tag
/// boundaries within them and does not interpret or rewrite HTML content.
fn html_tag_ranges(source: &str, region: Range<usize>) -> Vec<Range<usize>> {
    let bytes = source.as_bytes();
    let mut cursor = region.start;
    let mut ranges = Vec::new();
    while cursor < region.end {
        if bytes[cursor..].starts_with(b"<!--") {
            cursor = source[cursor + 4..region.end]
                .find("-->")
                .map_or(region.end, |end| cursor + 4 + end + 3);
            continue;
        }
        if bytes[cursor] != b'<' {
            cursor += 1;
            continue;
        }
        let mut name = cursor + 1;
        if bytes.get(name) == Some(&b'/') {
            name += 1;
        }
        if !bytes.get(name).is_some_and(u8::is_ascii_alphabetic) {
            cursor += 1;
            continue;
        }
        let start = cursor;
        cursor = name + 1;
        let mut quote = None;
        while cursor < region.end {
            let byte = bytes[cursor];
            cursor += 1;
            match quote {
                Some(delimiter) if byte == delimiter => quote = None,
                Some(_) => {}
                None if byte == b'\'' || byte == b'"' => quote = Some(byte),
                None if byte == b'>' => break,
                None => {}
            }
        }
        ranges.push(start..cursor);
    }
    ranges
}
