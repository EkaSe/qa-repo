use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use qarepo::{
    Catalog, CatalogDiagnosticKind, CatalogReadErrorKind, DiagnosticKind, Identity, read_catalog,
};
use serde_json::{Value, json};

const HELP: &str = "QARepo read-only catalog validation

Usage: qarepo validate [--repo-root PATH] [--managed-dir PATH] [--format human|json]

Defaults: --repo-root . --managed-dir cases --format human
Exit codes: 0 valid, 1 validation errors, 2 usage/load/output errors.
This validates the full local managed directory, not publication or reserved ID history.
Use --help for this message.";

struct Options {
    root: PathBuf,
    managed: PathBuf,
    json: bool,
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.as_slice() == [OsString::from("--help")]
        || args.as_slice() == [OsString::from("validate"), OsString::from("--help")]
    {
        return emit(HELP.as_bytes(), false, 0);
    }
    // Usage errors also honor an explicitly requested JSON output format.
    let json_requested = args
        .windows(2)
        .any(|pair| pair[0] == "--format" && pair[1] == "json");
    let options = match parse_args(&args) {
        Ok(options) => options,
        Err(message) => return emit_error(json_requested, "usage_error", &message, None),
    };
    let catalog = match read_catalog(&options.root, &options.managed) {
        Ok(catalog) => catalog,
        Err(error) => {
            let code = match error.kind {
                CatalogReadErrorKind::InvalidManagedDirectory => "invalid_managed_directory",
                CatalogReadErrorKind::LinkOrReparsePoint => "link_or_reparse_point",
                CatalogReadErrorKind::UnsupportedFileType => "unsupported_file_type",
                CatalogReadErrorKind::NotDirectory => "not_directory",
                CatalogReadErrorKind::Io(_) => "io_error",
            };
            return emit_error(options.json, code, &error.to_string(), Some(&error.path));
        }
    };
    let report = catalog_report(&catalog);
    let exit = if catalog.diagnostics.is_empty() { 0 } else { 1 };
    if options.json {
        emit(
            &serde_json::to_vec_pretty(&report).expect("Report contains JSON values only"),
            false,
            exit,
        )
    } else {
        emit(human_report(&report).as_bytes(), false, exit)
    }
}

fn parse_args(args: &[OsString]) -> Result<Options, String> {
    if args.first().is_none_or(|command| command != "validate") {
        return Err("Expected the validate command; use --help for usage".into());
    }
    let mut options = Options {
        root: PathBuf::from("."),
        managed: PathBuf::from("cases"),
        json: false,
    };
    let mut seen = Vec::new();
    let mut args = args[1..].iter();
    while let Some(flag) = args.next() {
        let flag = flag.to_str().ok_or("Option names must be valid Unicode")?;
        if !matches!(flag, "--repo-root" | "--managed-dir" | "--format") {
            return Err(format!("Unknown option: {flag}"));
        }
        if seen.contains(&flag) {
            return Err(format!("Repeated option: {flag}"));
        }
        seen.push(flag);
        let value = args
            .next()
            .filter(|value| !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("Missing value for {flag}"))?;
        match flag {
            "--repo-root" => options.root = PathBuf::from(value),
            "--managed-dir" => options.managed = PathBuf::from(value),
            "--format" => {
                options.json = match value.to_str() {
                    Some("human") => false,
                    Some("json") => true,
                    _ => return Err("Format must be human or json".into()),
                }
            }
            _ => unreachable!(),
        }
    }
    Ok(options)
}

fn catalog_report(catalog: &Catalog) -> Value {
    let cases = catalog
        .documents
        .iter()
        .flat_map(|document| &document.parsed.cases)
        .collect::<Vec<_>>();
    let diagnostics: Vec<_> = catalog.diagnostics.iter().map(|diagnostic| {
        let document = catalog.documents.iter().find(|document| document.path == diagnostic.path)
            .expect("Diagnostic belongs to a loaded document");
        let (code, message, related) = match &diagnostic.kind {
            CatalogDiagnosticKind::Document(kind) => (diagnostic_code(*kind), kind.message().to_owned(), Vec::new()),
            CatalogDiagnosticKind::DuplicateId { id, first_path, first_range } => {
                let first = catalog.documents.iter().find(|document| &document.path == first_path).unwrap();
                ("duplicate_id", format!("Test ID {id} is already used in another document"),
                    vec![location(first_path, &first.source, first_range.clone())])
            }
        };
        json!({
            "code": code, "severity": "error", "message": message,
            "location": location(&document.path, &document.source, diagnostic.source_range.clone()),
            "related_locations": related,
        })
    }).collect();
    json!({
        "schema_version": 1, "command": "validate", "scope": "managed_directory",
        "status": if diagnostics.is_empty() { "valid" } else { "invalid" },
        "summary": {
            "files": catalog.documents.len(), "cases": cases.len(),
            "unassigned_cases": cases.iter().filter(|case| case.identity == Identity::Unassigned).count(),
        },
        "diagnostics": diagnostics, "errors": [],
    })
}

