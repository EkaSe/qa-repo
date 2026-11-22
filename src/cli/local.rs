//! Standalone CLI: direct directory/core calls, no HTTP or database runtime.
use qar::{
    ResultStatus, directory,
    portable::{Bundle, ResultRecord},
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

const HELP: &str = "Standalone commands:
  qar local start [--name NAME] [--out DIR] [--branch NAME --accept] [--no-browser]
  qar local list [--repo-root PATH] [--format human|json]
  qar local open [DIR] [--no-browser]
  qar local accept --repo-root PATH --branch main
  qar local run create --repo-root PATH --out DIR
  qar local run show DIR
  qar local run view DIR --out FILE.html
  qar local run serve DIR
  qar local result record DIR CASE_ID --status passed|failed|skipped|blocked|not_run [--details-file PATH]
  qar local result overwrite DIR CASE_ID --expected-revision N --status STATUS [--details-file PATH]
  qar local run close DIR
  qar local run export DIR --out DIR [--confirm-replace DESTINATION_FINGERPRINT]
All commands accept --format human|json. Keep run directories outside the managed catalog.
Local accept validates the configured local published branch; creation uses its saved accepted hash.
Local run serve starts a loopback HTTP viewer; other commands need no HTTP service.
No PostgreSQL, Git index/ref/source writes, ID allocation, or automatic merging.";

fn output(bundle: &Bundle, json: bool, documents: bool) -> Result<String, String> {
    if json {
        return serde_json::to_string_pretty(bundle)
            .map(|text| format!("{text}\n"))
            .map_err(|cause| cause.to_string());
    }
    let mut text = format!(
        "Run {}\nCommit {}\nState {:?}\n{} cases, {} results; execution version unknown\n",
        bundle.manifest.id,
        bundle.manifest.commit_id,
        bundle.state(),
        bundle.manifest.cases.len(),
        bundle.manifest.results.len()
    );
    if let Some(name) = &bundle.manifest.name {
        text.push_str(&format!("Name: {name}\n"));
    }
    for result in &bundle.manifest.results {
        text.push_str(&format!(
            "Case {}: {} (revision {})\n",
            result.case_id,
            result.status.as_str(),
            result.revision
        ));
        if let Some(details) = &result.details {
            text.push_str(&format!("  Details: {details}\n"));
        }
    }
    if documents {
        for doc in &bundle.manifest.documents {
            text.push_str(&format!(
                "\n--- {} ---\n{}",
                doc.path, bundle.sources[&doc.hash]
            ));
        }
    }
    Ok(text)
}
fn result_output(result: &ResultRecord) -> Result<String, String> {
    serde_json::to_string_pretty(result)
        .map(|value| format!("{value}\n"))
        .map_err(|cause| cause.to_string())
}

pub fn run(args: &[OsString]) -> Result<String, String> {
    if args.iter().any(|arg| arg == "--help") {
        return Ok(format!("{HELP}\n"));
    }
    if args
        .get(1)
        .is_some_and(|arg| arg == "start" || arg == "list" || arg == "open")
    {
        return super::local_lifecycle::run(args);
    }
    let args: Vec<_> = args
        .iter()
        .map(|arg| arg.to_str().ok_or("Local arguments must be UTF-8"))
        .collect::<Result<_, _>>()?;
    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index];
        if arg.starts_with("--") {
            if !matches!(
                arg,
                "--repo-root"
                    | "--branch"
                    | "--out"
                    | "--status"
                    | "--details-file"
                    | "--expected-revision"
                    | "--confirm-replace"
                    | "--format"
            ) {
                return Err("Unknown standalone option".into());
            }
            index += 1;
            let value = *args.get(index).ok_or("Missing option value")?;
            if options.insert(arg, value).is_some() {
                return Err("Repeated option".into());
            }
        } else {
            positional.push(arg);
        }
        index += 1;
    }
    let format = options.remove("--format").unwrap_or("human");
    if !matches!(format, "human" | "json") {
        return Err("Format must be human or json".into());
    }
    let json = format == "json";
    let required = |options: &mut BTreeMap<&str, &str>, name: &str| {
        options
            .remove(name)
            .map(str::to_owned)
            .ok_or_else(|| format!("Missing required {name}"))
    };
    let no_options = |options: &BTreeMap<&str, &str>| {
        if options.is_empty() {
            Ok(())
        } else {
            Err("Option does not apply to this standalone command".to_owned())
        }
    };
    match positional.as_slice() {
        ["local", "run", "serve", dir] => {
            no_options(&options)?;
            if json {
                return Err("Local viewer prints its URL and serves until Ctrl+C; --format json is unavailable".into());
            }
            qar::viewer::live::run_directory(PathBuf::from(dir))?;
            Ok(String::new())
        }
        ["local", "accept"] => {
            let root = required(&mut options, "--repo-root")?;
            let branch = required(&mut options, "--branch")?;
            no_options(&options)?;
            let accepted =
                directory::accept(Path::new(&root), &branch).map_err(|cause| cause.to_string())?;
            serde_json::to_string_pretty(&accepted)
                .map(|value| format!("{value}\n"))
                .map_err(|cause| cause.to_string())
        }
        ["local", "run", "create"] => {
            let root = required(&mut options, "--repo-root")?;
            let out = required(&mut options, "--out")?;
            no_options(&options)?;
            let bundle = directory::create(Path::new(&root)).map_err(|cause| cause.to_string())?;
            // Never accidentally add snapshot checkboxes to the source catalog.
            let checkout = qar::git_worktree_root(Path::new(&root))
                .map_err(|cause| cause.to_string())?
                .canonicalize()
                .map_err(|cause| cause.to_string())?;
            let absolute = if Path::new(&out).is_absolute() {
                PathBuf::from(&out)
            } else {
                std::env::current_dir()
                    .map_err(|cause| cause.to_string())?
                    .join(&out)
            };
            let managed = checkout.join(&bundle.manifest.managed_directory);
            let comparable = absolute.to_string_lossy().replace("\\\\?\\", "");
            let managed = managed.to_string_lossy().replace("\\\\?\\", "");
            let (comparable, managed) = if cfg!(windows) {
                (comparable.to_lowercase(), managed.to_lowercase())
            } else {
                (comparable, managed)
            };
            if Path::new(&comparable).starts_with(Path::new(&managed)) {
                return Err("Run output must be outside the managed catalog".into());
            }
            directory::save(Path::new(&out), &bundle, directory::ExpectedTarget::Absent)
                .map_err(|cause| cause.to_string())?;
            output(&bundle, json, false)
        }
        ["local", "run", "show", dir] => {
            no_options(&options)?;
            output(
                &directory::read(Path::new(dir)).map_err(|cause| cause.to_string())?,
                json,
                true,
            )
        }
        ["local", "run", "close", dir] => {
            no_options(&options)?;
            output(
                &directory::close(Path::new(dir)).map_err(|cause| cause.to_string())?,
                json,
                false,
            )
        }
        ["local", "run", "view", dir] => {
            let out = required(&mut options, "--out")?;
            no_options(&options)?;
            let bundle = directory::read(Path::new(dir)).map_err(|cause| cause.to_string())?;
            super::view::save(&bundle, Path::new(&out), Some(Path::new(dir)))?;
            if json {
                Ok(format!(
                    "{}\n",
                    serde_json::json!({"id":bundle.manifest.id,"file":out})
                ))
            } else {
                Ok(format!(
                    "Read-only snapshot saved to {out}. Open it in your browser.\n"
                ))
            }
        }
        ["local", "run", "export", dir] => {
            let out = required(&mut options, "--out")?;
            let confirmed = options.remove("--confirm-replace");
            no_options(&options)?;
            let bundle = directory::read(Path::new(dir)).map_err(|cause| cause.to_string())?;
            super::transfer::save(&bundle, Path::new(&out), confirmed)?;
            output(&bundle, json, false)
        }
        ["local", "result", operation, dir, id] if matches!(*operation, "record" | "overwrite") => {
            let status = required(&mut options, "--status")?;
            let status: ResultStatus = serde_json::from_value(serde_json::Value::String(status))
                .map_err(|_| "Status must be passed, failed, skipped, blocked, or not_run")?;
            let expected = if *operation == "overwrite" {
                let value = required(&mut options, "--expected-revision")?
                    .parse::<u64>()
                    .map_err(|_| "Expected revision must be positive")?;
                if value == 0 || value > i64::MAX as u64 {
                    return Err("Expected revision must be a positive signed 64-bit integer".into());
                }
                Some(value)
            } else {
                None
            };
            let details = options
                .remove("--details-file")
                .map(|path| {
                    let source =
                        std::fs::read_to_string(path).map_err(|_| "Cannot read details file")?;
                    serde_json::from_str(&source)
                        .map_err(|_| "Details file must contain one JSON value")
                })
                .transpose()?;
            no_options(&options)?;
            result_output(
                &directory::write_result_attributed(
                    Path::new(dir),
                    id,
                    status,
                    details,
                    expected,
                    Some(qar::local_identity::for_write().map_err(|cause| cause.to_string())?),
                )
                .map_err(|cause| cause.to_string())?,
            )
        }
        _ => Err(HELP.into()),
    }
}
