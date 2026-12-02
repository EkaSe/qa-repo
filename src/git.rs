use std::{
    ffi::OsStr,
    fmt, io,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{
    Catalog,
    catalog::{SourceDocument, parse_catalog},
};

/// A catalog read from one resolved commit, not an accepted publication.
#[derive(Debug)]
pub struct GitCatalog {
    pub commit_id: String,
    pub catalog: Catalog,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GitReadErrorKind {
    GitNotFound,
    ProcessIo,
    InvalidRepository,
    InvalidRevision,
    InvalidManagedDirectory,
    UnsupportedEntry,
    InvalidUtf8,
    InvalidOutput,
    CommandFailed,
    PartialCloneUnsupported,
    InvalidConfiguration,
}

impl GitReadErrorKind {
    pub fn code(&self) -> &'static str {
        match self {
            Self::GitNotFound => "git_not_found",
            Self::ProcessIo => "git_process_io",
            Self::InvalidRepository => "invalid_repository",
            Self::InvalidRevision => "invalid_revision",
            Self::InvalidManagedDirectory => "invalid_managed_directory",
            Self::UnsupportedEntry => "unsupported_git_entry",
            Self::InvalidUtf8 => "git_invalid_utf8",
            Self::InvalidOutput => "git_invalid_output",
            Self::CommandFailed => "git_command_failed",
            Self::PartialCloneUnsupported => "git_partial_clone_unsupported",
            Self::InvalidConfiguration => "invalid_configuration",
        }
    }
}

#[derive(Debug)]
pub struct GitReadError {
    pub kind: GitReadErrorKind,
    pub message: String,
}

impl fmt::Display for GitReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GitReadError {}

fn error(kind: GitReadErrorKind, message: impl Into<String>) -> GitReadError {
    GitReadError {
        kind,
        message: message.into(),
    }
}

struct Git<'a> {
    executable: &'a OsStr,
    root: &'a Path,
}

impl Git<'_> {
    fn run(&self, args: &[&str], failure: GitReadErrorKind) -> Result<Vec<u8>, GitReadError> {
        let mut command = Command::new(self.executable);
        command
            .arg("-C")
            .arg(self.root)
            .args(args)
            .stdin(Stdio::null());
        // Caller environment must not redirect reads to another repository or
        // replace committed objects. Missing promisor objects must not fetch.
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_COMMON_DIR",
            "GIT_INDEX_FILE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_NAMESPACE",
        ] {
            command.env_remove(name);
        }
        command
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C");
        let output = command.output().map_err(|cause| {
            if cause.kind() == io::ErrorKind::NotFound {
                error(
                    GitReadErrorKind::GitNotFound,
                    "Git executable not found. Install Git and ensure it is available on PATH.",
                )
            } else {
                error(
                    GitReadErrorKind::ProcessIo,
                    format!("Cannot run Git: {cause}"),
                )
            }
        })?;
        if !output.status.success() || String::from_utf8_lossy(&output.stderr).contains("ambiguous")
        {
            return Err(error(
                failure,
                format!(
                    "Git {} failed: {}",
                    args[0],
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            ));
        }
        Ok(output.stdout)
    }

    fn entries(&self, tree: &str) -> Result<Vec<Entry>, GitReadError> {
        let bytes = self.run(
            &["ls-tree", "--full-tree", "-z", tree],
            GitReadErrorKind::CommandFailed,
        )?;
        let mut entries = Vec::new();
        for record in bytes
            .split(|byte| *byte == 0)
            .filter(|record| !record.is_empty())
        {
            let tab = record
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or_else(invalid_output)?;
            let header = std::str::from_utf8(&record[..tab]).map_err(|_| invalid_output())?;
            let fields: Vec<_> = header.split(' ').collect();
            if fields.len() != 3 || !is_oid(fields[2]) {
                return Err(invalid_output());
            }
            entries.push(Entry {
                mode: fields[0].into(),
                oid: fields[2].into(),
                name: record[tab + 1..].to_vec(),
            });
        }
        Ok(entries)
    }
}

struct Entry {
    mode: String,
    oid: String,
    name: Vec<u8>,
}

fn invalid_output() -> GitReadError {
    error(
        GitReadErrorKind::InvalidOutput,
        "Unexpected Git object output",
    )
}

