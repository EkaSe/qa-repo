//! Bounded remote acquisition for shared creation and allocation seeding.
//! Credentials belong to the service account's Git helper / OpenSSH agent.
mod command;

use crate::catalog::{SourceDocument, parse_catalog};
use command::{Git, directory_bytes};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}
fn failure(code: &'static str, message: &str) -> Error {
    Error {
        code,
        message: message.into(),
    }
}

#[derive(Debug, Clone)]
pub struct Limits {
    pub timeout: Duration,
    pub max_blob_bytes: usize,
    pub max_source_bytes: usize,
    pub max_documents: usize,
    pub max_tree_entries: usize,
    /// Sampled on-disk growth, not a hard network-transfer ceiling.
    pub max_cache_growth_bytes: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(120),
            max_blob_bytes: 10 * 1024 * 1024,
            max_source_bytes: 100 * 1024 * 1024,
            max_documents: 10_000,
            max_tree_entries: 100_000,
            max_cache_growth_bytes: 256 * 1024 * 1024,
        }
    }
}

pub struct RemoteSource {
    url: String,
    branch: String,
}
impl RemoteSource {
    pub fn new(url: &str, default_branch: &str) -> Result<Self, Error> {
        validate_url(url)?;
        if !crate::config::valid_branch(default_branch) {
            return Err(failure(
                "invalid_branch",
                "Expected a relative published branch name",
            ));
        }
        Ok(Self {
            url: url.into(),
            branch: default_branch.into(),
        })
    }

    /// Always acquires an observed source. Cache identity is not project identity.
    pub fn acquire(
        &self,
        cache: &Path,
        revision: Option<&str>,
        limits: &Limits,
    ) -> Result<RemoteCatalog, Error> {
        let started = Instant::now();
        let raw = self.acquire_catalog(cache, revision, limits)?;
        let commit = raw.source.commit_id.clone();
        let catalog = crate::AcceptedCatalog::from_published(raw.source).map_err(|error| {
            let mut message =
                format!("Commit {commit}: {error}; fix publish validation before creating a run");
            if let crate::AcceptedCatalogError::InvalidCatalog(diagnostics) = &error {
                for d in diagnostics {
                    message.push_str(&format!(
                        "\n{} bytes {}..{}: {:?}",
                        d.path.display(),
                        d.source_range.start,
                        d.source_range.end,
                        d.kind
                    ));
                }
            }
            failure("invalid_catalog", &message)
        })?;
        if started.elapsed() >= limits.timeout {
            return Err(failure(
                "acquisition_timeout",
                "Acquisition deadline exceeded during validation",
            ));
        }
        Ok(RemoteCatalog {
            catalog,
            managed_directory: raw.managed_directory,
            source_branch: raw.source_branch,
        })
    }

    pub fn acquire_allocation_seed(
        &self,
        cache: &Path,
        limits: &Limits,
    ) -> Result<AllocationSeed, Error> {
        let started = Instant::now();
        let mut raw = self.acquire_catalog(cache, None, limits)?;
        raw.source.catalog.validate(crate::ValidationMode::Draft);
        if !raw.source.catalog.diagnostics.is_empty() {
            let mut message = format!(
                "Commit {} fails draft validation; fix the remote catalog before allocation",
                raw.source.commit_id
            );
            for diagnostic in &raw.source.catalog.diagnostics {
                message.push_str(&format!(
                    "\n{} bytes {}..{}: {:?}",
                    diagnostic.path.display(),
                    diagnostic.source_range.start,
                    diagnostic.source_range.end,
                    diagnostic.kind
                ));
            }
            return Err(failure("invalid_catalog", &message));
        }
        if started.elapsed() >= limits.timeout {
            return Err(failure(
                "acquisition_timeout",
                "Acquisition deadline exceeded during validation",
            ));
        }
        Ok(AllocationSeed {
            commit_id: raw.source.commit_id,
            maximum_id: crate::allocation::catalog_floor(&raw.source.catalog),
        })
    }