fn diagnostic_code(kind: DiagnosticKind) -> &'static str {
    match kind {
        DiagnosticKind::MalformedMetadata => "malformed_metadata",
        DiagnosticKind::MisplacedMetadata => "misplaced_metadata",
        DiagnosticKind::MultipleMetadata => "multiple_metadata",
        DiagnosticKind::DuplicateId => "duplicate_id",
    }
}

fn location(path: &Path, source: &str, range: std::ops::Range<usize>) -> Value {
    let prefix = &source[..range.start];
    let mut line = 1;
    let mut line_start = 0;
    let mut bytes = prefix.bytes().enumerate().peekable();
    while let Some((index, byte)) = bytes.next() {
        if byte == b'\r' {
            line += 1;
            line_start = index + 1;
            if bytes.peek().is_some_and(|(_, next)| *next == b'\n') {
                bytes.next();
                line_start += 1;
            }
        } else if byte == b'\n' {
            line += 1;
            line_start = index + 1;
        }
    }
    json!({
        "path": path.components().map(|component| component.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"),
        "path_scope": "managed_directory",
        "byte_range": { "start": range.start, "end": range.end },
        "line": line, "column": source[line_start..range.start].chars().count() + 1,
    })
}

fn human_report(report: &Value) -> String {
    let mut output = String::new();
    for diagnostic in report["diagnostics"].as_array().unwrap() {
        let location = &diagnostic["location"];
        output.push_str(&format!(
            "{}:{}:{}: error [{}]: {}\n",
            location["path"].as_str().unwrap(),
            location["line"],
            location["column"],
            diagnostic["code"].as_str().unwrap(),
            diagnostic["message"].as_str().unwrap()
        ));
        for related in diagnostic["related_locations"].as_array().unwrap() {
            output.push_str(&format!(
                "  First occurrence: {}:{}:{}\n",
                related["path"].as_str().unwrap(),
                related["line"],
                related["column"]
            ));
        }
    }
    let summary = &report["summary"];
    output.push_str(&format!(
        "Validation {}: {} files, {} cases, {} unassigned, {} errors.\n",
        if report["status"] == "valid" {
            "passed"
        } else {
            "failed"
        },
        summary["files"],
        summary["cases"],
        summary["unassigned_cases"],
        report["diagnostics"].as_array().unwrap().len()
    ));
    output
}

fn emit_error(json_output: bool, code: &str, message: &str, path: Option<&Path>) -> ExitCode {
    if json_output {
        let report = json!({
            "schema_version": 1, "command": "validate", "scope": "managed_directory", "status": "error",
            "summary": null, "diagnostics": [],
            "errors": [{ "code": code, "message": message,
                "path": path.map(|path| path.to_string_lossy()), "path_scope": if path.is_some() { Some("filesystem") } else { None } }],
        });
        emit(
            &serde_json::to_vec_pretty(&report).expect("Report contains JSON values only"),
            false,
            2,
        )
    } else {
        emit(format!("error [{code}]: {message}\n").as_bytes(), true, 2)
    }
}

fn emit(bytes: &[u8], stderr: bool, exit: u8) -> ExitCode {
    let mut output: Box<dyn Write> = if stderr {
        Box::new(io::stderr().lock())
    } else {
        Box::new(io::stdout().lock())
    };
    if let Err(error) = output.write_all(bytes).and_then(|()| {
        if !bytes.ends_with(b"\n") {
            output.write_all(b"\n")?;
        }
        output.flush()
    }) {
        eprintln!("Cannot write output: {error}");
        return ExitCode::from(2);
    }
    ExitCode::from(exit)
}
