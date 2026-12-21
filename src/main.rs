use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use qar::{
    Catalog, CatalogDiagnosticKind, CatalogReadErrorKind, DiagnosticKind, Identity, ValidationMode,
    ValidationScope, find_repository_root, init_repository, read_catalog,
    read_configured_git_catalog, read_repository_config, read_selected_catalog,
};
use serde_json::{Value, json};
mod cli;

const HELP: &str = "qar repository setup and catalog validation

Usage: qar validate [--repo-root PATH] [--managed-dir PATH] [--revision REV] [--file PATH ...] [--mode draft|publish] [--format human|json]
       qar init [--repo-root PATH] [--managed-dir PATH] [--format human|json]
       qar fix [--repo-root PATH] [--offline] [--format human|json]
       qar local start|list|open|run|result ...
       qar config identity ...

Managed directory: explicit --managed-dir, then root qar.toml, then cases/.
Without --repo-root, discover the nearest checkout root; otherwise use the current directory.
Defaults: --mode draft --format human
init creates missing configuration/directories and runs draft validation; it does not publish.
Exit codes: 0 valid, 1 validation errors, 2 usage/load/output errors.
--file paths are managed-relative; the full catalog is still read for identity context.
--revision reads a local Git commit without checkout; cannot be combined with --file.
Local checks do not establish publication or reserved ID history validity.
Publish mode requires IDs; draft mode permits placeholders.
Use --help for this message.";

#[cfg(feature = "shared-service")]
const EDITION_HELP: &str = "\nStart the shared service: qar serve
Shared CLI commands: project, run, result, admin, config credential.
Online ID allocation: qar fix --online --project UUID [--service URL].
Serve uses DATABASE_URL and QAR_LISTEN_ADDR. QAR_GIT_CACHE_DIR sets the remote cache root.\n";

#[cfg(not(feature = "shared-service"))]
const EDITION_HELP: &str = "\nLocal-only build. ID allocation defaults to offline.\n";

