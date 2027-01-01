use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{CatalogReadError, CatalogReadErrorKind, filesystem::inspect, git_worktree_root};

/// Versioned settings for the repository.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryConfig {
    version: u32,
    managed_directory: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archive_directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    allocation_mode: Option<AllocationMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    local: Option<LocalSettings>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LocalSettings {
    default_branch: Option<String>,
}

/// Portable repository default; explicit command options take precedence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationMode {
    Online,
    #[default]
    Offline,
}

impl RepositoryConfig {
    pub fn parse(source: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(source).map_err(|cause| {
            ConfigError::new(
                "invalid_configuration",
                format!("Invalid qar.toml: {cause}"),
            )
        })?;
        if config.version != 1 {
            return Err(ConfigError::new(
                "unsupported_configuration_version",
                format!(
                    "Unsupported qar.toml version {}; expected 1",
                    config.version
                ),
            ));
        }
        validate_managed(&config.managed_directory)?;
        if let Some(archive) = &config.archive_directory {
            validate_managed(archive).map_err(|cause| {
                ConfigError::new(
                    "invalid_archive_directory",
                    cause
                        .message
                        .replace("Managed directory", "Archive directory"),
                )
            })?;
            let managed = config.managed_directory.to_lowercase();
            let archive = archive.to_lowercase();
            let archive = Path::new(&archive);
            let managed = Path::new(&managed);
            if archive.starts_with(managed)
                || managed.starts_with(archive)
                || archive.starts_with(".qar")
            {
                return Err(ConfigError::new(
                    "invalid_archive_directory",
                    "Archive directory must be separate from the managed catalog and .qar storage",
                ));
            }
        }
        if let Some(branch) = config.default_branch()
            && !valid_branch(branch)
        {
            return Err(ConfigError::new(
                "invalid_default_branch",
                "local.default_branch must be a relative local branch name",
            ));
        }
        Ok(config)
    }

    fn new(path: &Path) -> Result<Self, ConfigError> {
        let path = path.to_str().ok_or_else(|| {
            ConfigError::new(
                "invalid_managed_directory",
                "Managed directory must be UTF-8",
            )
        })?;
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.to_owned()
        };
        validate_managed(&path)?;
        Ok(Self {
            version: 1,
            managed_directory: path.to_string(),
            archive_directory: None,
            allocation_mode: None,
            local: None,
        })
    }

    pub fn default_branch(&self) -> Option<&str> {
        self.local
            .as_ref()
            .and_then(|local| local.default_branch.as_deref())
    }

    pub fn managed_directory(&self) -> &Path {
        Path::new(&self.managed_directory)
    }
    pub fn archive_directory(&self) -> Option<&Path> {
        self.archive_directory.as_deref().map(Path::new)
    }
    pub fn version(&self) -> u32 {
        self.version
    }
    pub fn allocation_mode(&self) -> AllocationMode {
        self.allocation_mode.unwrap_or_default()
    }
}

fn validate_managed(path: &str) -> Result<(), ConfigError> {
    // Use portable spelling for tracked paths. In particular, Windows strips
    // trailing dots/spaces and recognizes device names even with extensions.
    if path.is_empty()
        || path
            .split('/')
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("qar.toml"))
        || path.split('/').any(|part| {
            let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            part.is_empty()
                || matches!(part, "." | "..")
                || part.eq_ignore_ascii_case(".git")
                || part.ends_with(['.', ' '])
                || part
                    .chars()
                    .any(|ch| ch.is_control() || "\\:<>\"|?*".contains(ch))
                || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || (stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        })
    {
        return Err(ConfigError::new(
            "invalid_managed_directory",
            "Managed directory must use safe relative slash-separated components, without parent traversal, .git, or Windows-reserved names",
        ));
    }
    Ok(())
}

#[derive(Debug)]
pub struct ConfigError {
    pub code: &'static str,
    pub path: Option<PathBuf>,
    pub message: String,
}

impl ConfigError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            path: None,
            message: message.into(),
        }
    }
    fn at(mut self, path: &Path) -> Self {
        self.path = Some(path.to_owned());
        self
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(path) = &self.path {
            write!(f, "{}: ", path.display())?;
        }
        f.write_str(&self.message)
    }
}
impl std::error::Error for ConfigError {}

fn io_error(path: &Path, cause: io::Error) -> ConfigError {
    ConfigError::new("io_error", cause.to_string()).at(path)
}

fn inspect_error(cause: CatalogReadError) -> ConfigError {
    let code = match cause.kind {
        CatalogReadErrorKind::LinkOrReparsePoint => "link_or_reparse_point",
        _ => "io_error",
    };
    ConfigError::new(code, cause.to_string()).at(&cause.path)
}

/// Find the nearest Git worktree marker without invoking Git. Validation of
/// ordinary directories remains usable when Git is not installed. The marker
/// is only a discovery boundary; init uses Git itself to verify its checkout.
pub fn find_repository_root(start: &Path) -> Result<Option<PathBuf>, ConfigError> {
    let start = fs::canonicalize(start).map_err(|cause| io_error(start, cause))?;
    for directory in start.ancestors() {
        let marker = directory.join(".git");
        match fs::symlink_metadata(&marker) {
            Ok(_) => return Ok(Some(directory.to_owned())),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => (),
            Err(cause) => return Err(io_error(&marker, cause)),
        }
    }
    Ok(None)
}