    fn acquire_catalog(
        &self,
        cache: &Path,
        revision: Option<&str>,
        limits: &Limits,
    ) -> Result<RawCatalog, Error> {
        let selector = Selector::parse(revision, &self.branch)?;
        if limits.timeout.is_zero()
            || limits.max_blob_bytes == 0
            || limits.max_source_bytes == 0
            || limits.max_documents == 0
            || limits.max_tree_entries == 0
            || limits.max_cache_growth_bytes == 0
        {
            return Err(failure(
                "invalid_limits",
                "Acquisition budgets must be positive",
            ));
        }
        let deadline = Instant::now()
            .checked_add(limits.timeout)
            .ok_or_else(|| failure("invalid_limits", "Acquisition timeout is too large"))?;
        let cache = crate::directory::directory(cache, true).map_err(|_| {
            failure(
                "unsafe_cache",
                "Expected a safe service-owned cache directory",
            )
        })?;
        // Reject a checkout or unrelated directory before creating its lock file.
        if fs::read_dir(&cache)
            .map_err(|_| failure("cache_io", "Cannot inspect cache"))?
            .any(|entry| {
                entry.map_or(true, |entry| {
                    !["source.json", "repository.git", ".qar.lock"]
                        .iter()
                        .any(|name| entry.file_name() == *name)
                })
            })
        {
            return Err(failure(
                "cache_not_owned",
                "Use an empty dedicated cache directory, not a checkout",
            ));
        }
        let _held = crate::directory::lock(&cache.join(".qar.lock")).map_err(|_| {
            failure(
                "cache_busy",
                "Cache is unavailable or another acquisition is running; retry explicitly",
            )
        })?;
        let marker = cache.join("source.json");
        if marker.exists() {
            let metadata = crate::filesystem::inspect(&marker)
                .map_err(|_| failure("unsafe_cache", "Unsafe cache marker"))?;
            if !metadata.is_file() || metadata.len() > 64 * 1024 {
                return Err(failure(
                    "cache_mismatch",
                    "Invalid cache identity size/type",
                ));
            }
            let stored: serde_json::Value = serde_json::from_slice(
                &fs::read(&marker)
                    .map_err(|_| failure("cache_io", "Cannot read cache identity"))?,
            )
            .map_err(|_| failure("cache_mismatch", "Invalid cache identity"))?;
            if stored != serde_json::json!({"version":1,"url":self.url}) {
                return Err(failure(
                    "cache_mismatch",
                    "Cache belongs to another repository; choose a different directory",
                ));
            }
        } else {
            if fs::read_dir(&cache)
                .map_err(|_| failure("cache_io", "Cannot inspect cache"))?
                .any(|entry| entry.map_or(true, |entry| entry.file_name() != ".qar.lock"))
            {
                return Err(failure(
                    "cache_not_owned",
                    "Do not use a checkout or existing repository as the remote cache",
                ));
            }
            crate::directory::atomic_file(
                &cache,
                "source.json",
                &serde_json::to_vec(&serde_json::json!({"version":1,"url":self.url})).unwrap(),
            )
            .map_err(|_| failure("cache_io", "Cannot initialize cache identity"))?;
        }
        let initial_bytes = directory_bytes(&cache)?;
        let probe = Git {
            root: &cache,
            deadline,
            limits,
            initial_bytes,
        };
        probe.run(&["version"], 256, false).map_err(|error| if error.code == "git_failed" {
            failure("unsupported_git", "Remote acquisition requires Git with --no-lazy-fetch support; upgrade Git on the service PATH (Git 2.45+ recommended)")
        } else { error })?;
        let patterns = selector.patterns();
        let mut args = vec!["ls-remote", "--refs", "--", self.url.as_str()];
        args.extend(patterns.iter().map(String::as_str));
        let advertised = probe.run(&args, 4 * 1024 * 1024, true)?;
        let capabilities = String::from_utf8_lossy(&advertised.stderr);
        if !capabilities.lines().any(|line| {
            line.split_once("< fetch=")
                .is_some_and(|(_, values)| values.split_whitespace().any(|value| value == "filter"))
        }) {
            return Err(failure(
                "filtering_unsupported",
                "Remote must advertise protocol-v2 filtering; no unfiltered fetch was attempted",
            ));
        }
        let (oid, source_branch, tag) = selector.resolve(&advertised.stdout)?;
        let object_format = capabilities
            .lines()
            .find_map(|line| {
                line.split_once("< object-format=")
                    .map(|(_, value)| value.trim())
            })
            .unwrap_or("sha1");
        let hash_len = match object_format {
            "sha1" => 40,
            "sha256" => 64,
            _ => {
                return Err(failure(
                    "unsupported_object_format",
                    "Remote advertises an unsupported object format",
                ));
            }
        };
        if oid.len() != hash_len {
            return Err(failure(
                "invalid_revision",
                "Object ID does not match the remote repository's hash format",
            ));
        }
        let repository = cache.join("repository.git");
        let initial_repository_bytes = if repository.exists() {
            directory_bytes(&repository)?
        } else {
            0
        };
        if !repository.exists() {
            let format = format!("--object-format={object_format}");
            probe.run(
                &["init", "--bare", "--template=", &format, "repository.git"],
                4096,
                false,
            )?;
        }
        crate::directory::directory(&repository, false)
            .map_err(|_| failure("unsafe_cache", "Unsafe bare cache"))?;
        let git = Git {
            root: &repository,
            deadline,
            limits,
            initial_bytes: initial_repository_bytes,
        };
        for (key, value) in [
            ("remote.origin.url", self.url.as_str()),
            ("remote.origin.promisor", "true"),
            ("remote.origin.partialclonefilter", "blob:none"),
        ] {
            git.run(&["config", "--local", key, value], 256, false)?;
        }
        let bare = git.run(&["rev-parse", "--is-bare-repository"], 256, false)?;
        if bare.stdout != b"true\n" {
            return Err(failure(
                "unsafe_cache",
                "Acquisition requires its own bare repository",
            ));
        }
        if text(
            git.run(&["rev-parse", "--show-object-format"], 256, false)?
                .stdout,
        )? != object_format
        {
            return Err(failure(
                "cache_mismatch",
                "Cache object format differs from the remote; choose a fresh cache directory",
            ));
        }
        fetch(&git, &oid)?;
        let kind = git.run(&["cat-file", "-t", &oid], 256, false)?;
        let commit = if kind.stdout == b"commit\n" {
            oid
        } else if tag && kind.stdout == b"tag\n" {
            text(
                git.run(
                    &["rev-parse", "--verify", &format!("{oid}^{{commit}}")],
                    256,
                    false,
                )?
                .stdout,
            )?
        } else {
            return Err(failure(
                "invalid_revision",
                "Selected object is not a commit or a named commit tag",
            ));
        };
        let mut reader = Reader {
            git,
            entries: 0,
            source_bytes: 0,
        };
        let root_entries = reader.tree(&commit, false)?;
        let configured =
            if let Some(entry) = root_entries.iter().find(|entry| entry.name == "qar.toml") {
                entry.regular()?;
                let source = reader.blob(&entry.oid)?;
                Some(crate::RepositoryConfig::parse(&source).map_err(|_| {
                    failure(
                        "invalid_configuration",
                        "Selected commit has invalid qar.toml; validate and fix its configuration",
                    )
                })?)
            } else {
                None
            };
        let managed = configured
            .as_ref()
            .map_or(Path::new("cases"), |config| config.managed_directory());
        let mut tree = commit.clone();
        for component in managed.components() {
            let name = component
                .as_os_str()
                .to_str()
                .ok_or_else(|| failure("invalid_configuration", "Managed path must be UTF-8"))?;
            let entries = reader.tree(&tree, false)?;
            let entry = entries
                .into_iter()
                .find(|entry| entry.name == name)
                .ok_or_else(|| {
                    failure(
                        "missing_managed_directory",
                        "Configured managed directory is absent from the selected commit",
                    )
                })?;
            if entry.mode != "040000" {
                return Err(failure(
                    "unsupported_entry",
                    "Managed path must consist of Git trees",
                ));
            }
            tree = entry.oid;
        }
        let mut pending = vec![(PathBuf::new(), tree)];
        let mut sources = Vec::new();
        while let Some((directory, tree)) = pending.pop() {
            for entry in reader.tree(&tree, true)? {
                let path = directory.join(&entry.name);
                match entry.mode.as_str() {
                    "040000" => pending.push((path, entry.oid)),
                    "100644" | "100755" => {
                        if path.extension().is_some_and(|extension| extension == "md") {
                            if sources.len() >= limits.max_documents {
                                return Err(failure(
                                    "document_limit",
                                    "Managed catalog exceeds the document budget",
                                ));
                            }
                            sources.push(SourceDocument {
                                path,
                                source: reader.blob(&entry.oid)?,
                            });
                        }
                    }
                    _ => {
                        return Err(failure(
                            "unsupported_entry",
                            "Managed directory contains a link, submodule or special entry",
                        ));
                    }
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(failure(
                "acquisition_timeout",
                "Acquisition deadline exceeded during validation",
            ));
        }
        Ok(RawCatalog {
            source: crate::GitCatalog {
                commit_id: commit,
                catalog: parse_catalog(sources),
            },
            managed_directory: managed.to_string_lossy().replace('\\', "/"),
            source_branch,
        })
    }
}

pub struct AllocationSeed {
    pub commit_id: String,
    pub maximum_id: String,
}
struct RawCatalog {
    source: crate::GitCatalog,
    managed_directory: String,
    source_branch: Option<String>,
}

#[derive(Debug)]
pub struct RemoteCatalog {
    pub catalog: crate::AcceptedCatalog,
    pub managed_directory: String,
    pub source_branch: Option<String>,
}

fn validate_url(value: &str) -> Result<(), Error> {
    let invalid = || {
        failure(
            "invalid_remote",
            "Use an HTTPS or OpenSSH repository URL without passwords, tokens, query strings or fragments",
        )
    };
    if value.is_empty()
        || value.len() > 8192
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(invalid());
    }
    if value.starts_with("https://") || value.starts_with("ssh://") {
        let url = reqwest::Url::parse(value).map_err(|_| invalid())?;
        if url.host_str().is_none()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || (url.scheme() == "https" && !url.username().is_empty())
            || url.path().is_empty()
            || url.path() == "/"
        {
            return Err(invalid());
        }
    } else if let Some((host, path)) = value.split_once(':') {
        if !host.contains('@')
            || host.starts_with('-')
            || host.contains(['/', '\\'])
            || path.is_empty()
            || host.split('@').count() != 2
            || host.split('@').any(|part| part.is_empty())
            || host.split('@').any(|part| {
                part.starts_with('-')
                    || !part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
            })
            || path.contains(['?', '#'])
        {
            return Err(invalid());
        }
    } else {
        return Err(invalid());
    }
    Ok(())
}

enum Selector {
    Object(String),
    Refs(Vec<String>),
}
impl Selector {
    fn parse(revision: Option<&str>, branch: &str) -> Result<Self, Error> {
        let Some(revision) = revision else {
            return Ok(Self::Refs(vec![format!("refs/heads/{branch}")]));
        };
        if matches!(revision.len(), 40 | 64)
            && revision.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Ok(Self::Object(revision.to_ascii_lowercase()));
        }
        let refs = if let Some(name) = revision
            .strip_prefix("refs/heads/")
            .or_else(|| revision.strip_prefix("refs/tags/"))
        {
            if !crate::config::valid_branch(name) {
                return Err(failure("invalid_revision", "Invalid named branch/tag"));
            }
            vec![revision.into()]
        } else if crate::config::valid_branch(revision)
            && revision != "HEAD"
            && !revision.starts_with("refs/")
        {
            vec![
                format!("refs/heads/{revision}"),
                format!("refs/tags/{revision}"),
            ]
        } else {
            return Err(failure(
                "invalid_revision",
                "Use a full commit ID or unambiguous named branch/tag; resolve local expressions to a full ID first",
            ));
        };
        Ok(Self::Refs(refs))
    }
    fn patterns(&self) -> Vec<String> {
        match self {
            Self::Object(_) => vec!["refs/qar/capability-probe".into()],
            Self::Refs(refs) => refs.clone(),
        }
    }
    fn resolve(&self, advertised: &[u8]) -> Result<(String, Option<String>, bool), Error> {
        if let Self::Object(oid) = self {
            return Ok((oid.clone(), None, false));
        }
        let Self::Refs(refs) = self else {
            unreachable!()
        };
        let mut matches = Vec::new();
        for line in std::str::from_utf8(advertised)
            .map_err(|_| failure("invalid_output", "Invalid remote ref advertisement"))?
            .lines()
        {
            let Some((oid, name)) = line.split_once('\t') else {
                continue;
            };
            if refs.iter().any(|reference| reference == name)
                && matches!(oid.len(), 40 | 64)
                && oid.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                matches.push((oid.to_owned(), name.to_owned()));
            }
        }
        if matches.len() != 1 {
            return Err(failure(
                "invalid_revision",
                "Selected branch/tag is missing or ambiguous; use its full ref name",
            ));
        }
        let (oid, name) = matches.pop().unwrap();
        Ok((
            oid,
            name.strip_prefix("refs/heads/").map(str::to_owned),
            name.starts_with("refs/tags/"),
        ))
    }
}

