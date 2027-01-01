use qar::{
    Error, ExecutionSource, ResultStatus, RunState,
    execution::{self, CaseAttribute, Change, CreateError},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, process::ExitCode};
use uuid::Uuid;

mod junit;

const HELP: &str = "Standalone execution:
  qar case attributes
  qar case history ID [--exclude-run RUN]
  qar case set-attribute ID automation|agent on|off
  qar run create [--name NAME]
  qar run list [--state open|closed]
  qar run include RUN ID
  qar run exclude RUN ID
  qar run cases RUN [--id ID] [--status STATUS] [--file MANAGED_RELATIVE_PATH]
  qar run view RUN                     Read JSON array of case IDs for details from stdin
  qar result record RUN ID --status STATUS --execution-source SOURCE [--details-file PATH]
  qar result import-junit RUN --report FILE.xml [--dry-run]
  qar result overwrite RUN ID --expected-revision REV --status STATUS --execution-source SOURCE [--details-file PATH]
  qar result set-status RUN ID --expected-revision REV --status STATUS --execution-source SOURCE
  qar result comment RUN ID --expected-revision REV --comment TEXT
  qar result comment RUN ID --expected-revision REV --clear
  qar result reset RUN ID --expected-revision REV
  qar run close RUN [--expected-binding-revision REV]
  qar run export RUN --out FILE.json
  qar run inspect-git RUN
  qar run bind-commit RUN --commit HASH --expected-binding-revision REV
All commands accept --repo-root PATH and --format human|json.
Creation includes saved working files. Writes require configured identity.";

fn usage(message: impl Into<String>) -> Error {
    Error {
        code: "usage_error",
        message: message.into(),
    }
}

pub fn run(args: &[OsString]) -> ExitCode {
    if args.len() <= 3 && args.last().is_some_and(|arg| arg == "--help") {
        return crate::emit(HELP.as_bytes(), false, 0);
    }
    let json_output = args
        .windows(2)
        .any(|pair| pair[0] == "--format" && pair[1] == "json");
    let command = args
        .iter()
        .take(2)
        .map(|arg| arg.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    let reply = match execute(args) {
        Ok((data, human)) => {
            if json_output {
                let report = json!({"schema_version":1,"command":command,"result":data});
                return crate::emit(report.to_string().as_bytes(), false, 0);
            }
            return crate::emit(human.as_bytes(), false, 0);
        }
        Err(CreateError::InvalidCatalog(catalog)) => {
            let report = crate::catalog_report(&catalog);
            if json_output {
                json!({"schema_version":1,"command":command,"error":{"code":"invalid_catalog","message":"Correct the catalog diagnostics before creating a run or adding cases","diagnostics":report["diagnostics"]}}).to_string()
            } else {
                crate::human_report(&report)
            }
        }
        Err(CreateError::Failed(error)) => {
            let rendered = if json_output {
                json!({"schema_version":1,"command":command,"error":{"code":error.code,"message":error.message}}).to_string()
            } else {
                format!("error [{0}]: {1}", error.code, error.message)
            };
            return crate::emit(rendered.as_bytes(), true, 2);
        }
    };
    crate::emit(reply.as_bytes(), true, 1)
}

struct Options<'a> {
    values: BTreeMap<&'a str, &'a str>,
    clear: bool,
    dry_run: bool,
}

impl<'a> Options<'a> {
    fn parse(mut args: &'a [&'a str]) -> Result<Self, Error> {
        let mut options = Self {
            values: BTreeMap::new(),
            clear: false,
            dry_run: false,
        };
        while let Some((flag, rest)) = args.split_first() {
            if matches!(*flag, "--clear" | "--dry-run") {
                let present = if *flag == "--clear" {
                    &mut options.clear
                } else {
                    &mut options.dry_run
                };
                if *present {
                    return Err(usage(format!("{flag} was supplied more than once")));
                }
                *present = true;
                args = rest;
                continue;
            }
            if !matches!(
                *flag,
                "--repo-root"
                    | "--format"
                    | "--name"
                    | "--state"
                    | "--status"
                    | "--file"
                    | "--id"
                    | "--expected-revision"
                    | "--execution-source"
                    | "--details-file"
                    | "--comment"
                    | "--out"
                    | "--report"
                    | "--commit"
                    | "--expected-binding-revision"
                    | "--exclude-run"
            ) {
                return Err(usage(format!("Unexpected argument {flag}")));
            }
            let (value, remaining) = rest
                .split_first()
                .ok_or_else(|| usage(format!("Missing value for {flag}")))?;
            if options.values.insert(flag, value).is_some() {
                return Err(usage(format!("{flag} was supplied more than once")));
            }
            args = remaining;
        }
        Ok(options)
    }

    fn take(&mut self, flag: &str) -> Option<&'a str> {
        self.values.remove(flag)
    }

    fn require(&mut self, flag: &str) -> Result<&'a str, Error> {
        self.take(flag)
            .ok_or_else(|| usage(format!("Missing required {flag}")))
    }

    fn finish(self) -> Result<(), Error> {
        if self.clear {
            return Err(usage("--clear applies only to result comment"));
        }
        if self.dry_run {
            return Err(usage("--dry-run applies only to result import-junit"));
        }
        if let Some(flag) = self.values.keys().next() {
            return Err(usage(format!("{flag} does not apply to this command")));
        }
        Ok(())
    }
}

