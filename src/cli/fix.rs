use qar::{AllocationMode, allocation::FixSession};
use serde_json::json;
use std::{collections::HashSet, ffi::OsString, path::PathBuf};

#[cfg(feature = "shared-service")]
use qar::{
    allocation::Allocation,
    service::allocation::{AllocateIds, AllocateRemoteIds},
};
#[cfg(feature = "shared-service")]
use std::time::Duration;

#[cfg(feature = "shared-service")]
const HELP: &str = "Usage: qar fix [--repo-root PATH] [--offline | --online] [--project UUID] [--service URL] [--format human|json]
Assign missing IDs in the full configured managed directory. Requires qar init.
Mode: explicit option > qar.toml allocation_mode > online. No silent offline fallback.
Online currently requires --project from qar project register; service uses --service/QAR_SERVICE_URL.
Offline counter is shared by worktrees of this clone, not independent clones or the service.
Numbers stay consumed after failures. No Git commit, push, acceptance, or publication occurs.";

#[cfg(not(feature = "shared-service"))]
const HELP: &str = "Usage: qar fix [--repo-root PATH] [--offline] [--format human|json]
Assign missing IDs using the clone's offline counter.
Use --offline to override allocation_mode = \"online\" in qar.toml.";

pub fn run(args: &[OsString]) -> Result<String, String> {
    if args.len() == 2 && args[1] == "--help" {
        return Ok(format!("{HELP}\n"));
    }
    let mut root = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut mode = None;
    let mut project = None;
    let mut service = None;
    let mut format = "human";
    let mut seen = HashSet::new();
    let mut index = 1;
    while index < args.len() {
        let option = args[index].to_str().ok_or("Options must be UTF-8")?;
        if !seen.insert(option) {
            return Err("Repeated option".into());
        }
        index += 1;
        if matches!(option, "--offline" | "--online") {
            if mode.is_some() {
                return Err("Choose only one of --offline and --online".into());
            }
            mode = Some(if option == "--offline" {
                AllocationMode::Offline
            } else {
                AllocationMode::Online
            });
            continue;
        }
        let value = args.get(index).ok_or("Missing option value")?;
        index += 1;
        match option {
            "--repo-root" => root = PathBuf::from(value),
            "--project" => {
                project = Some(
                    value
                        .to_str()
                        .ok_or("Project must be UTF-8")?
                        .parse::<uuid::Uuid>()
                        .map_err(|_| "Expected a project UUID")?,
                )
            }
            "--service" => service = Some(value.to_str().ok_or("Service URL must be UTF-8")?),
            "--format" => format = value.to_str().ok_or("Format must be UTF-8")?,
            _ => return Err(format!("Unknown option: {option}")),
        }
    }
    if !matches!(format, "human" | "json") {
        return Err("Format must be human or json".into());
    }
    let session = FixSession::open(&root).map_err(|e| e.to_string())?;
    let mode = mode.unwrap_or(session.mode());
    #[cfg(not(feature = "shared-service"))]
    if mode == AllocationMode::Online {
        return Err("Online allocation is unavailable in this build. Use --offline or set allocation_mode to offline in qar.toml.".into());
    }
    if mode == AllocationMode::Offline && (project.is_some() || service.is_some()) {
        return Err("Offline mode does not accept --project or --service; use --online to override the repository default".into());
    }
    let allocation = if session.count() == 0 {
        None
    } else {
        Some(match mode {
            AllocationMode::Offline => session
                .allocate_offline()
                .map_err(|e| e.to_string())?
                .ok_or("Missing offline allocation")?,
            #[cfg(feature = "shared-service")]
            AllocationMode::Online => {
                let project = project.ok_or("Online allocation requires --project UUID; register the repository first, or explicitly choose offline mode")?;
                let base = super::service_client::service_url(service)?;
                let local_body = serde_json::to_value(AllocateIds {
                    repository_path: session.root().to_owned(),
                    minimum_exclusive: session.floor(),
                    count: session.count(),
                })
                .map_err(|e| e.to_string())?;
                let runtime =
                    tokio::runtime::Runtime::new().map_err(|_| "Cannot start HTTP runtime")?;
                runtime.block_on(async {
                    let client = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
                        .retry(reqwest::retry::never()).timeout(Duration::from_secs(150)).build().map_err(|_| "Cannot create HTTP client")?;
                    let project_info = super::service_client::send(&client, &base, reqwest::Method::GET,
                        &format!("api/projects/{project}"), &serde_json::Value::Null).await?;
                    let body = if let Some(url) = project_info.pointer("/project/repository_url").and_then(|value| value.as_str()) {
                        if !qar::checkout_has_remote(session.root(),url).map_err(|_| "Cannot read checkout Git remotes")? {
                            return Err("No checkout Git remote exactly matches the selected project URL; check --project and Git remote configuration".to_owned());
                        }
                        serde_json::to_value(AllocateRemoteIds {repository_url:url.into(),minimum_exclusive:session.floor(),count:session.count()}).map_err(|e|e.to_string())?
                    } else { local_body };
                    let response = super::service_client::send(&client, &base, reqwest::Method::POST,
                        &format!("api/projects/{project}/ids/allocate"), &body).await
                        .map_err(|e| format!("{e}; numbers may have been consumed. No automatic retry or offline fallback"))?;
                    serde_json::from_value::<Allocation>(response).map_err(|_| "Invalid allocation response; numbers may have been consumed".to_owned())
                })?
            }
            #[cfg(not(feature = "shared-service"))]
            AllocationMode::Online => unreachable!("online mode was rejected"),
        })
    };
    let consumed = allocation
        .as_ref()
        .map(|range| format!("{}..{}", range.first, range.last));
    let report = session
        .apply(mode, allocation)
        .map_err(|e| match consumed {
            Some(range) => format!("{e}; allocated range {range} remains consumed"),
            None => e.to_string(),
        })?;
    if format == "json" {
        return Ok(format!(
            "{}\n",
            json!({"command":"fix", "report_version":1, "result":report})
        ));
    }
    let mut output = format!(
        "Assigned {} IDs in {} files ({mode:?}).\n",
        report.assigned,
        report.changed_files.len()
    );
    for path in &report.changed_files {
        output.push_str(&format!("  {}\n", path.display()));
    }
    if let Some(range) = &report.allocation {
        output.push_str(&format!(
            "Allocated {}..{}. Review and commit the changes normally.\n",
            range.first, range.last
        ));
    }
    Ok(output)
}