fn text(bytes: Vec<u8>) -> Result<String, Error> {
    String::from_utf8(bytes)
        .map(|s| s.trim().to_owned())
        .map_err(|_| failure("invalid_output", "Git output is not UTF-8"))
}
fn fetch(git: &Git<'_>, oid: &str) -> Result<(), Error> {
    let output = git.run(
        &[
            "fetch",
            "--filter=blob:none",
            "--depth=1",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
            "origin",
            oid,
        ],
        4096,
        false,
    )?;
    if String::from_utf8_lossy(&output.stderr).contains("filtering not recognized") {
        return Err(failure(
            "filtering_unsupported",
            "Remote ignored filtering; acquisition rejected",
        ));
    }
    Ok(())
}

struct Entry {
    mode: String,
    oid: String,
    name: String,
}
impl Entry {
    fn regular(&self) -> Result<(), Error> {
        if matches!(self.mode.as_str(), "100644" | "100755") {
            Ok(())
        } else {
            Err(failure(
                "unsupported_entry",
                "Configuration must be a regular Git blob",
            ))
        }
    }
}
struct Reader<'a> {
    git: Git<'a>,
    entries: usize,
    source_bytes: usize,
}
impl Reader<'_> {
    fn tree(&mut self, oid: &str, managed: bool) -> Result<Vec<Entry>, Error> {
        let bytes = self
            .git
            .run(&["ls-tree", "-z", oid], 8 * 1024 * 1024, false)?
            .stdout;
        let mut entries = Vec::new();
        for record in bytes
            .split(|byte| *byte == 0)
            .filter(|record| !record.is_empty())
        {
            self.entries += 1;
            if self.entries > self.git.limits.max_tree_entries {
                return Err(failure(
                    "tree_limit",
                    "Inspected tree-entry budget exceeded",
                ));
            }
            let tab = record
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or_else(|| failure("invalid_output", "Invalid Git tree output"))?;
            let (header, name) = (&record[..tab], &record[tab + 1..]);
            let fields: Vec<_> = std::str::from_utf8(header)
                .map_err(|_| failure("invalid_output", "Invalid Git tree header"))?
                .split(' ')
                .collect();
            let name = match std::str::from_utf8(name) {
                Ok(name) => name,
                Err(_) if !managed => continue,
                Err(_) => return Err(failure("invalid_path", "Managed Git paths must be UTF-8")),
            };
            if fields.len() != 3
                || !matches!(fields[2].len(), 40 | 64)
                || !fields[2].bytes().all(|b| b.is_ascii_hexdigit())
                || (managed
                    && (name.is_empty()
                        || name.contains(['\\', '/', ':'])
                        || name.chars().any(char::is_control)
                        || matches!(name, "." | "..")))
            {
                return Err(failure("invalid_path", "Unsupported Git tree entry/path"));
            }
            entries.push(Entry {
                mode: fields[0].into(),
                oid: fields[2].into(),
                name: name.into(),
            });
        }
        Ok(entries)
    }
    fn blob(&mut self, oid: &str) -> Result<String, Error> {
        let size = match self.git.run(&["cat-file", "-s", oid], 256, false) {
            Ok(size) => size,
            Err(error) if error.code == "git_failed" => {
                fetch(&self.git, oid)?;
                self.git.run(&["cat-file", "-s", oid], 256, false)?
            }
            Err(error) => return Err(error),
        };
        let size: usize = text(size.stdout)?
            .parse()
            .map_err(|_| failure("invalid_output", "Invalid Git object size"))?;
        if size > self.git.limits.max_blob_bytes {
            return Err(failure(
                "blob_limit",
                "Requested source blob exceeds its byte budget",
            ));
        }
        self.source_bytes = self
            .source_bytes
            .checked_add(size)
            .ok_or_else(|| failure("source_limit", "Source byte budget exceeded"))?;
        if self.source_bytes > self.git.limits.max_source_bytes {
            return Err(failure("source_limit", "Source byte budget exceeded"));
        }
        String::from_utf8(
            self.git
                .run(
                    &["cat-file", "blob", oid],
                    self.git.limits.max_blob_bytes,
                    false,
                )?
                .stdout,
        )
        .map_err(|_| {
            failure(
                "invalid_source",
                "Markdown/configuration source must be UTF-8",
            )
        })
    }
}

#[cfg(test)]
mod tests;
