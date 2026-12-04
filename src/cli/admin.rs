//! Explicit DB-administrator provisioning; token values are never CLI arguments.
use qar::{
    local_identity::{ActorKind, UserIdentity},
    service::{auth, project_sources},
};
use serde_json::json;
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf};
use uuid::Uuid;
const HELP:&str="Usage:
  qar admin actor create --name NAME --email EMAIL [--kind human|automation|agent]
  qar admin token issue --actor UUID --project UUID --out PRIVATE_FILE
  qar admin token revoke --id UUID
  qar admin project register [--remote URL | --repo-root PATH] --branch NAME [--project UUID]
  qar config credential --project UUID (--from-file PRIVATE_FILE | --remove) [--service URL]
Admin commands require DATABASE_URL and use JSON metadata output. Tokens are written only to a new private file outside Git; never stdout. Configure credentials once per service/project; QAR_TOKEN overrides them.";
pub fn run(args: &[OsString]) -> Result<String, String> {
    if args.iter().any(|a| a == "--help") {
        return Ok(format!("{HELP}\n"));
    }
    let strings = args
        .iter()
        .map(|a| a.to_str().ok_or("Arguments must be UTF-8"))
        .collect::<Result<Vec<_>, _>>()?;
    let credential = strings.starts_with(&["config", "credential"]);
    let count = if credential { 2 } else { 3 };
    if strings.len() < count {
        return Err(HELP.into());
    }
    let action = &strings[..count];
    let mut options = BTreeMap::new();
    let allowed: &[&str] = match action {
        ["config", "credential"] => &["--project", "--from-file", "--service", "--remove"],
        ["admin", "actor", "create"] => &["--name", "--email", "--kind"],
        ["admin", "token", "issue"] => &["--actor", "--project", "--out"],
        ["admin", "token", "revoke"] => &["--id"],
        ["admin", "project", "register"] => &["--remote", "--repo-root", "--branch", "--project"],
        _ => return Err(HELP.into()),
    };
    let mut index = count;
    while index < strings.len() {
        let option = strings[index];
        if !allowed.contains(&option) || options.contains_key(option) {
            return Err("Unknown or repeated provisioning option".into());
        }
        index += 1;
        if option == "--remove" {
            options.insert(option, "");
            continue;
        }
        let value = *strings.get(index).ok_or("Missing option value")?;
        options.insert(option, value);
        index += 1;
    }
    let required = |name: &str| {
        options
            .get(name)
            .copied()
            .ok_or_else(|| format!("Required option: {name}"))
    };
    let id = |name: &str| -> Result<Uuid, String> {
        required(name)?.parse().map_err(|_| "Expected UUID".into())
    };
    if credential {
        let base = super::service_client::service_url(options.get("--service").copied())?;
        if options.contains_key("--remove") {
            if options.contains_key("--from-file") {
                return Err("Choose --remove or --from-file".into());
            }
            qar::credentials::remove(base.as_str(), id("--project")?).map_err(|e| e.to_string())?;
            return Ok("Credential removed for this service and project.\n".into());
        }
        qar::credentials::configure(
            base.as_str(),
            id("--project")?,
            &PathBuf::from(required("--from-file")?),
        )
        .map_err(|e| e.to_string())?;
        return Ok("Credential saved for this service and project.\n".into());
    }
    let runtime =
        tokio::runtime::Runtime::new().map_err(|_| "Cannot start administrator runtime")?;
    runtime.block_on(async {
        let (pool,cache)=qar::service::admin_pool_from_env().await.map_err(|e|e.to_string())?;
        let result=async {
            match action {
                ["admin","actor","create"]=>{
                    let kind=match options.get("--kind").copied().unwrap_or("human") {"human"=>ActorKind::Human,"automation"=>ActorKind::Automation,"agent"=>ActorKind::Agent,_=>return Err("Kind must be human, automation or agent".into())};
                    let actor=auth::create_actor(&pool,UserIdentity{name:required("--name")?.into(),email:required("--email")?.into(),kind}).await.map_err(|e|e.message)?;
                    Ok(json!(actor))
                },
                ["admin","token","issue"]=>{
                    let path=PathBuf::from(required("--out")?);
                    let (token,secret)=auth::issue(&pool,id("--actor")?,id("--project")?).await.map_err(|e|e.message)?;
                    if let Err(error)=qar::credentials::write_secret(&path,secret.as_bytes(),false) {
                        if auth::revoke(&pool,token).await.is_err() {return Err(format!("Credential file failed; revoke token ID {token} using the administrator CLI"));}
                        return Err(format!("{error}; issued token was revoked"));
                    }
                    Ok(json!({"id":token,"credential_file":path}))
                },
                ["admin","token","revoke"]=>{let token=id("--id")?;auth::revoke(&pool,token).await.map_err(|e|e.message)?;Ok(json!({"id":token,"revoked":true}))},
                ["admin","project","register"]=>{
                    let branch=required("--branch")?;
                    let project=if let Some(url)=options.get("--remote") {
                        if options.contains_key("--repo-root") {return Err("Choose remote or local repository".into());}
                        let project_id=options.get("--project").map(|_|id("--project")).transpose()?;
                        project_sources::register(&pool,cache.as_deref(),project_sources::RegisterRemoteProject{repository_url:(*url).into(),published_branch:branch.into(),project_id}).await
                    }else {
                        if options.contains_key("--project") {return Err("Association requires --remote".into());}
                        qar::local_runs::register(&pool,qar::local_runs::RegisterProject{repository_path:PathBuf::from(required("--repo-root")?),published_branch:branch.into()}).await
                    }.map_err(|e|e.message)?;
                    Ok(json!(project))
                },
                _=>Err(HELP.into())
            }
        }.await;
        pool.close().await;
        result.map(|value|format!("{value}\n"))
    })
}
