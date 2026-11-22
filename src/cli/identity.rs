use qar::local_identity::{self, ActorKind};
use std::ffi::OsString;

const HELP: &str = "qar config identity [--name NAME --email EMAIL] [--kind human|automation|agent] [--from-git] [--format human|json]\nWithout options, show the configured identity. --from-git fills missing fields only. User settings stay outside the repository.";

pub fn run(args: &[OsString]) -> Result<String, String> {
    if args.iter().any(|s| s == "--help") {
        return Ok(format!("{HELP}\n"));
    }
    if args.get(1).is_none_or(|s| s != "identity") {
        return Err(HELP.into());
    }
    let (mut name, mut email, mut kind, mut from_git, mut json) = (None, None, None, false, false);
    let mut seen = std::collections::BTreeSet::new();
    let mut i = 2;
    while i < args.len() {
        let arg = args[i].to_str().ok_or("Identity arguments must be UTF-8")?;
        if !seen.insert(arg) {
            return Err("Repeated identity option".into());
        }
        if arg == "--from-git" {
            from_git = true;
            i += 1;
            continue;
        }
        if !matches!(arg, "--name" | "--email" | "--kind" | "--format") {
            return Err(HELP.into());
        }
        i += 1;
        let value = args
            .get(i)
            .and_then(|v| v.to_str())
            .ok_or("Missing identity option value")?;
        match arg {
            "--name" => name = Some(value.to_owned()),
            "--email" => email = Some(value.to_owned()),
            "--kind" => {
                kind = Some(
                    serde_json::from_value::<ActorKind>(serde_json::json!(value))
                        .map_err(|_| "Kind must be human, automation, or agent")?,
                )
            }
            "--format" => {
                json = match value {
                    "json" => true,
                    "human" => false,
                    _ => return Err("Format must be human or json".into()),
                }
            }
            _ => unreachable!(),
        }
        i += 1;
    }
    let user = if name.is_some() || email.is_some() || kind.is_some() || from_git {
        local_identity::configure(name, email, kind, from_git).map_err(|e| e.to_string())?
    } else {
        local_identity::read().map_err(|e|e.to_string())?.ok_or("No identity configured; use qar config identity --from-git or --name NAME --email EMAIL")?
    };
    if json {
        serde_json::to_string_pretty(&user)
            .map(|s| format!("{s}\n"))
            .map_err(|e| e.to_string())
    } else {
        Ok(format!(
            "{} <{}> ({:?}, self-declared)\nConfiguration: {}\n",
            user.name,
            user.email,
            user.kind,
            local_identity::config_path()
                .map_err(|e| e.to_string())?
                .display()
        ))
    }
}
