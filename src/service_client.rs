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
  qar result record PROJECT_ID RUN_ID CASE_ID --status passed|failed|skipped|blocked [--details-file PATH]
  qar result overwrite PROJECT_ID RUN_ID CASE_ID --expected-revision N --status STATUS [--details-file PATH]
  qar run close PROJECT_ID RUN_ID
Result/close commands also accept --service and --format. Details files contain one JSON value.
Results are ID-only: execution version is unknown. Overwrite replaces all details; omission clears them.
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
    let mut status = None;
    let mut details_file = None;
    let mut expected_revision = None;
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
                "--status" => status = Some(value),
                "--details-file" => details_file = Some(value),
                "--expected-revision" => expected_revision = Some(value),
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
        ["run", "close", project, run] => (
            Method::POST,
            format!("api/projects/{}/runs/{}/close", id(project)?, id(run)?),
            json!({}),
            None,
        ),
        ["result", operation, project, run, case]
            if matches!(*operation, "record" | "overwrite") =>
        {
            if case.is_empty()
                || case.starts_with('0')
                || !case.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err("Expected a positive decimal case ID without leading zeros".into());
            }
            let status: qar::ResultStatus = serde_json::from_value(Value::String(
                status.ok_or("Result requires --status")?.into(),
            ))
            .map_err(|_| "Status must be passed, failed, skipped, or blocked")?;
            let details = details_file
                .map(|path| {
                    let source = std::fs::read_to_string(path)
                        .map_err(|_| "Cannot read details file as UTF-8")?;
                    serde_json::from_str::<Value>(&source)
                        .map_err(|_| "Details file must contain one JSON value")
                })
                .transpose()?;
            let mut body = json!({"status":status,"details":details});
            let method = if *operation == "overwrite" {
                let revision: i64 = expected_revision
                    .ok_or("Overwrite requires --expected-revision")?
                    .parse()
                    .map_err(|_| "Expected revision must be a positive signed 64-bit integer")?;
                if revision <= 0 {
                    return Err("Expected revision must be positive".into());
                }
                body["expected_revision"] = json!(revision);
                Method::PUT
            } else {
                if expected_revision.is_some() {
                    return Err("--expected-revision applies only to result overwrite".into());
                }
                Method::POST
            };
            (
                method,
                format!(
                    "api/projects/{}/runs/{}/results/{case}",
                    id(project)?,
                    id(run)?
                ),
                body,
                None,
            )
        }
        _ => return Err(HELP.into()),
    };
    if positional.as_slice() != ["project", "register"] && (root.is_some() || branch.is_some()) {
        return Err("--repo-root and --branch apply only to project register".into());
    }
    if positional.first() != Some(&"result")
        && (status.is_some() || details_file.is_some() || expected_revision.is_some())
    {
        return Err("Result options apply only to result record/overwrite".into());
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
    if method == Method::POST || method == Method::PUT {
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
            output.push_str(&format!("State: {}\n",value["state"].as_str().unwrap_or("unknown")));
            if let Some(closed_at) = value["closed_at"].as_str() { output.push_str(&format!("Closed at: {closed_at}\n")); }
            if let Some(results) = value["results"].as_array() {
                output.push_str(&format!("{} results; execution version unknown for all submissions\n",results.len()));
                for result in results {
                    output.push_str(&format!("Case {}: {} (revision {})\n",result["case_id"].as_str().unwrap_or(""),result["status"].as_str().unwrap_or(""),result["revision"]));
                    if !result["details"].is_null() { output.push_str(&format!("  Details: {}\n",result["details"])); }
                }
            }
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
    fn result_commands_require_explicit_overwrite_and_canonical_inputs() {
        let project = "00000000-0000-4000-8000-000000000001";
        let run = "00000000-0000-4000-8000-000000000002";
        for tail in [
            vec!["overwrite", project, run, "1", "--status", "failed"],
            vec![
                "record",
                project,
                run,
                "1",
                "--status",
                "failed",
                "--expected-revision",
                "1",
            ],
            vec![
                "overwrite",
                project,
                run,
                "1",
                "--status",
                "failed",
                "--expected-revision",
                "0",
            ],
            vec!["record", project, run, "01", "--status", "passed"],
            vec!["record", project, run, "1", "--status", "not_run"],
        ] {
            let args: Vec<_> = std::iter::once("result")
                .chain(tail)
                .chain(["--service", "http://127.0.0.1:8080"])
                .map(OsString::from)
                .collect();
            assert!(parse(&args).is_err());
        }
        let args: Vec<_> = [
            "result",
            "overwrite",
            project,
            run,
            "123456789012345678901234567890",
            "--status",
            "blocked",
            "--expected-revision",
            "7",
            "--service",
            "http://127.0.0.1:8080",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let request = parse(&args).unwrap();
        assert_eq!(request.method, Method::PUT);
        assert_eq!(
            request.body,
            json!({"status":"blocked","details":null,"expected_revision":7})
        );
    }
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
