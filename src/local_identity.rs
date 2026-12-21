//! User-level, self-declared identity. No credentials or repository permissions.
use crate::error::{Error, error};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    #[default]
    Human,
    Automation,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserIdentity {
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub kind: ActorKind,
}
impl UserIdentity {
    pub fn validate(&self) -> Result<(), Error> {
        if [&self.name, &self.email]
            .iter()
            .any(|s| s.trim().is_empty() || s.chars().any(char::is_control))
        {
            return Err(error(
                "invalid_identity",
                "Identity name/email must be nonempty and contain no control characters",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributionSource {
    SelfDeclared,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attribution {
    pub writer: UserIdentity,
    pub updated_at: String,
    pub source: AttributionSource,
}
impl Attribution {
    pub fn new(writer: UserIdentity) -> Result<Self, Error> {
        writer.validate()?;
        Ok(Self {
            writer,
            updated_at: now(),
            source: AttributionSource::SelfDeclared,
        })
    }
    pub fn validate(&self) -> Result<(), Error> {
        self.writer.validate()?;
        let timestamp = chrono::DateTime::parse_from_rfc3339(&self.updated_at)
            .map_err(|_| error("invalid_attribution", "Timestamp must be RFC3339 UTC"))?;
        if timestamp.offset().local_minus_utc() != 0 {
            return Err(error("invalid_attribution", "Timestamp must use UTC"));
        }
        Ok(())
    }
}

pub(crate) fn now() -> String {
    chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u32,
    user: UserIdentity,
}

pub fn config_path() -> Result<PathBuf, Error> {
    let path = if let Some(path) = env::var_os("QAR_CONFIG_FILE") {
        PathBuf::from(path)
    } else if cfg!(windows) {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("qar/config.toml"))
            .ok_or_else(|| error("identity_configuration", "Set APPDATA or QAR_CONFIG_FILE"))?
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .map(|p| p.join("qar/config.toml"))
            .ok_or_else(|| {
                error(
                    "identity_configuration",
                    "Set HOME, XDG_CONFIG_HOME, or QAR_CONFIG_FILE",
                )
            })?
    };
    if !path.is_absolute() {
        return Err(error(
            "identity_configuration",
            "User configuration path must be absolute",
        ));
    }
    Ok(path)
}

pub fn read() -> Result<Option<UserIdentity>, Error> {
    let path = config_path()?;
    read_from(&path)
}

pub fn read_from(path: &Path) -> Result<Option<UserIdentity>, Error> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => {
            return Err(error(
                "identity_configuration",
                "Cannot read qar user configuration",
            ));
        }
    };
    let config: Config = toml::from_str(&text)
        .map_err(|_| error("identity_configuration", "Invalid qar user configuration"))?;
    if config.version != 1 {
        return Err(error(
            "identity_configuration",
            "Unsupported qar user configuration version",
        ));
    }
    config.user.validate()?;
    Ok(Some(config.user))
}

pub fn configure(
    name: Option<String>,
    email: Option<String>,
    kind: Option<ActorKind>,
    from_git: bool,
) -> Result<UserIdentity, Error> {
    let path = config_path()?;
    let root = path
        .parent()
        .ok_or_else(|| error("identity_configuration", "Missing config parent"))?;
    fs::create_dir_all(root).map_err(|_| {
        error(
            "identity_configuration",
            "Cannot create user configuration directory",
        )
    })?;
    let _guard = crate::storage_fs::lock(&root.join(".qar-config.lock"))?;
    let previous = read()?;
    let field = |explicit: Option<String>,
                 previous: Option<String>,
                 key: &str|
     -> Result<String, Error> {
        if let Some(value) = explicit.or(previous) {
            return Ok(value);
        }
        if from_git {
            let output = Command::new("git")
                .args(["config", "--get", key])
                .output()
                .map_err(|_| error("identity_configuration", "Cannot run Git to read identity"))?;
            if output.status.success() {
                return String::from_utf8(output.stdout)
                    .map(|s| s.trim_end_matches(['\r', '\n']).to_owned())
                    .map_err(|_| error("identity_configuration", "Git identity must be UTF-8"));
            }
        }
        Err(error(
            "identity_configuration",
            "Set both --name and --email, or use --from-git",
        ))
    };
    let user = UserIdentity {
        name: field(name, previous.as_ref().map(|u| u.name.clone()), "user.name")?,
        email: field(
            email,
            previous.as_ref().map(|u| u.email.clone()),
            "user.email",
        )?,
        kind: kind.or(previous.map(|u| u.kind)).unwrap_or_default(),
    };
    user.validate()?;
    let text = toml::to_string(&Config {
        version: 1,
        user: user.clone(),
    })
    .map_err(|_| error("identity_configuration", "Cannot serialize identity"))?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| error("identity_configuration", "Config filename must be UTF-8"))?;
    crate::storage_fs::atomic_file(root, name, text.as_bytes())?;
    Ok(user)
}

pub fn for_write() -> Result<Attribution, Error> {
    let identity = read()?.ok_or_else(|| {
        error(
            "identity_not_configured",
            "Configure identity with qar config identity --from-git or --name NAME --email EMAIL",
        )
    })?;
    Attribution::new(identity)
}
