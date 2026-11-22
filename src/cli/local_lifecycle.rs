//! Convenient local start/list/open commands; no registry or background daemon.
use qar::{directory, local_workflow};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

const HELP: &str = "qar local start [--repo-root PATH] [--name NAME] [--out DIR] [--branch NAME --accept] [--no-browser] [--format human|json]\nqar local list [--repo-root PATH] [--format human|json]\nqar local open [DIR] [--no-browser] [--format human|json]\nStart always creates a new run. Open without DIR offers Resume or New run in a terminal. Helpers serve until Ctrl+C.";

fn ask(prompt: &str) -> Result<String, String> {
    if !io::stdin().is_terminal() {
        return Err(
            "A terminal is required for selection/confirmation; provide explicit options instead"
                .into(),
        );
    }
    eprint!("{prompt}");
    io::stderr().flush().map_err(|e| e.to_string())?;
    let mut text = String::new();
    io::stdin()
        .read_line(&mut text)
        .map_err(|e| e.to_string())?;
    if text.is_empty() {
        return Err("Input closed; no action taken".into());
    }
    Ok(text.trim().to_owned())
}

fn table(list: &local_workflow::RunList) -> String {
    let mut text = String::from("ID  NAME  CREATED (UTC)  PROGRESS  STATE\n");
    for run in &list.runs {
        text.push_str(&format!(
            "{}  {}  {}  {}/{}  {:?}\n",
            run.id,
            run.name.as_deref().unwrap_or("(unnamed)"),
            run.created_at,
            run.completed,
            run.case_count,
            run.state
        ));
    }
    if list.runs.is_empty() {
        text.push_str("No local runs.\n");
    }
    for warning in &list.warnings {
        eprintln!(
            "warning [{}]: {}: {}",
            warning.code,
            warning.path.display(),
            warning.message
        );
    }
    text
}

fn start(
    root: &Path,
    name: Option<String>,
    out: Option<&Path>,
    branch: Option<&str>,
    accept: bool,
    browser: bool,
    json: bool,
) -> Result<String, String> {
    qar::local_identity::for_write().map_err(|e| e.to_string())?;
    let root = local_workflow::checkout(root).map_err(|e| e.to_string())?;
    let expected = match directory::acceptance(&root).map_err(|e| e.to_string())? {
        Some(saved) => {
            if branch.is_some_and(|b| b != saved.branch) {
                return Err(format!(
                    "Published branch is already {}; use qar local accept explicitly to change acceptance",
                    saved.branch
                ));
            }
            saved.commit_id
        }
        None => {
            let branch = match branch {
                Some(branch) => branch.to_owned(),
                None if accept || json || !io::stdin().is_terminal() => return Err(
                    "No accepted catalog; specify --branch NAME --accept, or use qar local accept"
                        .into(),
                ),
                None => ask("Published branch to validate (e.g. main or master): ")?,
            };
            let reviewed =
                local_workflow::review_branch(&root, &branch).map_err(|e| e.to_string())?;
            let hash = reviewed.commit_id().to_owned();
            if !accept {
                if json {
                    return Err("First acceptance needs --accept in JSON mode".into());
                }
                eprintln!("Validated refs/heads/{branch} at {hash}.");
                if !ask("Accept this commit for new local runs? [y/N]: ")?.eq_ignore_ascii_case("y")
                {
                    return Err("Cancelled; acceptance and runs unchanged".into());
                }
            }
            directory::accept_initial(&root, &branch, &hash)
                .map_err(|e| e.to_string())?
                .commit_id
        }
    };
    let (path, _) = local_workflow::create_expected(&root, out, name, Some(&expected))
        .map_err(|e| e.to_string())?;
    qar::viewer::live::run_directory_open(path.clone(), browser, json).map_err(|e| {
        format!(
            "Run saved at {}; viewer could not start: {e}",
            path.display()
        )
    })?;
    Ok(String::new())
}

pub fn run(args: &[OsString]) -> Result<String, String> {
    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    let mut flags = std::collections::BTreeSet::new();
    let mut i = 1;
    while i < args.len() {
        let arg = args[i].to_str().ok_or("Arguments must be UTF-8")?;
        if matches!(arg, "--accept" | "--no-browser") {
            if !flags.insert(arg) {
                return Err("Repeated option".into());
            }
        } else if arg.starts_with("--") {
            if !matches!(
                arg,
                "--name" | "--out" | "--repo-root" | "--branch" | "--format"
            ) {
                return Err(HELP.into());
            }
            i += 1;
            let value = args
                .get(i)
                .and_then(|s| s.to_str())
                .ok_or("Missing option value")?;
            if options.insert(arg, value).is_some() {
                return Err("Repeated option".into());
            }
        } else {
            positional.push(arg);
        }
        i += 1;
    }
    let format = options.remove("--format").unwrap_or("human");
    let json = match format {
        "json" => true,
        "human" => false,
        _ => return Err("Format must be human or json".into()),
    };
    let browser = !flags.remove("--no-browser");
    let accept = flags.remove("--accept");
    let root_explicit = options.contains_key("--repo-root");
    let root = options.remove("--repo-root").map(PathBuf::from);
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let root = root.as_deref().unwrap_or(&here);
    match positional.as_slice() {
        ["start"] => {
            let name = options.remove("--name").map(str::to_owned);
            let out = options.remove("--out").map(PathBuf::from);
            let branch = options.remove("--branch");
            if !options.is_empty() {
                return Err(HELP.into());
            }
            start(root, name, out.as_deref(), branch, accept, browser, json)
        }
        ["list"] => {
            if !options.is_empty() || accept || !browser {
                return Err("Option does not apply to list".into());
            }
            let list = local_workflow::list(root).map_err(|e| e.to_string())?;
            if json {
                serde_json::to_string_pretty(&list)
                    .map(|s| format!("{s}\n"))
                    .map_err(|e| e.to_string())
            } else {
                Ok(table(&list))
            }
        }
        ["open", path] => {
            if !options.is_empty() || accept || root_explicit {
                return Err("Explicit directory open does not use repository options".into());
            }
            qar::viewer::live::run_directory_open(PathBuf::from(path), browser, json)?;
            Ok(String::new())
        }
        ["open"] => {
            if !options.is_empty() || accept || json {
                return Err("Use an explicit directory for JSON open".into());
            }
            let list = local_workflow::list(root).map_err(|e| e.to_string())?;
            eprint!("{}\n0: New run\n", table(&list));
            for (index, run) in list.runs.iter().enumerate() {
                eprintln!(
                    "{}: Open {} ({:?})",
                    index + 1,
                    run.name.as_deref().unwrap_or(&run.id.to_string()),
                    run.state
                );
            }
            let choice = ask("Choose run number (0 for New): ")?
                .parse::<usize>()
                .map_err(|_| "Invalid run choice")?;
            if choice == 0 {
                start(root, None, None, None, false, browser, false)
            } else {
                let run = list.runs.get(choice - 1).ok_or("Invalid run choice")?;
                qar::viewer::live::run_directory_open(run.path.clone(), browser, false)?;
                Ok(String::new())
            }
        }
        _ => Err(HELP.into()),
    }
}