/// Read only the root configuration. Existing files are never rewritten, even
/// when they contain unknown fields, unsupported versions, or malformed TOML.
pub fn read_repository_config(root: &Path) -> Result<Option<RepositoryConfig>, ConfigError> {
    let path = root.join("qar.toml");
    match fs::symlink_metadata(&path) {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(cause) => return Err(io_error(&path, cause)),
        Ok(_) => (),
    }
    let metadata = inspect(&path).map_err(inspect_error)?;
    if !metadata.is_file() {
        return Err(
            ConfigError::new("invalid_configuration", "qar.toml must be a regular file").at(&path),
        );
    }
    let source = fs::read_to_string(&path).map_err(|cause| io_error(&path, cause))?;
    RepositoryConfig::parse(&source)
        .map(Some)
        .map_err(|cause| cause.at(&path))
}

#[derive(Debug)]
pub struct InitResult {
    pub root: PathBuf,
    pub config: RepositoryConfig,
    pub created: bool,
}

/// Configure an existing Git checkout offline. Only missing managed directories
/// and root qar.toml are created. Does not commit, allocate IDs, or connect.
/// Catalog validation is a separate read after configuration creation.
pub fn init_repository(
    start: &Path,
    managed_override: Option<&Path>,
) -> Result<InitResult, ConfigError> {
    let root = git_worktree_root(start)
        .map_err(|cause| ConfigError::new(cause.kind.code(), cause.to_string()))?;
    let existing = read_repository_config(&root)?;
    let existed = existing.is_some();
    let config = match existing {
        Some(config) => {
            check_override(&config, managed_override)?;
            config
        }
        None => RepositoryConfig::new(managed_override.unwrap_or(Path::new("cases")))?,
    };
    ensure_directory(&root, config.managed_directory())?;
    if existed {
        return Ok(InitResult {
            root,
            config,
            created: false,
        });
    }
    let path = root.join("qar.toml");
    // create_new prevents repeat/concurrent initialization from truncating an
    // existing file. Readers racing this short initial write may need to retry.
    let created = match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => {
            let text = toml::to_string(&config)
                .map_err(|cause| ConfigError::new("invalid_configuration", cause.to_string()))?;
            file.write_all(text.as_bytes())
                .map_err(|cause| io_error(&path, cause))?;
            true
        }
        Err(cause) if cause.kind() == io::ErrorKind::AlreadyExists => {
            let config = read_repository_config(&root)?.ok_or_else(|| {
                ConfigError::new("io_error", "qar.toml disappeared during initialization")
            })?;
            check_override(&config, managed_override)?;
            return Ok(InitResult {
                root,
                config,
                created: false,
            });
        }
        Err(cause) => return Err(io_error(&path, cause)),
    };
    Ok(InitResult {
        root,
        config,
        created,
    })
}

fn check_override(config: &RepositoryConfig, requested: Option<&Path>) -> Result<(), ConfigError> {
    if let Some(requested) = requested {
        let requested = RepositoryConfig::new(requested)?;
        if requested.managed_directory() != config.managed_directory() {
            return Err(ConfigError::new(
                "configuration_conflict",
                "Existing qar.toml uses a different managed directory; edit it explicitly instead of reinitializing",
            ));
        }
    }
    Ok(())
}

fn ensure_directory(root: &Path, managed: &Path) -> Result<(), ConfigError> {
    let mut path = root.to_owned();
    for component in managed.components() {
        path.push(component);
        match inspect(&path) {
            Ok(metadata) if metadata.is_dir() => continue,
            Ok(_) => {
                return Err(ConfigError::new(
                    "not_directory",
                    "Managed path component is not a directory",
                )
                .at(&path));
            }
            Err(CatalogReadError {
                kind: CatalogReadErrorKind::Io(cause),
                ..
            }) if cause.kind() == io::ErrorKind::NotFound => {
                match fs::create_dir(&path) {
                    Ok(()) => (),
                    Err(cause) if cause.kind() == io::ErrorKind::AlreadyExists => (),
                    Err(cause) => return Err(io_error(&path, cause)),
                }
                if !inspect(&path).map_err(inspect_error)?.is_dir() {
                    return Err(
                        ConfigError::new("not_directory", "Expected a managed directory").at(&path),
                    );
                }
            }
            Err(cause) => return Err(inspect_error(cause)),
        }
    }
    Ok(())
}

/// Portable subset of Git local branch names, without refs/heads/ prefix.
pub(crate) fn valid_branch(branch: &str) -> bool {
    !branch.is_empty()
        && !branch.starts_with(['-', '/'])
        && !branch.starts_with("refs/")
        && !branch.ends_with(['/', '.'])
        && !branch.contains("..")
        && !branch.contains("@{")
        && branch != "@"
        && !branch
            .chars()
            .any(|c| c.is_control() || " ~^:?*[\\".contains(c))
        && branch
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}
