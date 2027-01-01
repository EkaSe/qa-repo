use qar::{CatalogDiagnosticKind, DiagnosticKind, Identity, ValidationMode};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    ops::Range,
    path::PathBuf,
    process::ExitCode,
};

const HELP: &str = "qar catalog index [--repo-root PATH] [--format json] [--overlays]";

#[derive(serde::Deserialize)]
struct EditorOverlays {
    repository_root: PathBuf,
    managed_directory: PathBuf,
    files: BTreeMap<PathBuf, String>,
}

#[derive(Serialize)]
struct Position {
    line: usize,
    character: usize,
}

#[derive(Serialize)]
struct EditorRange {
    start: Position,
    end: Position,
}

struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        let bytes = text.as_bytes();
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' || (*byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                starts.push(index + 1);
            }
        }
        Self { text, starts }
    }

    fn position(&self, offset: usize) -> Position {
        let line = self.starts.partition_point(|start| *start <= offset) - 1;
        let prefix = &self.text[self.starts[line]..offset];
        let prefix = if line == 0 {
            prefix.strip_prefix('\u{feff}').unwrap_or(prefix)
        } else {
            prefix
        };
        Position {
            line,
            character: prefix.trim_end_matches('\r').encode_utf16().count(),
        }
    }

    fn range(&self, range: Range<usize>) -> EditorRange {
        EditorRange {
            start: self.position(range.start),
            end: self.position(range.end),
        }
    }
}

pub fn run(args: &[OsString]) -> ExitCode {
    if matches!(args, [_, flag] | [_, _, flag] if flag == "--help") {
        return crate::emit(HELP.as_bytes(), false, 0);
    }
    match index(args) {
        Ok(result) => crate::emit(
            json!({"schema_version":1,"command":"catalog index","result":result}).to_string().as_bytes(),
            false,
            0,
        ),
        Err((code, message)) => crate::emit(
            json!({"schema_version":1,"command":"catalog index","error":{"code":code,"message":message}}).to_string().as_bytes(),
            true,
            2,
        ),
    }
}

fn index(args: &[OsString]) -> Result<Value, (&'static str, String)> {
    let usage = || ("usage_error", HELP.to_owned());
    if !args.get(1).is_some_and(|arg| arg == "index") {
        return Err(usage());
    }
    let mut root = None;
    let mut format_seen = false;
    let mut overlay_input = false;
    let mut remaining = &args[2..];
    while let Some((flag, rest)) = remaining.split_first() {
        if flag == "--overlays" && !overlay_input {
            overlay_input = true;
            remaining = rest;
            continue;
        }
        let (value, rest) = rest.split_first().ok_or_else(usage)?;
        if flag == "--repo-root" && root.is_none() {
            root = Some(PathBuf::from(value));
        } else if flag == "--format" && value == "json" && !format_seen {
            format_seen = true;
        } else {
            return Err(usage());
        }
        remaining = rest;
    }
    let anchor = root
        .map_or_else(std::env::current_dir, Ok)
        .map_err(|cause| ("io_error", cause.to_string()))?;
    let root = qar::find_repository_root(&anchor)
        .map_err(|cause| (cause.code, cause.to_string()))?
        .ok_or_else(|| {
            (
                "not_a_checkout",
                "Open a folder in a Git checkout to index its qar catalog".into(),
            )
        })?;
    let config =
        qar::read_repository_config(&root).map_err(|cause| (cause.code, cause.to_string()))?;
    let managed = config
        .as_ref()
        .map_or(std::path::Path::new("cases"), |config| {
            config.managed_directory()
        });
    let overlays = if overlay_input {
        let input: EditorOverlays =
            super::read_editor_input().map_err(|message| ("invalid_editor_input", message))?;
        if input.repository_root != root || input.managed_directory != managed {
            return Err((
                "catalog_moved",
                "The saved catalog path changed during the editor scan".into(),
            ));
        }
        input.files
    } else {
        BTreeMap::new()
    };
    let mut catalog = qar::read_catalog_overlaid(&root, managed, overlays)
        .map_err(|cause| ("catalog_load_failed", cause.to_string()))?;
    let root = root.to_str().ok_or_else(|| {
        (
            "invalid_catalog_path",
            "The checkout path must be UTF-8".into(),
        )
    })?;
    if catalog
        .documents
        .iter()
        .any(|document| document.path.to_str().is_none())
    {
        return Err((
            "invalid_catalog_path",
            "Managed Markdown paths must be UTF-8".into(),
        ));
    }
    catalog.validate(ValidationMode::Publish);

    let mut seen = HashSet::new();
    let mut duplicates = HashSet::new();
    for document in &catalog.documents {
        for case in &document.parsed.cases {
            if let Some(range) = &case.id_range {
                let id = &document.source[range.clone()];
                if !seen.insert(id) {
                    duplicates.insert(id);
                }
            }
        }
    }

    let report = crate::catalog_report(&catalog);
    let messages = report["diagnostics"]
        .as_array()
        .expect("Catalog reports include diagnostics");
    let mut by_path: HashMap<_, Vec<_>> = HashMap::new();
    for (diagnostic, message) in catalog.diagnostics.iter().zip(messages) {
        by_path
            .entry(&diagnostic.path)
            .or_default()
            .push((diagnostic, message));
    }
    let files: Vec<_> = catalog.documents.iter().map(|document| {
        let lines = Lines::new(&document.source);
        let cases: Vec<_> = document.parsed.cases.iter().enumerate().map(|(case_index, case)| {
            let id = case.id_range.as_ref().map(|range| &document.source[range.clone()]);
            let identity = match &case.identity {
                _ if id.is_some_and(|id| duplicates.contains(id)) => "duplicate",
                Identity::Assigned(_) => "assigned",
                Identity::Unassigned => "missing",
                Identity::Invalid => "invalid",
            };
            json!({
                "id": id, "identity": identity,
                "range": lines.range(document.parsed.items[case.item_index].marker_range.clone()),
                "case_index": case_index,
                "comment_range": case.comment_ranges.first().map(|range| lines.range(range.clone())),
                "label": case.label(&document.source, &document.parsed.items),
            })
        }).collect();

        let diagnostics: Vec<_> = by_path.get(&document.path).into_iter().flatten().map(|(diagnostic, message)| {
            json!({"code":message["code"],"message":message["message"],"range":lines.range(diagnostic.source_range.clone())})
        }).collect();
        json!({"path":crate::display_path(&document.path),"sha256":qar::source_fingerprint(&document.source),
               "cases":cases,"diagnostics":diagnostics})
    }).collect();
    let absence_reliable = !catalog.diagnostics.iter().any(|d| {
        matches!(
            d.kind,
            CatalogDiagnosticKind::Document(
                DiagnosticKind::MalformedMetadata
                    | DiagnosticKind::MisplacedMetadata
                    | DiagnosticKind::MultipleMetadata
            )
        )
    });
    Ok(json!({
        "repository_root":root,
        "managed_directory":crate::display_path(managed),
        "archive_directory":config.as_ref().and_then(|config| config.archive_directory()).map(crate::display_path),
        "absence_reliable":absence_reliable,
        "files":files,
    }))
}
