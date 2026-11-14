//! Thin localhost HTTP client; no database access or implicit mutation retries.
use reqwest::{Client, Method, Url};
use serde_json::{Value, json};
use std::{ffi::OsString, net::IpAddr, time::Duration};
use uuid::Uuid;

pub const HELP: &str = "Local pilot commands:
  qar project register --repo-root PATH --branch main [--service URL] [--format human|json]
  qar project show PROJECT_ID [--service URL] [--format human|json]
  qar project accept PROJECT_ID [--service URL] [--format human|json]
  qar run create PROJECT_ID [--service URL] [--format human|json]
  qar run show PROJECT_ID RUN_ID [--service URL] [--format human|json]
Service defaults to QAR_SERVICE_URL, then http://127.0.0.1:8080.
Only numeric loopback HTTP addresses are supported in this pilot.
Accept reads the configured local published branch; it does not fetch or push.
Mutation delivery failures are ambiguous: inspect state before retrying run creation.";

struct Request {
    base: Url,
    path: String,
    method: Method,
    body: Value,
    json: bool,
    creating: Option<Uuid>,
}

fn parse(args: &[OsString]) -> Result<Request, String> {
    let strings: Vec<_> = args
        .iter()
        .map(|arg| arg.to_str().ok_or("Arguments must be UTF-8"))
        .collect::<Result<_, _>>()?;
    let mut positional = Vec::new();
    let mut root = None;
    let mut branch = None;
    let mut service = None;
    let mut format = "human";
    let mut index = 0;
    let mut options = std::collections::HashSet::new();
    while index < strings.len() {
        let arg = strings[index];
        if arg.starts_with("--") {
            if !options.insert(arg) {
                return Err("Repeated option".into());
            }
            index += 1;
            let value = *strings.get(index).ok_or("Missing option value")?;
            match arg {
                "--repo-root" => root = Some(value),
                "--branch" => branch = Some(value),
                "--service" => service = Some(value),
                "--format" => format = value,
                _ => return Err("Unknown local service command option".into()),
            }
        } else {
            positional.push(arg);
        }
        index += 1;
    }
    if !matches!(format, "human" | "json") {
        return Err("Format must be human or json".into());
    }
    let environment =
        std::env::var("QAR_SERVICE_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    let mut base =
        Url::parse(service.unwrap_or(&environment)).map_err(|_| "Invalid service URL")?;
    let ip: IpAddr = base
        .host_str()
        .unwrap_or("")
        .trim_matches(['[', ']'])
        .parse()
        .map_err(|_| "Service URL must use a numeric loopback IP")?;
    if base.scheme() != "http"
        || !ip.is_loopback()
        || !base.username().is_empty()
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
        || base.path() != "/"
    {
        return Err("Service URL must be a loopback HTTP origin without credentials, path, query, or fragment".into());
    }
    base.set_path("/");
    let id =
        |value: &str| Uuid::parse_str(value).map_err(|_| "Expected a project/run UUID".to_owned());
    let (method, path, body, creating) = match positional.as_slice() {
        ["project", "register"] => {
            let root = root.ok_or("Registration requires --repo-root")?;
            let branch = branch.ok_or("Registration requires --branch")?;
            let absolute =
                std::fs::canonicalize(root).map_err(|_| "Cannot resolve repository path")?;
            (
                Method::POST,
                "api/projects".into(),
                json!({"repository_path":absolute,"published_branch":branch}),
                None,
            )
        }
        ["project", "show", project] => (
            Method::GET,
            format!("api/projects/{}", id(project)?),
            json!({}),
            None,
        ),
        ["project", "accept", project] => (
            Method::POST,
            format!("api/projects/{}/accept", id(project)?),
            json!({}),
            None,
        ),
        ["run", "create", project] => {
            let project = id(project)?;
            (
                Method::POST,
                format!("api/projects/{project}/runs"),
                json!({}),
                Some(project),
            )
        }
        ["run", "show", project, run] => (
            Method::GET,
            format!("api/projects/{}/runs/{}", id(project)?, id(run)?),
            json!({}),
            None,
        ),
        _ => return Err(HELP.into()),
    };
    if positional.as_slice() != ["project", "register"] && (root.is_some() || branch.is_some()) {
        return Err("--repo-root and --branch apply only to project register".into());
    }
    Ok(Request {
        base,
        path,
        method,
        body,
        json: format == "json",
        creating,
    })
}

async fn send(
    client: &Client,
    base: &Url,
    method: Method,
    path: &str,
    body: &Value,
) -> Result<Value, String> {
    let url = base.join(path).map_err(|_| "Cannot form service URL")?;
    let mut request = client.request(method.clone(), url);
    if method == Method::POST {
        request = request.json(body);
    }
    let response = request.send().await.map_err(|_| "Service request failed or timed out; a mutation may have committed. Do not automatically retry run creation")?;
    let status = response.status();
    let value: Value = response
        .json()
        .await
        .map_err(|_| "Service returned invalid JSON; a mutation may have committed")?;
    if !status.is_success() {
        return Err(format!(
            "{}: {}",
            value["code"].as_str().unwrap_or("service_error"),
            value["message"]
                .as_str()
                .unwrap_or("Service rejected the request")
        ));
    }
    Ok(value)
}

pub fn run(args: &[OsString]) -> Result<String, String> {
    if args.iter().any(|arg| arg == "--help") {
        return Ok(format!("{HELP}\n"));
    }
    let request = parse(args)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "Cannot create client runtime")?;
    runtime.block_on(async {
        let client = Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).retry(reqwest::retry::never()).timeout(Duration::from_secs(60)).build().map_err(|_| "Cannot create HTTP client")?;
        if let Some(project) = request.creating {
            let state = send(&client,&request.base,Method::GET,&format!("api/projects/{project}"),&json!({})).await?;
            match state["published_state"].as_str() {
                Some("differs") => eprintln!("Published branch differs from accepted state; this run will use the stored accepted commit."),
                Some("unavailable") => eprintln!("Published branch cannot be inspected; creation uses stored accepted state if its snapshot is available."),
                _ => (),
            }
        }
        let value = send(&client,&request.base,request.method,&request.path,&request.body).await?;
        if request.json { return serde_json::to_string_pretty(&value).map(|value| format!("{value}\n")).map_err(|_| "Cannot format response".into()); }
        if value.get("starting_catalog_id").is_some() {
            let mut output = format!("Run {}\nProject {}\nCommit {}\nCatalog {}\n{} cases\n",value["id"].as_str().unwrap_or(""),value["project_id"].as_str().unwrap_or(""),value["commit_id"].as_str().unwrap_or(""),value["starting_catalog_id"].as_str().unwrap_or(""),value["cases"].as_array().map_or(0,Vec::len));
            if request.path.matches('/').count() == 4 {
                for document in value["documents"].as_array().ok_or("Invalid run response")? {
                    output.push_str(&format!("\n--- {} ---\n{}",document["path"].as_str().unwrap_or(""),document["source"].as_str().unwrap_or("")));
                }
            }
            Ok(output)
        } else {
            serde_json::to_string_pretty(&value).map(|value| format!("{value}\n")).map_err(|_| "Cannot format response".into())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_remote_or_credentialed_service_and_invalid_commands_before_sending() {
        for url in [
            "http://0.0.0.0:8080",
            "https://127.0.0.1",
            "http://user:secret@127.0.0.1",
            "http://127.0.0.1/api",
            "http://example.com",
        ] {
            let args: Vec<_> = [
                "run",
                "create",
                "00000000-0000-4000-8000-000000000001",
                "--service",
                url,
            ]
            .into_iter()
            .map(OsString::from)
            .collect();
            let error = parse(&args).err().expect("Unsafe service accepted");
            assert!(!error.contains("secret"));
        }
        let args = ["run", "create", "not-an-id"].map(OsString::from);
        assert!(parse(&args).is_err());
    }
}
