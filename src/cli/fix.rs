use qar::{AllocationMode, allocation::FixSession};
use serde_json::json;
use std::{collections::HashSet, ffi::OsString, path::PathBuf};

const HELP: &str = "Usage: qar fix [--repo-root PATH] [--offline] [--format human|json]
  [--file MANAGED_RELATIVE_PATH --case-index INDEX --expected-hash SHA256 [--reassign-duplicate]]
Assign missing IDs using the clone's offline counter.
Use --offline to override allocation_mode = \"online\" in qar.toml.";

pub fn run(args: &[OsString]) -> Result<String, String> {
    if args.len() == 2 && args[1] == "--help" {
        return Ok(format!("{HELP}\n"));
    }
    let mut root = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut offline = false;
    let mut format = "human";
    let mut seen = HashSet::new();
    let mut file = None;
    let mut case_index = None;
    let mut expected_hash = None;
    let mut reassign = false;
    let mut index = 1;
    while index < args.len() {
        let option = args[index].to_str().ok_or("Options must be UTF-8")?;
        if !seen.insert(option) {
            return Err("Repeated option".into());
        }
        index += 1;
        if option == "--reassign-duplicate" {
            reassign = true;
            continue;
        }
        if option == "--offline" {
            offline = true;
            continue;
        }
        let value = args.get(index).ok_or("Missing option value")?;
        index += 1;
        match option {
            "--repo-root" => root = PathBuf::from(value),
            "--format" => format = value.to_str().ok_or("Format must be UTF-8")?,
            "--file" => file = Some(PathBuf::from(value)),
            "--case-index" => {
                case_index = Some(
                    value
                        .to_str()
                        .ok_or("Case index must be UTF-8")?
                        .parse::<usize>()
                        .map_err(|_| "Case index must be a nonnegative integer")?,
                )
            }
            "--expected-hash" => expected_hash = Some(value.to_str().ok_or("Hash must be UTF-8")?),
            _ => return Err(format!("Unknown option: {option}")),
        }
    }
    if !matches!(format, "human" | "json") {
        return Err("Format must be human or json".into());
    }
    let session = match (file, case_index, expected_hash) {
        (None, None, None) if !reassign => FixSession::open(&root).map_err(|e| e.to_string())?,
        (Some(file), Some(index), Some(hash)) => {
            if reassign {
                FixSession::copied_case(&root, &file, index, hash).map_err(|e| e.to_string())?
            } else {
                FixSession::open(&root)
                    .and_then(|session| session.select_case(&file, index, hash))
                    .map_err(|e| e.to_string())?
            }
        }
        _ => {
            return Err(
                "--file, --case-index and --expected-hash must be supplied together".into(),
            );
        }
    };
    if !offline && session.mode() == AllocationMode::Online {
        return Err(
            "Use --offline or set allocation_mode to offline in qar.toml to allocate locally."
                .into(),
        );
    }
    let allocation = session.allocate_offline().map_err(|e| e.to_string())?;
    let consumed = allocation
        .as_ref()
        .map(|range| format!("{}..{}", range.first, range.last));
    let report =
        session
            .apply(AllocationMode::Offline, allocation)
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
        "Assigned {} IDs in {} files (offline).\n",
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