fn is_oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Read a complete managed directory from a local commit without checkout.
/// Requires Git on PATH; supports working and bare repositories. No files,
/// index, or refs are changed. Semantic errors remain catalog diagnostics.
pub fn read_git_catalog(
    root: &Path,
    managed: &Path,
    revision: &str,
) -> Result<GitCatalog, GitReadError> {
    read_with_git(OsStr::new("git"), root, managed, revision)
}

fn read_with_git(
    executable: &OsStr,
    root: &Path,
    managed: &Path,
    revision: &str,
) -> Result<GitCatalog, GitReadError> {
    let components: Vec<_> = managed.components().collect();
    if components.is_empty()
        || components
            .iter()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(error(
            GitReadErrorKind::InvalidManagedDirectory,
            "Managed directory must be a nonempty repository-relative path without parent components",
        ));
    }
    let git = Git { executable, root };
    let commit_id = resolve_commit(&git, revision)?;
    read_managed_tree(&git, managed, commit_id)
}

/// Read repository configuration and cases from the same immutable commit.
/// An explicit managed path overrides valid configuration; absent configuration
/// defaults to cases/. Malformed/unsupported configuration is never ignored.
pub fn read_configured_git_catalog(
    root: &Path,
    managed_override: Option<&Path>,
    revision: &str,
) -> Result<GitCatalog, GitReadError> {
    read_configured_git_snapshot(root, managed_override, revision).map(|(catalog, _)| catalog)
}

pub(crate) fn read_configured_git_snapshot(
    root: &Path,
    managed_override: Option<&Path>,
    revision: &str,
) -> Result<(GitCatalog, PathBuf), GitReadError> {
    let git = Git {
        executable: OsStr::new("git"),
        root,
    };
    let commit_id = resolve_commit(&git, revision)?;
    let config = git
        .entries(&commit_id)?
        .into_iter()
        .find(|entry| entry.name == b"qar.toml");
    let configured = if let Some(entry) = config {
        if !matches!(entry.mode.as_str(), "100644" | "100755") {
            return Err(error(
                GitReadErrorKind::InvalidConfiguration,
                "qar.toml must be a regular Git blob",
            ));
        }
        let bytes = git.run(
            &["cat-file", "blob", &entry.oid],
            GitReadErrorKind::CommandFailed,
        )?;
        let source = std::str::from_utf8(&bytes).map_err(|_| {
            error(
                GitReadErrorKind::InvalidConfiguration,
                "qar.toml must be UTF-8",
            )
        })?;
        Some(crate::RepositoryConfig::parse(source).map_err(|cause| {
            error(
                GitReadErrorKind::InvalidConfiguration,
                format!("qar.toml: {cause}"),
            )
        })?)
    } else {
        None
    };
    let managed = managed_override.unwrap_or_else(|| {
        configured
            .as_ref()
            .map_or(Path::new("cases"), |config| config.managed_directory())
    });
    read_managed_tree(&git, managed, commit_id).map(|catalog| (catalog, managed.to_owned()))
}

/// Physical local repository identity; linked worktrees share their common dir.
/// Does not attempt to equate separate clones or interpret remote URLs.
pub(crate) fn local_repository(start: &Path, branch: &str) -> Result<PathBuf, GitReadError> {
    let root = git_worktree_root(start)?;
    let git = Git {
        executable: OsStr::new("git"),
        root: &root,
    };
    git.run(
        &["check-ref-format", &format!("refs/heads/{branch}")],
        GitReadErrorKind::InvalidRevision,
    )?;
    let output = git.run(
        &["rev-parse", "--git-common-dir"],
        GitReadErrorKind::InvalidRepository,
    )?;
    let text = std::str::from_utf8(&output).map_err(|_| invalid_output())?;
    let path = root.join(text.trim_end_matches(['\r', '\n']));
    path.canonicalize().map_err(|_| {
        error(
            GitReadErrorKind::InvalidRepository,
            "Cannot resolve the local Git common directory",
        )
    })
}

pub(crate) fn local_branch_commit(root: &Path, branch: &str) -> Result<String, GitReadError> {
    resolve_commit(
        &Git {
            executable: OsStr::new("git"),
            root,
        },
        &format!("refs/heads/{branch}"),
    )
}