fn id(value: &str) -> Result<Uuid, Error> {
    Uuid::parse_str(value).map_err(|_| usage("Run ID must be a UUID"))
}

fn binding_revision(options: &mut Options<'_>) -> Result<Option<u64>, Error> {
    options
        .take("--expected-binding-revision")
        .map(|value| {
            value
                .parse::<u64>()
                .ok()
                .filter(|value| *value <= i64::MAX as u64)
                .ok_or_else(|| {
                    usage("Expected binding revision must be a nonnegative signed 64-bit integer")
                })
        })
        .transpose()
}

fn status(value: &str) -> Result<ResultStatus, Error> {
    serde_json::from_value(json!(value))
        .map_err(|_| usage("Status must be passed, failed, skipped, blocked, or not_run"))
}

fn case_id(value: &str) -> Result<&str, Error> {
    if value.is_empty()
        || value.starts_with('0')
        || !value.bytes().all(|digit| digit.is_ascii_digit())
    {
        return Err(usage(
            "Case ID must be a positive decimal string without leading zeros",
        ));
    }
    Ok(value)
}

fn expected(options: &mut Options<'_>) -> Result<u64, Error> {
    options
        .require("--expected-revision")?
        .parse::<u64>()
        .ok()
        .filter(|value| (1..=i64::MAX as u64).contains(value))
        .ok_or_else(|| usage("Expected revision must be a positive signed 64-bit integer"))
}

fn outcome(options: &mut Options<'_>) -> Result<(ResultStatus, ExecutionSource), Error> {
    let status = status(options.require("--status")?)?;
    if status == ResultStatus::NotRun {
        return Err(usage(
            "Use qar result reset to mark an existing result as not run",
        ));
    }
    let source = serde_json::from_value(json!(options.require("--execution-source")?))
        .map_err(|_| usage("Execution source must be manual, agent, or automation"))?;
    Ok((status, source))
}

fn details(options: &mut Options<'_>) -> Result<Option<Value>, Error> {
    options
        .take("--details-file")
        .map(|path| {
            let bytes = std::fs::read(path)
                .map_err(|cause| usage(format!("Cannot read details file {path}: {cause}")))?;
            serde_json::from_slice(&bytes)
                .map_err(|cause| usage(format!("Invalid JSON in details file {path}: {cause}")))
        })
        .transpose()
}

fn one_line(run: &execution::RunSummary) -> String {
    format!(
        "{}  {}  {}  {}/{}  {}",
        run.id,
        run.name.as_deref().unwrap_or("(unnamed)"),
        run.created_at,
        run.completed,
        run.case_count,
        if run.state == RunState::Open {
            "open"
        } else {
            "closed"
        }
    )
}

