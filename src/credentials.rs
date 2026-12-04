//! User-private project credentials. No token is formatted into diagnostics.
use crate::portable::{Error, error};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    version: u32,
    tokens: BTreeMap<String, String>,
}
fn failure() -> Error {
    error(
        "credential_configuration",
        "Cannot read or write qar credentials; check the private user configuration",
    )
}
fn location() -> Result<PathBuf, Error> {
    Ok(crate::local_identity::config_path()?.with_file_name("credentials.json"))
}
fn key(service: &str, project: Uuid) -> Result<String, Error> {
    let url = reqwest::Url::parse(service).map_err(|_| failure())?;
    if url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
        || !url
            .host_str()
            .and_then(|host| {
                host.trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .ok()
            })
            .is_some_and(|ip| ip.is_loopback())
    {
        return Err(error(
            "invalid_service",
            "Credentials require a numeric loopback HTTP origin",
        ));
    }
    Ok(format!("{url}{project}"))
}
fn load(path: &Path) -> Result<Credentials, Error> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Credentials {
                version: 1,
                tokens: BTreeMap::new(),
            });
        }
        Err(_) => return Err(failure()),
        Ok(_) => {}
    }
    let metadata = crate::filesystem::inspect(path).map_err(|_| failure())?;
    if !metadata.is_file() || metadata.len() > 64 * 1024 {
        return Err(failure());
    }
    let value: Credentials =
        serde_json::from_slice(&fs::read(path).map_err(|_| failure())?).map_err(|_| failure())?;
    if value.version != 1
        || value
            .tokens
            .values()
            .any(|token| !crate::service::auth::valid_token(token))
    {
        return Err(failure());
    }
    Ok(value)
}
pub fn for_request(service: &str, project: Option<Uuid>) -> Result<Option<String>, Error> {
    match std::env::var("QAR_TOKEN") {
        Ok(token) => {
            if !crate::service::auth::valid_token(&token) {
                return Err(error(
                    "invalid_token",
                    "QAR_TOKEN has an invalid token format",
                ));
            }
            return Ok(Some(token));
        }
        Err(std::env::VarError::NotPresent) => {}
        Err(_) => return Err(failure()),
    }
    let Some(project) = project else {
        return Ok(None);
    };
    let key = key(service, project)?;
    Ok(load(&location()?)?.tokens.remove(&key))
}
/// Native Unix mode is set before any secret bytes are written. Windows inherits
/// the destination directory ACL; use the private user profile, never a shared directory.
pub fn write_secret(path: &Path, bytes: &[u8], replace: bool) -> Result<(), Error> {
    if !path.is_absolute() {
        return Err(error(
            "credential_location",
            "Credential path must be absolute and outside Git checkouts",
        ));
    }
    let parent = path.parent().ok_or_else(failure)?;
    let parent = crate::directory::directory(parent, true).map_err(|_| failure())?;
    if std::process::Command::new("git")
        .arg("-C")
        .arg(&parent)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"true"))
    {
        return Err(error(
            "credential_location",
            "Store credentials outside Git checkouts",
        ));
    }
    if path.exists() {
        crate::filesystem::inspect(path).map_err(|_| failure())?;
        if !replace {
            return Err(error(
                "credential_exists",
                "Credential destination already exists",
            ));
        }
    }
    let temporary = if replace {
        parent.join(format!(".qar-secret-{}", Uuid::new_v4()))
    } else {
        path.to_owned()
    };
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).map_err(|_| failure())?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if replace {
            fs::rename(&temporary, path)?;
        }
        Ok::<(), std::io::Error>(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|_| failure())
}
pub fn configure(service: &str, project: Uuid, input: &Path) -> Result<(), Error> {
    let metadata = crate::filesystem::inspect(input).map_err(|_| failure())?;
    if !metadata.is_file() || metadata.len() > 1024 {
        return Err(failure());
    }
    let token = fs::read_to_string(input).map_err(|_| failure())?;
    let token = token.trim();
    if !crate::service::auth::valid_token(token) {
        return Err(error(
            "invalid_token",
            "Credential file has an invalid token format",
        ));
    }
    let path = location()?;
    let parent = crate::directory::directory(path.parent().ok_or_else(failure)?, true)
        .map_err(|_| failure())?;
    let _guard = crate::directory::lock(&parent.join(".qar-credentials.lock"))?;
    let mut value = load(&path)?;
    value.tokens.insert(key(service, project)?, token.into());
    let bytes = serde_json::to_vec_pretty(&value).map_err(|_| failure())?;
    if bytes.len() > 64 * 1024 {
        return Err(error(
            "credential_capacity",
            "Credential store exceeds 64 KiB; remove unused credentials before adding another",
        ));
    }
    write_secret(&path, &bytes, true)
}

pub fn remove(service: &str, project: Uuid) -> Result<(), Error> {
    let path = location()?;
    let parent = crate::directory::directory(path.parent().ok_or_else(failure)?, true)
        .map_err(|_| failure())?;
    let _guard = crate::directory::lock(&parent.join(".qar-credentials.lock"))?;
    let mut value = load(&path)?;
    value.tokens.remove(&key(service, project)?);
    write_secret(
        &path,
        &serde_json::to_vec_pretty(&value).map_err(|_| failure())?,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_keys_are_bound_to_origin_and_project() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        assert_ne!(
            key("http://127.0.0.1:8080/", a).unwrap(),
            key("http://127.0.0.1:8081/", a).unwrap()
        );
        assert_ne!(
            key("http://127.0.0.1:8080/", a).unwrap(),
            key("http://127.0.0.1:8080/", b).unwrap()
        );
        for origin in [
            "https://example.invalid/",
            "http://user:secret@127.0.0.1/",
            "http://127.0.0.1/path",
        ] {
            let error = key(origin, a).unwrap_err();
            assert!(!error.to_string().contains("secret"));
        }
    }
    #[test]
    fn private_file_creation_never_replaces_existing_content() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("secret");
        write_secret(&path, b"first", false).unwrap();
        assert!(write_secret(&path, b"second", false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"first");
        write_secret(&path, b"replacement", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
    #[test]
    fn secrets_are_rejected_inside_git_worktrees() {
        let root = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(root.path())
                .arg("init")
                .output()
                .unwrap()
                .status
                .success()
        );
        let path = root.path().join("token");
        assert_eq!(
            write_secret(&path, b"secret", false).unwrap_err().code,
            "credential_location"
        );
        assert!(!path.exists());
    }
}
