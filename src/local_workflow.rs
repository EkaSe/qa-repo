//! Local run discovery and creation; CLI interaction and process lifetime stay outside.
use crate::{
    directory::{self, ExpectedTarget, directory as safe_directory},
    portable::{self, Bundle, Error},
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub fn checkout(start: &Path) -> Result<PathBuf, Error> {
    crate::git_worktree_root(start)
        .map_err(|e| portable::error("git_read_failed", e.to_string()))?
        .canonicalize()
        .map_err(|e| portable::error("local_io", e.to_string()))
}

pub fn review_branch(root: &Path, branch: &str) -> Result<crate::AcceptedCatalog, Error> {
    let common = crate::git::local_repository(root, branch)
        .map_err(|e| portable::error("git_read_failed", e.to_string()))?;
    let source = crate::read_configured_git_catalog(&common, None, &format!("refs/heads/{branch}"))
        .map_err(|e| portable::error("git_read_failed", e.to_string()))?;
    crate::AcceptedCatalog::from_published(source)
        .map_err(|e| portable::error("invalid_catalog", e.to_string()))
}

fn outside_catalog(root: &Path, output: &Path, managed: &str) -> Result<(), Error> {
    let absolute = if output.is_absolute() {
        output.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|e| portable::error("local_io", e.to_string()))?
            .join(output)
    };
    // Component inspection rejects traversal and reparses before any creation.
    let mut ancestor = absolute.as_path();
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| portable::error("unsafe_path", "Output has no existing parent"))?;
    }
    let resolved_ancestor = safe_directory(ancestor, false)?;
    if absolute.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    }) {
        return Err(portable::error(
            "unsafe_path",
            "Output must not contain parent or current-directory components",
        ));
    }
    // Resolve existing aliases (including Windows short names) before comparing
    // the future destination with the canonical checkout's managed directory.
    let absolute = resolved_ancestor.join(
        absolute
            .strip_prefix(ancestor)
            .map_err(|_| portable::error("unsafe_path", "Cannot resolve output parent"))?,
    );
    let managed = root.join(managed);
    let normalize = |p: &Path| {
        let value = p.to_string_lossy().replace("\\\\?\\", "");
        if cfg!(windows) {
            value.to_lowercase()
        } else {
            value
        }
    };
    if Path::new(&normalize(&absolute)).starts_with(Path::new(&normalize(&managed))) {
        return Err(portable::error(
            "unsafe_path",
            "Run output must be outside the managed catalog",
        ));
    }
    Ok(())
}

fn ignore_default_store(root: &Path) -> Result<(), Error> {
    let store = safe_directory(&root.join(".qar/runs"), true)?;
    let _held = directory::lock(&store.join(".qar.lock"))?;
    let path = root.join(".gitignore");
    let mut bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(portable::error("local_io", e.to_string())),
    };
    if bytes
        .split(|b| *b == b'\n')
        .any(|line| line.strip_suffix(b"\r").unwrap_or(line) == b"/.qar/runs/")
    {
        return Ok(());
    }
    let newline: &[u8] = if bytes.windows(2).any(|s| s == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.extend_from_slice(newline);
    }
    bytes.extend_from_slice(b"/.qar/runs/");
    bytes.extend_from_slice(newline);
    directory::atomic_file(root, ".gitignore", &bytes)
}

pub fn create(
    root: &Path,
    output: Option<&Path>,
    name: Option<String>,
) -> Result<(PathBuf, Bundle), Error> {
    create_selected(root, output, name, None, None)
}

pub fn create_selected(
    root: &Path,
    output: Option<&Path>,
    name: Option<String>,
    branch: Option<&str>,
    revision: Option<&str>,
) -> Result<(PathBuf, Bundle), Error> {
    let root = checkout(root)?;
    let mut bundle = prepare_source(&root, branch, revision)?;
    if let Some(name) = name {
        bundle.manifest.name = Some(name);
        bundle.manifest.format_version = bundle.manifest.format_version.max(3);
    }
    bundle.validate()?;
    let path = output
        .map(Path::to_owned)
        .unwrap_or_else(|| root.join(".qar/runs").join(bundle.manifest.id.to_string()));
    outside_catalog(&root, &path, &bundle.manifest.managed_directory)?;
    if output.is_none() {
        ignore_default_store(&root)?;
    }
    directory::save(&path, &bundle, ExpectedTarget::Absent)?;
    Ok((
        path.canonicalize()
            .map_err(|e| portable::error("local_io", e.to_string()))?,
        bundle,
    ))
}

#[derive(Debug, Serialize)]
pub struct RunSummary {
    pub id: Uuid,
    pub name: Option<String>,
    pub source_branch: Option<String>,
    pub commit_id: String,
    pub path: PathBuf,
    pub created_at: String,
    pub state: crate::RunState,
    pub case_count: usize,
    pub completed: usize,
    pub counts: [usize; 5],
}
#[derive(Debug, Serialize)]
pub struct Warning {
    pub path: PathBuf,
    pub code: &'static str,
    pub message: String,
}
#[derive(Debug, Serialize)]
pub struct RunList {
    pub runs: Vec<RunSummary>,
    pub warnings: Vec<Warning>,
}