fn execute(args: &[OsString]) -> Result<(Value, String), CreateError> {
    let args = args
        .iter()
        .map(|arg| {
            arg.to_str()
                .ok_or_else(|| usage("Execution arguments must be UTF-8"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (positionals, flags) = args.split_at(
        args.iter()
            .position(|arg| arg.starts_with("--"))
            .unwrap_or(args.len()),
    );
    let mut options = Options::parse(flags)?;
    if !matches!(options.take("--format"), None | Some("human" | "json")) {
        return Err(usage("Format must be human or json").into());
    }
    let anchor = options
        .take("--repo-root")
        .map(PathBuf::from)
        .map_or_else(std::env::current_dir, Ok)
        .map_err(|cause| usage(cause.to_string()))?;
    let root = qar::find_repository_root(&anchor)
        .map_err(|cause| Error {
            code: cause.code,
            message: cause.to_string(),
        })?
        .ok_or_else(|| Error {
            code: "not_a_checkout",
            message: "Run this command inside a Git checkout or pass --repo-root PATH".into(),
        })?;
    match positionals {
        ["case", "history", selected_id] => {
            let selected_id = case_id(selected_id)?;
            let exclude = options.take("--exclude-run").map(id).transpose()?;
            options.finish()?;
            let history = execution::case_history(&root, selected_id, exclude)?;
            let rendered =
                serde_json::to_string_pretty(&history).expect("case history is serializable");
            Ok((json!(history), rendered))
        }
        ["case", "attributes"] => {
            options.finish()?;
            let cases = execution::case_attributes(&root)?;
            let human = cases
                .iter()
                .map(|(id, flags)| {
                    let automated = if flags.automated { "on" } else { "off" };
                    let agent = if flags.agent_executed { "on" } else { "off" };
                    format!("{id}  Automated: {automated}  Agent-executed: {agent}\n")
                })
                .collect::<String>();
            Ok((json!({ "cases": cases }), human))
        }
        ["case", "set-attribute", selected_id, attribute, value] => {
            let selected_id = case_id(selected_id)?;
            let kind = match *attribute {
                "automation" => CaseAttribute::Automated,
                "agent" => CaseAttribute::AgentExecuted,
                _ => return Err(usage("Attribute must be automation or agent").into()),
            };
            let enabled = match *value {
                "on" => true,
                "off" => false,
                _ => return Err(usage("Attribute value must be on or off").into()),
            };
            options.finish()?;
            execution::set_case_attribute(&root, selected_id, kind, enabled)?;
            Ok((
                json!({ "id": selected_id, "attribute": attribute, "enabled": enabled }),
                format!("Case {selected_id}: {attribute} {value}"),
            ))
        }
        ["run", "create"] => {
            let name = options.take("--name");
            options.finish()?;
            let run = execution::create(&root, name)?;
            Ok((json!(run), one_line(&run)))
        }
        ["run", action @ ("include" | "exclude"), run, selected_id] => {
            let selected_id = case_id(selected_id)?;
            options.finish()?;
            let run = execution::set_included(&root, id(run)?, selected_id, *action == "include")?;
            Ok((json!(run), one_line(&run)))
        }
        ["run", "close", run] => {
            let expected = binding_revision(&mut options)?;
            options.finish()?;
            let run = execution::close_checked(&root, id(run)?, expected)?;
            let message = format!(
                "Closed run {} at {}",
                run.id,
                run.closed_at.as_deref().unwrap_or_default()
            );
            Ok((json!(run), message))
        }
        ["run", "inspect-git", run] => {
            options.finish()?;
            let status = execution::inspect_git(&root, id(run)?)?;
            let message = format!(
                "{}\nCommit: {}\nLocal HEAD: {}\nCheckout: {}\nExcluded cases: {}{}",
                one_line(&status.run),
                status.run.commit_id.as_deref().unwrap_or("none"),
                status.head.as_deref().unwrap_or("unavailable"),
                match status.dirty {
                    Some(true) => "uncommitted changes",
                    Some(false) => "clean",
                    None => "unknown",
                },
                status.excluded_cases,
                status
                    .git_error
                    .as_ref()
                    .map_or(String::new(), |error| format!("\nGit inspection: {error}"))
            );
            Ok((json!(status), message))
        }
        ["run", "bind-commit", run] => {
            let commit = options.require("--commit")?;
            let expected = binding_revision(&mut options)?
                .ok_or_else(|| usage("Missing --expected-binding-revision"))?;
            options.finish()?;
            let run = execution::bind_commit(&root, id(run)?, commit, expected)?;
            Ok((json!(run), one_line(&run)))
        }
        ["run", "export", run] => {
            let destination = options.require("--out")?;
            options.finish()?;
            let run = execution::export(&root, id(run)?, std::path::Path::new(destination))?;
            Ok((
                json!({"id":run.id,"file":destination}),
                format!("Exported run {} to {destination}", run.id),
            ))
        }
        ["run", "list"] => {
            let state = match options.take("--state") {
                Some("open") => Some(RunState::Open),
                Some("closed") => Some(RunState::Closed),
                None => None,
                Some(_) => return Err(usage("State must be open or closed").into()),
            };
            options.finish()?;
            let runs = execution::list(&root, state)?;
            let human = if runs.is_empty() {
                "No matching runs".into()
            } else {
                runs.iter().map(one_line).collect::<Vec<_>>().join("\n")
            };
            Ok((json!({"runs":runs}), human))
        }
        ["run", "cases", run] => {
            let selected_id = options.take("--id").map(case_id).transpose()?;
            let status = options.take("--status").map(status).transpose()?;
            let file = options.take("--file");
            options.finish()?;
            let (run, cases) = execution::cases(&root, id(run)?, selected_id, status, file)?;
            let mut human = one_line(&run);
            for case in &cases {
                let result = case.result.as_ref().map_or_else(
                    || "not_run".into(),
                    |r| format!("{} (revision {})", r.status.as_str(), r.revision),
                );
                human.push_str(&format!(
                    "\n{}  {}  {}  {}{}",
                    case.id,
                    result,
                    case.original_path,
                    case.label,
                    if case.included { "" } else { " [excluded]" }
                ));
            }
            Ok((json!({"run":run,"cases":cases}), human))
        }
        ["run", "view", run] => {
            options.finish()?;
            let mut ids: Vec<String> = super::read_editor_input().map_err(usage)?;
            for value in &ids {
                case_id(value)?;
            }
            ids.sort_unstable();
            ids.dedup();
            let (run, cases, execution_sources) = execution::editor_view(&root, id(run)?, &ids)?;
            Ok((
                json!({"run":run,"cases":cases,"execution_sources":execution_sources}),
                one_line(&run),
            ))
        }
        ["result", "import-junit", run] => {
            let run = id(run)?;
            let report = options.require("--report")?;
            let dry_run = std::mem::take(&mut options.dry_run);
            options.finish()?;
            let (outcomes, ignored) = junit::read(std::path::Path::new(report))?;
            let attribution = (!dry_run && !outcomes.is_empty())
                .then(qar::local_identity::for_write)
                .transpose()?;
            execution::record_automation(&root, run, &outcomes, attribution)?;
            let recorded = if dry_run { 0 } else { outcomes.len() };
            let mut human = if dry_run {
                format!("Would record {} automation results.", outcomes.len())
            } else {
                format!("Recorded {recorded} automation results.")
            };
            human.push_str(&format!(" Ignored {ignored} unmapped tests."));
            if dry_run {
                for (id, status) in &outcomes {
                    human.push_str(&format!("\nCase {id}: {}", status.as_str()));
                }
            }
            Ok((
                json!({"run_id":run,"dry_run":dry_run,"recorded":recorded,"ignored_unmapped":ignored,"outcomes":outcomes}),
                human,
            ))
        }
        ["result", operation, run, case] => {
            let run = id(run)?;
            let case = case_id(case)?;
            let change = match *operation {
                "record" => {
                    let (status, source) = outcome(&mut options)?;
                    Change::Record {
                        status,
                        source,
                        details: details(&mut options)?,
                    }
                }
                "overwrite" => {
                    let expected = expected(&mut options)?;
                    let (status, source) = outcome(&mut options)?;
                    Change::Overwrite {
                        expected,
                        status,
                        source,
                        details: details(&mut options)?,
                    }
                }
                "set-status" => {
                    let expected = expected(&mut options)?;
                    let (status, source) = outcome(&mut options)?;
                    Change::SetStatus {
                        expected,
                        status,
                        source,
                    }
                }
                "comment" => {
                    let expected = expected(&mut options)?;
                    let comment = match (
                        std::mem::take(&mut options.clear),
                        options.take("--comment"),
                    ) {
                        (true, None) => None,
                        (false, Some(comment)) => Some(comment.to_owned()),
                        _ => return Err(usage("Supply either --comment TEXT or --clear").into()),
                    };
                    Change::Comment { expected, comment }
                }
                "reset" => Change::Reset {
                    expected: expected(&mut options)?,
                },
                _ => return Err(usage(HELP).into()),
            };
            options.finish()?;
            let result =
                execution::update(&root, run, case, change, qar::local_identity::for_write()?)?;
            let human = format!(
                "Case {case}: {} (revision {})",
                result.status.as_str(),
                result.revision
            );
            Ok((json!({"run_id":run,"case_id":case,"result":result}), human))
        }
        _ => Err(usage(HELP).into()),
    }
}