struct Options {
    root: PathBuf,
    managed: Option<PathBuf>,
    root_explicit: bool,
    init: bool,
    json: bool,
    files: Vec<PathBuf>,
    mode: ValidationMode,
    revision: Option<String>,
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    #[cfg(feature = "shared-service")]
    if args.first().is_some_and(|s| s == "admin")
        || (args.first().is_some_and(|s| s == "config")
            && args.get(1).is_some_and(|s| s == "credential"))
    {
        return match cli::admin::run(&args) {
            Ok(output) => emit(output.as_bytes(), false, 0),
            Err(error) => emit(format!("error: {error}\n").as_bytes(), true, 2),
        };
    }
    if args.first().is_some_and(|s| s == "fix") {
        return match cli::fix::run(&args) {
            Ok(output) => emit(output.as_bytes(), false, 0),
            Err(error) => emit(format!("error: {error}\n").as_bytes(), true, 2),
        };
    }
    if args.first().is_some_and(|s| s == "config") {
        return match cli::identity::run(&args) {
            Ok(output) => emit(output.as_bytes(), false, 0),
            Err(error) => emit(format!("error: {error}\n").as_bytes(), true, 2),
        };
    }
    if args.first().is_some_and(|arg| arg == "local") {
        return match cli::local::run(&args) {
            Ok(output) => emit(output.as_bytes(), false, 0),
            Err(error) => emit(format!("error: {error}\n").as_bytes(), true, 2),
        };
    }
    #[cfg(feature = "shared-service")]
    if args
        .first()
        .is_some_and(|arg| arg == "project" || arg == "run" || arg == "result")
    {
        return match cli::service_client::run(&args) {
            Ok(output) => emit(output.as_bytes(), false, 0),
            Err(error) => emit(format!("error: {error}\n").as_bytes(), true, 2),
        };
    }
    #[cfg(feature = "shared-service")]
    if args.first().is_some_and(|command| command == "serve")
        && args.get(1).is_none_or(|arg| arg != "--help")
    {
        if args.len() != 1 {
            return emit(b"error [usage_error]: serve takes no arguments; configure DATABASE_URL and QAR_LISTEN_ADDR in the environment", true, 2);
        }
        return match qar::service::run_from_env() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => emit(
                format!("error [{}]: {error}\n", error.code()).as_bytes(),
                true,
                2,
            ),
        };
    }
    #[cfg(not(feature = "shared-service"))]
    if args.first().is_some_and(|arg| {
        matches!(
            arg.to_str(),
            Some("serve" | "project" | "run" | "result" | "admin")
        )
    }) || (args.first().is_some_and(|arg| arg == "config")
        && args.get(1).is_some_and(|arg| arg == "credential"))
    {
        return emit(b"error: This command requires the shared-service build. See qar --help for local commands.\n", true, 2);
    }
    if args.as_slice() == [OsString::from("--help")]
        || args.as_slice() == [OsString::from("validate"), OsString::from("--help")]
        || args.as_slice() == [OsString::from("init"), OsString::from("--help")]
        || args.as_slice() == [OsString::from("serve"), OsString::from("--help")]
    {
        return emit(format!("{HELP}\n{EDITION_HELP}").as_bytes(), false, 0);
    }
    // Usage errors also honor an explicitly requested JSON output format.
    let json_requested = args
        .windows(2)
        .any(|pair| pair[0] == "--format" && pair[1] == "json");
    let requested_mode = args
        .windows(2)
        .find(|pair| pair[0] == "--mode")
        .map(|pair| match pair[1].to_str() {
            Some("draft") => Some(ValidationMode::Draft),
            Some("publish") => Some(ValidationMode::Publish),
            _ => None,
        })
        .unwrap_or(Some(ValidationMode::Draft));
    let mut options = match parse_args(&args) {
        Ok(options) => options,
        Err(message) => {
            return emit_command_error(
                json_requested,
                "usage_error",
                &message,
                None,
                if args.iter().any(|arg| arg == "--file") {
                    "selected_files"
                } else {
                    "managed_directory"
                },
                requested_mode,
                if args.first().is_some_and(|arg| arg == "init") {
                    "init"
                } else {
                    "validate"
                },
            );
        }
    };
    let scope = if options.files.is_empty() {
        "managed_directory"
    } else {
        "selected_files"
    };
    let mut commit_id = None;
    let mut initialization = None;
    if options.init {
        match init_repository(&options.root, options.managed.as_deref()) {
            Ok(result) => {
                initialization = Some(json!({"configured":true, "created":result.created,
                    "repository_root": result.root.to_string_lossy(),
                    "managed_directory": display_path(result.config.managed_directory()),
                    "connected":false, "accepted_catalog":false}));
                options.root = result.root;
                options.managed = Some(result.config.managed_directory().to_owned());
            }
            Err(error) => {
                return emit_command_error(
                    options.json,
                    error.code,
                    &error.to_string(),
                    error.path.as_deref(),
                    scope,
                    Some(options.mode),
                    "init",
                );
            }
        }
    } else if !options.root_explicit {
        match find_repository_root(&options.root) {
            Ok(Some(root)) => options.root = root,
            Ok(None) => (),
            Err(error) => {
                return emit_error(
                    options.json,
                    error.code,
                    &error.to_string(),
                    error.path.as_deref(),
                    scope,
                    Some(options.mode),
                );
            }
        }
    }
    let loaded = if let Some(revision) = &options.revision {
        match read_configured_git_catalog(&options.root, options.managed.as_deref(), revision) {
            Ok(snapshot) => {
                commit_id = Some(snapshot.commit_id);
                Ok(snapshot.catalog)
            }
            Err(error) => {
                return emit_error(
                    options.json,
                    error.kind.code(),
                    &error.to_string(),
                    None,
                    scope,
                    Some(options.mode),
                );
            }
        }
    } else {
        let config = match read_repository_config(&options.root) {
            Ok(config) => config,
            Err(error) => {
                return emit_command_error(
                    options.json,
                    error.code,
                    &error.to_string(),
                    error.path.as_deref(),
                    scope,
                    Some(options.mode),
                    if options.init { "init" } else { "validate" },
                );
            }
        };
        let managed = options.managed.as_deref().unwrap_or_else(|| {
            config
                .as_ref()
                .map_or(Path::new("cases"), |config| config.managed_directory())
        });
        if options.files.is_empty() {
            read_catalog(&options.root, managed)
        } else {
            read_selected_catalog(&options.root, managed, &options.files)
        }
    };
    let mut catalog = match loaded {
        Ok(catalog) => catalog,
        Err(error) => {
            let code = match error.kind {
                CatalogReadErrorKind::InvalidManagedDirectory => "invalid_managed_directory",
                CatalogReadErrorKind::InvalidSelection => "invalid_selection",
                CatalogReadErrorKind::LinkOrReparsePoint => "link_or_reparse_point",
                CatalogReadErrorKind::UnsupportedFileType => "unsupported_file_type",
                CatalogReadErrorKind::NotDirectory => "not_directory",
                CatalogReadErrorKind::Io(_) => "io_error",
            };
            let message = if options.init {
                format!("Repository configured locally, but draft catalog loading failed: {error}")
            } else {
                error.to_string()
            };
            return emit_command_error(
                options.json,
                code,
                &message,
                Some(&error.path),
                scope,
                Some(options.mode),
                if options.init { "init" } else { "validate" },
            );
        }
    };
    catalog.validate(options.mode);
    let mut report = catalog_report(&catalog);
    if let Some(initialization) = initialization {
        report["command"] = json!("init");
        report["initialization"] = initialization;
    }
    if let Some(commit_id) = commit_id {
        report["validation_context"]["source"] = json!("git_commit");
        report["validation_context"]["commit_id"] = json!(commit_id);
    }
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
    if args
        .first()
        .is_none_or(|command| command != "validate" && command != "init")
    {
        return Err("Expected validate or init; use --help for usage".into());
    }
    let mut options = Options {
        root: PathBuf::from("."),
        managed: None,
        root_explicit: false,
        init: args[0] == "init",
        json: false,
        files: Vec::new(),
        mode: ValidationMode::Draft,
        revision: None,
    };
    let mut seen = Vec::new();
    let mut args = args[1..].iter();
    while let Some(flag) = args.next() {
        let flag = flag.to_str().ok_or("Option names must be valid Unicode")?;
        if !matches!(
            flag,
            "--repo-root" | "--managed-dir" | "--format" | "--file" | "--mode" | "--revision"
        ) {
            return Err(format!("Unknown option: {flag}"));
        }
        if options.init && !matches!(flag, "--repo-root" | "--managed-dir" | "--format") {
            return Err(format!("Option {flag} is not supported by init"));
        }
        if flag != "--file" && seen.contains(&flag) {
            return Err(format!("Repeated option: {flag}"));
        }
        seen.push(flag);
        let value = args
            .next()
            .filter(|value| !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("Missing value for {flag}"))?;
        match flag {
            "--repo-root" => {
                options.root = PathBuf::from(value);
                options.root_explicit = true;
            }
            "--managed-dir" => options.managed = Some(PathBuf::from(value)),
            "--file" => options.files.push(PathBuf::from(value)),
            "--revision" => {
                options.revision = Some(
                    value
                        .to_str()
                        .ok_or("Revision must be valid Unicode")?
                        .to_owned(),
                )
            }
            "--mode" => {
                options.mode = match value.to_str() {
                    Some("draft") => ValidationMode::Draft,
                    Some("publish") => ValidationMode::Publish,
                    _ => return Err("Mode must be draft or publish".into()),
                }
            }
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
    if options.revision.is_some() && !options.files.is_empty() {
        return Err("--revision cannot be combined with --file in this increment".into());
    }
    Ok(options)
}

fn catalog_report(catalog: &Catalog) -> Value {
    let selected: Vec<_> = catalog
        .documents
        .iter()
        .filter(|document| catalog.is_selected(&document.path))
        .collect();
    let cases = catalog
        .documents
        .iter()
        .filter(|document| catalog.is_selected(&document.path))
        .flat_map(|document| &document.parsed.cases)
        .collect::<Vec<_>>();
    let diagnostics: Vec<_> = catalog.diagnostics.iter().map(|diagnostic| {
        let document = catalog.documents.iter().find(|document| document.path == diagnostic.path)
            .expect("Diagnostic belongs to a loaded document");
        let (code, message, related) = match &diagnostic.kind {
            CatalogDiagnosticKind::Document(kind) => (diagnostic_code(*kind), kind.message().to_owned(), Vec::new()),
            CatalogDiagnosticKind::MissingId => ("missing_id", "Publish mode requires an assigned numeric ID for every selected case".to_owned(), Vec::new()),
            CatalogDiagnosticKind::DuplicateId { id, first_path, first_range } => {
                let first = catalog.documents.iter().find(|document| &document.path == first_path).unwrap();
                ("duplicate_id", format!("Test ID {id} is already used in another document"),
                    vec![location(first_path, &first.source, first_range.clone())])
            }
        };
        json!({
            "code": code, "severity": "error", "message": message,
            "location": location(&document.path, &document.source, diagnostic.source_range.clone()),
            "related_locations": related, "context": !catalog.is_selected(&diagnostic.path),
        })
    }).collect();
    json!({
        "schema_version": 2, "command": "validate",
        "mode": mode_name(catalog.mode),
        "scope": if matches!(catalog.scope, ValidationScope::ManagedDirectory) { "managed_directory" } else { "selected_files" },
        "selected_files": match &catalog.scope { ValidationScope::ManagedDirectory => None, ValidationScope::SelectedFiles(paths) => Some(paths.iter().map(|path| display_path(path)).collect::<Vec<_>>()) },
        "validation_context": { "source": "working_tree", "files": catalog.documents.len() - selected.len() },
        "status": if diagnostics.is_empty() { "valid" } else { "invalid" },
        "summary": {
            "files": selected.len(), "cases": cases.len(),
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
        "path": display_path(path),
        "path_scope": "managed_directory",
        "byte_range": { "start": range.start, "end": range.end },
        "line": line, "column": source[line_start..range.start].chars().count() + 1,
    })
}

fn human_report(report: &Value) -> String {
    let mut output = String::new();
    if report["command"] == "init" {
        let init = &report["initialization"];
        output.push_str(&format!("Repository {}: {}\nManaged directory: {}\nConfigured locally; no service connection or accepted catalog was established.\n",
            if init["created"] == true { "initialized" } else { "already initialized" },
            init["repository_root"].as_str().unwrap(), init["managed_directory"].as_str().unwrap()));
    }
    if report["validation_context"]["source"] == "git_commit" {
        output.push_str(&format!(
            "Git commit: {}\n",
            report["validation_context"]["commit_id"].as_str().unwrap()
        ));
    }
    if report["mode"] == "publish" {
        output.push_str("Publish-mode local content checks; ID history/reservations and catalog acceptance are not checked.\n");
    }
    if report["scope"] == "selected_files" {
        output.push_str(&format!("Selected-file validation; {} unselected files read for identity context. This is not full-catalog validation.\n", report["validation_context"]["files"]));
    }
    for diagnostic in report["diagnostics"].as_array().unwrap() {
        let location = &diagnostic["location"];
        output.push_str(&format!(
            "{}:{}:{}: {} [{}]: {}\n",
            location["path"].as_str().unwrap(),
            location["line"],
            location["column"],
            if diagnostic["context"] == true {
                "context error"
            } else {
                "error"
            },
            diagnostic["code"].as_str().unwrap(),
            diagnostic["message"].as_str().unwrap()
        ));
        for related in diagnostic["related_locations"].as_array().unwrap() {
            output.push_str(&format!(
                "  Related occurrence: {}:{}:{}\n",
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

fn display_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn mode_name(mode: ValidationMode) -> &'static str {
    match mode {
        ValidationMode::Draft => "draft",
        ValidationMode::Publish => "publish",
    }
}

fn emit_error(
    json_output: bool,
    code: &str,
    message: &str,
    path: Option<&Path>,
    scope: &str,
    mode: Option<ValidationMode>,
) -> ExitCode {
    emit_command_error(json_output, code, message, path, scope, mode, "validate")
}

fn emit_command_error(
    json_output: bool,
    code: &str,
    message: &str,
    path: Option<&Path>,
    scope: &str,
    mode: Option<ValidationMode>,
    command: &str,
) -> ExitCode {
    if json_output {
        let report = json!({
            "schema_version": 2, "command": command, "scope": scope, "status": "error",
            "mode": mode.map(mode_name),
            "summary": null, "diagnostics": [],
            "errors": [{ "code": code, "message": message,
                "path": path.map(|path| path.to_string_lossy()), "path_scope": if path.is_some() { Some(if code == "invalid_selection" { "managed_directory" } else { "filesystem" }) } else { None } }],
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
