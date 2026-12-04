//! User-level, self-declared identity. No credentials or repository permissions.
use crate::portable::{Error, error};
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
    ServiceAuthenticated,
    Imported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attribution {
    pub writer: UserIdentity,
    pub updated_at: String,
    pub source: AttributionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<uuid::Uuid>,
}
impl Attribution {
    pub fn new(writer: UserIdentity) -> Result<Self, Error> {
        writer.validate()?;
        Ok(Self {
            writer,
            updated_at: crate::portable::now(),
            source: AttributionSource::SelfDeclared,
            actor_id: None,
        })
    }
    pub(crate) fn requires_v5(&self) -> bool {
        self.source != AttributionSource::SelfDeclared || self.actor_id.is_some()
    }

    pub fn validate(&self) -> Result<(), Error> {
        if (self.source == AttributionSource::ServiceAuthenticated && self.actor_id.is_none())
            || (self.source == AttributionSource::SelfDeclared && self.actor_id.is_some())
        {
            return Err(error("invalid_attribution", "Actor ID/source disagree"));
        }
        self.writer.validate()?;
        crate::portable::timestamp(&self.updated_at)
    }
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
    let _guard = crate::directory::lock(&root.join(".qar-config.lock"))?;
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
    crate::directory::atomic_file(root, name, text.as_bytes())?;
    Ok(user)
}

pub fn for_write() -> Result<Attribution, Error> {
    for_write_from(None)
}

pub(crate) fn for_write_from(path: Option<&Path>) -> Result<Attribution, Error> {
    let identity = match path {
        Some(path) => read_from(path)?,
        None => read()?,
    };
    let identity = identity.ok_or_else(|| {
        error(
            "identity_not_configured",
            "Configure identity with qar config identity --from-git or --name NAME --email EMAIL",
        )
    })?;
    Attribution::new(identity)
}