/// Resolve a working checkout root using Git's own worktree discovery.
pub fn git_worktree_root(start: &Path) -> Result<PathBuf, GitReadError> {
    let git = Git {
        executable: OsStr::new("git"),
        root: start,
    };
    let output = git.run(
        &["rev-parse", "--show-toplevel"],
        GitReadErrorKind::InvalidRepository,
    )?;
    let text = std::str::from_utf8(&output).map_err(|_| invalid_output())?;
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    Ok(PathBuf::from(text))
}

fn check_local_objects(git: &Git<'_>) -> Result<(), GitReadError> {
    git.run(
        &["rev-parse", "--git-dir"],
        GitReadErrorKind::InvalidRepository,
    )?;
    // Older Git versions do not honor GIT_NO_LAZY_FETCH. Reject partial clones
    // before accessing objects so local reads cannot unexpectedly use a remote.
    let config = git.run(
        &["config", "--local", "--list", "-z"],
        GitReadErrorKind::CommandFailed,
    )?;
    if config.split(|byte| *byte == 0).any(|record| {
        let key = record
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        let key = String::from_utf8_lossy(key).to_ascii_lowercase();
        key == "extensions.partialclone"
            || (key.starts_with("remote.") && key.ends_with(".promisor"))
    }) {
        return Err(error(
            GitReadErrorKind::PartialCloneUnsupported,
            "Partial/promisor clones are not supported for local reads; use a complete local repository",
        ));
    }
    Ok(())
}

fn resolve_commit(git: &Git<'_>, revision: &str) -> Result<String, GitReadError> {
    if revision.is_empty() || revision.starts_with('-') || revision.contains(['\0', '\n', '\r']) {
        return Err(error(
            GitReadErrorKind::InvalidRevision,
            "Expected a nonempty Git revision, not an option",
        ));
    }
    check_local_objects(git)?;
    let resolved = git.run(
        &["rev-parse", "--verify", &format!("{revision}^{{commit}}")],
        GitReadErrorKind::InvalidRevision,
    )?;
    let commit_id = std::str::from_utf8(&resolved)
        .map_err(|_| invalid_output())?
        .trim()
        .to_owned();
    if !is_oid(&commit_id) {
        return Err(invalid_output());
    }
    Ok(commit_id)
}

fn read_managed_tree(
    git: &Git<'_>,
    managed: &Path,
    commit_id: String,
) -> Result<GitCatalog, GitReadError> {
    let components: Vec<_> = managed.components().collect();
    if components.is_empty()
        || components
            .iter()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(error(
            GitReadErrorKind::InvalidManagedDirectory,
            "Managed directory must be a nonempty repository-relative path without parent components",
        ));
    }
    let mut tree = commit_id.clone();
    for component in components {
        let name = component.as_os_str().to_str().ok_or_else(|| {
            error(
                GitReadErrorKind::InvalidManagedDirectory,
                "Git managed paths must be valid UTF-8",
            )
        })?;
        let entry = git
            .entries(&tree)?
            .into_iter()
            .find(|entry| entry.name == name.as_bytes())
            .ok_or_else(|| {
                error(
                    GitReadErrorKind::InvalidManagedDirectory,
                    format!(
                        "Managed directory does not exist in commit {commit_id}: {}",
                        managed.display()
                    ),
                )
            })?;
        if entry.mode != "040000" {
            return Err(error(
                GitReadErrorKind::InvalidManagedDirectory,
                "Managed path components must be Git trees, not files, links, or submodules",
            ));
        }
        tree = entry.oid;
    }
    let mut pending = vec![(PathBuf::new(), tree)];
    let mut sources = Vec::new();
    while let Some((directory, tree)) = pending.pop() {
        for entry in git.entries(&tree)? {
            let name = std::str::from_utf8(&entry.name).map_err(|_| {
                error(
                    GitReadErrorKind::InvalidUtf8,
                    "Paths inside the Git managed directory must be valid UTF-8",
                )
            })?;
            // Keep Git's slash-separated paths unambiguous on both Windows and Unix.
            if name.is_empty() || name.contains(['\\', '/', ':']) || matches!(name, "." | "..") {
                return Err(error(
                    GitReadErrorKind::UnsupportedEntry,
                    "Unsupported path component in Git managed directory",
                ));
            }
            let path = directory.join(name);
            match entry.mode.as_str() {
                "040000" => pending.push((path, entry.oid)),
                "100644" | "100755" => {
                    if path.extension().is_some_and(|extension| extension == "md") {
                        let bytes = git.run(
                            &["cat-file", "blob", &entry.oid],
                            GitReadErrorKind::CommandFailed,
                        )?;
                        let source = String::from_utf8(bytes).map_err(|_| {
                            error(
                                GitReadErrorKind::InvalidUtf8,
                                format!("Markdown source is not UTF-8: {}", path.display()),
                            )
                        })?;
                        sources.push(SourceDocument { path, source });
                    }
                }
                _ => {
                    return Err(error(
                        GitReadErrorKind::UnsupportedEntry,
                        format!(
                            "Links, submodules, and special entries are not permitted: {}",
                            path.display()
                        ),
                    ));
                }
            }
        }
    }
    Ok(GitCatalog {
        commit_id,
        catalog: parse_catalog(sources),
    })
}