pub fn list(root: &Path) -> Result<RunList, Error> {
    let root = checkout(root)?;
    let path = root.join(".qar/runs");
    let mut result = RunList {
        runs: Vec::new(),
        warnings: Vec::new(),
    };
    if !path
        .try_exists()
        .map_err(|e| portable::error("local_io", e.to_string()))?
    {
        return Ok(result);
    }
    let store = safe_directory(&path, false)?;
    for entry in fs::read_dir(store).map_err(|e| portable::error("local_io", e.to_string()))? {
        let entry = entry.map_err(|e| portable::error("local_io", e.to_string()))?;
        let filename = entry.file_name();
        let Some(filename) = filename.to_str() else {
            continue;
        };
        let Ok(id) = Uuid::parse_str(filename) else {
            continue;
        };
        if id.to_string() != filename {
            continue;
        }
        match directory::view_manifest(&entry.path(), Some(id)) {
            Ok(manifest) => {
                let counts = manifest.progress_counts();
                result.runs.push(RunSummary {
                    id,
                    name: manifest.name,
                    source_branch: manifest.source_branch,
                    commit_id: manifest.commit_id,
                    path: entry.path(),
                    created_at: manifest.created_at,
                    state: if manifest.closed_at.is_some() {
                        crate::RunState::Closed
                    } else {
                        crate::RunState::Open
                    },
                    case_count: manifest.cases.len(),
                    completed: counts[..4].iter().sum(),
                    counts,
                });
            }
            Err(e) => result.warnings.push(Warning {
                path: entry.path(),
                code: e.code,
                message: e.message,
            }),
        }
    }
    result.runs.sort_by_cached_key(|r| {
        std::cmp::Reverse((
            chrono::DateTime::parse_from_rfc3339(&r.created_at).ok(),
            r.id,
        ))
    });
    result.warnings.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(result)
}

enum SourceSelector<'a> {
    Branch(&'a str),
    Revision(&'a str),
}

/// Only checkout configuration chooses a default. Source bytes/config come from the pinned commit.
pub fn prepare_source(
    root: &Path,
    branch: Option<&str>,
    revision: Option<&str>,
) -> Result<Bundle, Error> {
    if branch.is_some() && revision.is_some() {
        return Err(portable::error(
            "conflicting_source",
            "Supply --branch or --revision, not both",
        ));
    }
    let config = match crate::read_repository_config(root) {
        Ok(config) => config,
        Err(e) if branch.is_some() || revision.is_some() => {
            eprintln!("Warning: checkout configuration is not used for explicit selection: {e}");
            None
        }
        Err(e) => return Err(portable::error("invalid_configuration", e.to_string())),
    };
    let selection = match (branch, revision) {
        (Some(branch), _) => SourceSelector::Branch(branch),
        (_, Some(revision)) => SourceSelector::Revision(revision),
        _ => SourceSelector::Branch(config.as_ref().and_then(|c| c.default_branch()).ok_or_else(|| {
            portable::error(
                "missing_default_branch",
                "Set [local] default_branch in checkout qar.toml, or supply --branch NAME or --revision REV",
            )
        })?),
    };
    let selector = match selection {
        SourceSelector::Branch(branch) => {
            if !crate::config::valid_branch(branch) {
                return Err(portable::error(
                    "invalid_branch",
                    "Expected a relative local branch name, e.g. main",
                ));
            }
            format!("refs/heads/{branch}")
        }
        SourceSelector::Revision(revision) => revision.to_owned(),
    };
    let (commit, source_branch) =
        crate::git::resolve_local_source(root, &selector).map_err(|e| {
            portable::error(
                "source_resolution_failed",
                format!("Cannot resolve {selector}: {e}"),
            )
        })?;
    let (catalog, managed) = crate::git::read_configured_git_snapshot(root, None, &commit)
        .map_err(|e| {
            portable::error(
                "git_read_failed",
                format!("Source {selector} at {commit}: {e}"),
            )
        })?;
    let catalog = crate::AcceptedCatalog::from_published(catalog).map_err(|e| {
        let mut message = format!("Source {selector} at {commit}: {e}");
        if let crate::AcceptedCatalogError::InvalidCatalog(diagnostics) = &e {
            for diagnostic in diagnostics {
                message.push_str(&format!(
                    "\n  {} bytes {}..{}: {:?}",
                    diagnostic.path.display(),
                    diagnostic.source_range.start,
                    diagnostic.source_range.end,
                    diagnostic.kind
                ));
            }
        }
        message.push_str("\nFix the reported source problems and commit before creating a run.");
        portable::error("invalid_catalog", message)
    })?;
    let managed = managed
        .to_str()
        .ok_or_else(|| portable::invalid("Managed path must be UTF-8"))?
        .replace('\\', "/");
    let mut bundle = Bundle::from_accepted(&catalog, &managed)?;
    bundle.manifest.source_branch = source_branch;
    if bundle.manifest.source_branch.is_some() {
        bundle.manifest.format_version = 4;
    }
    eprintln!("Source {selector} at {commit}");
    let checkout_managed = config
        .as_ref()
        .map(|c| c.managed_directory().to_string_lossy().into_owned());
    let mut paths = vec!["qar.toml", managed.as_str()];
    if let Some(path) = &checkout_managed {
        paths.push(path);
    }
    match crate::git::changed_source_paths(root, &paths) {
        Ok(changes) if !changes.is_empty() => {
            eprintln!(
                "Uncommitted source changes excluded (checkout local.default_branch is used only when selecting the default):"
            );
            for path in changes {
                eprintln!("  {path}");
            }
        }
        Err(e) => eprintln!("Warning: could not inspect excluded working changes: {e}"),
        _ => (),
    }
    bundle.validate()?;
    Ok(bundle)
}
