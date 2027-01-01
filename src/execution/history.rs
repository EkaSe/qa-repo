use super::{ARCHIVE_FORMAT, Archive, Case, Outcome, RunState, RunSummary, Value, cases, list};
use crate::{filesystem::inspect, read_repository_config};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const HISTORY_LIMIT: usize = 10;
const ARCHIVE_BYTE_LIMIT: u64 = 32 * 1024 * 1024;
type ArchiveDigest = [u8; 32];

#[derive(Serialize)]
pub struct CaseHistory {
    entries: Vec<HistoryEntry>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct HistoryEntry {
    run: RunSummary,
    member: Case,
    archive_path: Option<String>,
}

struct ArchivedRun {
    run: RunSummary,
    member: Option<Case>,
    path: String,
    digest: ArchiveDigest,
}

pub fn case_history(root: &Path, case_id: &str, exclude: Option<Uuid>) -> Outcome<CaseHistory> {
    let config = read_repository_config(root)
        .map_err(|error| super::error(error.code, error.to_string()))?;
    let mut warnings = Vec::new();
    let mut archived = BTreeMap::<Uuid, ArchivedRun>::new();
    let mut conflicts = BTreeSet::new();
    if let Some(directory) = config
        .as_ref()
        .and_then(|config| config.archive_directory())
    {
        for path in archive_paths(root, directory, &mut warnings) {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            match read_archive(&path, relative.clone(), case_id) {
                Ok(candidate) => {
                    if let Some(prior) = archived.get(&candidate.run.id) {
                        if candidate.digest != prior.digest {
                            conflicts.insert(candidate.run.id);
                            warnings.push(format!(
                                "Conflicting archives for run {}: {} and {}",
                                candidate.run.id, prior.path, relative
                            ));
                        }
                    } else {
                        archived.insert(candidate.run.id, candidate);
                    }
                }
                Err(message) => warnings.push(format!("{relative}: {message}")),
            }
        }
    }

    let mut candidates = Vec::new();
    for run in list(root, Some(RunState::Closed))? {
        if Some(run.id) == exclude || conflicts.contains(&run.id) {
            continue;
        }
        if let Some(archive) = archived.get(&run.id) {
            let (summary, members) = cases(root, run.id, None, None, None)?;
            let value = serde_json::to_value(Archive {
                format_version: ARCHIVE_FORMAT,
                run: summary,
                cases: members,
            })
            .map_err(|error| super::error("archive_io", error.to_string()))?;
            if archive.digest != digest(&value) {
                conflicts.insert(run.id);
                warnings.push(format!(
                    "Conflicting copies of run {} in local storage and {}",
                    run.id, archive.path
                ));
            }
        } else {
            candidates.push((run, None));
        }
    }
    candidates.extend(
        archived
            .into_iter()
            .filter(|(id, _)| Some(*id) != exclude && !conflicts.contains(id))
            .map(|(_, archive)| (archive.run, Some((archive.member, archive.path)))),
    );
    candidates.sort_by(|(left, _), (right, _)| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });

    let mut entries = Vec::new();
    for (run, archived_case) in candidates.into_iter().take(HISTORY_LIMIT) {
        let (member, archive_path) = match archived_case {
            Some((member, path)) => (member, Some(path)),
            None => (
                cases(root, run.id, Some(case_id), None, None)?
                    .1
                    .into_iter()
                    .next(),
                None,
            ),
        };
        if let Some(member) = member {
            entries.push(HistoryEntry {
                run,
                member,
                archive_path,
            });
        }
    }
    Ok(CaseHistory { entries, warnings })
}

fn archive_paths(root: &Path, directory: &Path, warnings: &mut Vec<String>) -> Vec<PathBuf> {
    let mut path = root.to_path_buf();
    for component in directory.components() {
        path.push(component);
        match inspect(&path) {
            Ok(metadata) if metadata.is_dir() => (),
            Ok(_) => {
                warnings.push(format!(
                    "{} is not an archive directory",
                    directory.display()
                ));
                return Vec::new();
            }
            Err(error)
                if matches!(&error.kind, crate::CatalogReadErrorKind::Io(cause)
                if cause.kind() == ErrorKind::NotFound) =>
            {
                return Vec::new();
            }
            Err(error) => {
                warnings.push(error.to_string());
                return Vec::new();
            }
        }
    }
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!("{}: {error}", directory.display()));
            return Vec::new();
        }
    };
    let mut paths = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) if entry.path().extension().is_some_and(|ext| ext == "json") => {
                paths.push(entry.path())
            }
            Ok(_) => (),
            Err(error) => warnings.push(format!("{}: {error}", directory.display())),
        }
    }
    paths.sort();
    paths
}

fn read_archive(
    path: &Path,
    relative: String,
    case_id: &str,
) -> std::result::Result<ArchivedRun, String> {
    if !inspect(path).map_err(|error| error.to_string())?.is_file() {
        return Err("Expected a regular archive file".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(ARCHIVE_BYTE_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > ARCHIVE_BYTE_LIMIT {
        return Err("Archive exceeds 32 MiB".into());
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if value["format_version"].as_u64() != Some(u64::from(ARCHIVE_FORMAT)) {
        return Err(format!("Expected closed archive format {ARCHIVE_FORMAT}"));
    }
    let digest = digest(&value);
    let archive: Archive<RunSummary, Vec<Case>> =
        serde_json::from_value(value).map_err(|error| error.to_string())?;
    let mut ids = BTreeSet::new();
    if archive.run.state != RunState::Closed
        || archive
            .run
            .closed_at
            .as_deref()
            .is_none_or(|date| chrono::DateTime::parse_from_rfc3339(date).is_err())
        || chrono::DateTime::parse_from_rfc3339(&archive.run.created_at).is_err()
        || archive
            .cases
            .iter()
            .any(|member| !member.included || !ids.insert(&member.id))
    {
        return Err("Invalid closed-run metadata or membership".into());
    }
    Ok(ArchivedRun {
        run: archive.run,
        member: archive
            .cases
            .into_iter()
            .find(|member| member.id == case_id),
        path: relative,
        digest,
    })
}

fn digest(value: &Value) -> ArchiveDigest {
    Sha256::digest(value.to_string()).into()
}