/// Resolve a local source once, retaining only directly selected branch provenance.
pub(crate) fn resolve_local_source(
    root: &Path,
    revision: &str,
) -> Result<(String, Option<String>), GitReadError> {
    let git = Git {
        executable: OsStr::new("git"),
        root,
    };
    if revision.is_empty() || revision.starts_with('-') || revision.contains(['\0', '\n', '\r']) {
        return Err(error(
            GitReadErrorKind::InvalidRevision,
            "Expected a nonempty Git revision, not an option",
        ));
    }
    check_local_objects(&git)?;
    let symbolic = git.run(
        &["rev-parse", "--symbolic-full-name", revision],
        GitReadErrorKind::InvalidRevision,
    )?;
    let name = std::str::from_utf8(&symbolic)
        .map_err(|_| invalid_output())?
        .trim();
    let branch = name
        .strip_prefix("refs/heads/")
        .filter(|name| crate::config::valid_branch(name))
        .map(str::to_owned);
    // No mutable-ref operations follow pinning: branch movement cannot invalidate this source.
    let commit = resolve_commit(&git, revision)?;
    Ok((commit, branch))
}

pub(crate) fn changed_source_paths(
    root: &Path,
    paths: &[&str],
) -> Result<Vec<String>, GitReadError> {
    let git = Git {
        executable: OsStr::new("git"),
        root,
    };
    let mut args = vec![
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=all",
        "--",
    ];
    args.extend_from_slice(paths);
    let bytes = git.run(&args, GitReadErrorKind::CommandFailed)?;
    Ok(bytes
        .split(|b| *b == 0)
        .filter(|record| !record.is_empty())
        .map(|record| String::from_utf8_lossy(record).into_owned())
        .collect())
}

/// Exact configured URL association; no rewrites, fetches or credential access.
pub fn checkout_has_remote(root: &Path, expected: &str) -> Result<bool, GitReadError> {
    let root = git_worktree_root(root)?;
    let git = Git {
        executable: OsStr::new("git"),
        root: &root,
    };
    let bytes = git.run(
        &["config", "--local", "--list", "-z"],
        GitReadErrorKind::CommandFailed,
    )?;
    Ok(bytes.split(|b| *b == 0).any(|record| {
        let Some(split) = record.iter().position(|b| *b == b'\n') else {
            return false;
        };
        let key = String::from_utf8_lossy(&record[..split]).to_ascii_lowercase();
        key.starts_with("remote.")
            && key.ends_with(".url")
            && &record[split + 1..] == expected.as_bytes()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_association_uses_any_exact_configured_url() {
        let root = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .arg("-C")
                    .arg(root.path())
                    .args(args)
                    .output()
                    .unwrap()
                    .status
                    .success()
            )
        };
        run(&["init"]);
        run(&[
            "remote",
            "add",
            "origin",
            "https://example.invalid/fork.git",
        ]);
        run(&[
            "remote",
            "add",
            "upstream",
            "https://example.invalid/team.git",
        ]);
        assert!(checkout_has_remote(root.path(), "https://example.invalid/team.git").unwrap());
        assert!(!checkout_has_remote(root.path(), "https://example.invalid/Team.git").unwrap());
        assert!(!checkout_has_remote(root.path(), "https://example.invalid/team").unwrap());
    }

    #[test]
    fn missing_executable_has_a_specific_error() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("missing-git-executable");
        let result = read_with_git(missing.as_os_str(), root.path(), Path::new("cases"), "HEAD");
        assert_eq!(result.unwrap_err().kind, GitReadErrorKind::GitNotFound);
    }
}
