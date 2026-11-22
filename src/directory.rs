//! Git-friendly portable run directories. A single atomic manifest replacement
//! publishes state; immutable blobs are staged first. Locks are advisory.
use crate::{
    AcceptedCatalog, ResultStatus,
    portable::{self, Bundle, Error, Manifest, error},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

fn io_error(cause: io::Error) -> Error {
    error("local_io", cause.to_string())
}
fn inspect(path: &Path) -> Result<fs::Metadata, Error> {
    crate::filesystem::inspect(path).map_err(|cause| error("unsafe_path", cause.to_string()))
}

/// Inspect every existing component before creation, including Windows reparses.
/// The filesystem must still be trusted/stable; metadata checks are not no-follow handles.
pub(crate) fn directory(path: &Path, create: bool) -> Result<PathBuf, Error> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir().map_err(io_error)?.join(path)
    };
    let mut checked = PathBuf::new();
    for component in absolute.components() {
        if matches!(component, Component::ParentDir) {
            return Err(error("unsafe_path", "Parent components are not allowed"));
        }
        checked.push(component);
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        match fs::symlink_metadata(&checked) {
            Ok(_) => {
                if !inspect(&checked)?.is_dir() {
                    return Err(error("unsafe_path", "Expected a directory"));
                }
            }
            Err(cause) if cause.kind() == io::ErrorKind::NotFound && create => {
                fs::create_dir(&checked).map_err(io_error)?;
                inspect(&checked)?;
            }
            Err(cause) => return Err(io_error(cause)),
        }
    }
    checked.canonicalize().map_err(io_error)
}

fn regular_if_present(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            if !inspect(path)?.is_file() {
                return Err(error("unsafe_path", "Expected a regular file"));
            }
            Ok(true)
        }
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(cause) => Err(io_error(cause)),
    }
}

pub(crate) struct LockGuard(File);

impl Drop for LockGuard {
    fn drop(&mut self) {
        // Unix locks belong to the open file description, including descriptors
        // briefly inherited by a concurrent fork before exec closes them. Closing
        // our handle alone can leave the lock held; explicitly unlock it first.
        // Drop cannot return an error; closing the handle remains the fallback.
        let _ = self.0.unlock();
    }
}

pub(crate) fn lock(path: &Path) -> Result<LockGuard, Error> {
    regular_if_present(path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(io_error)?;
    match file.try_lock() {
        Ok(()) => Ok(LockGuard(file)),
        Err(TryLockError::WouldBlock) => Err(error(
            "local_busy",
            "Another qar process holds this directory; retry explicitly",
        )),
        Err(TryLockError::Error(cause)) => Err(io_error(cause)),
    }
}

pub(crate) fn atomic_file(root: &Path, name: &str, bytes: &[u8]) -> Result<(), Error> {
    let target = root.join(name);
    regular_if_present(&target)?;
    let temporary = root.join(format!(".qar-{}.tmp", Uuid::new_v4()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(io_error)?;
        file.write_all(bytes).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        drop(file);
        fs::rename(&temporary, &target).map_err(io_error)
    })();
    // Only this uniquely created file is removed; never delete a directory tree.
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

struct Store {
    root: PathBuf,
    _lock: LockGuard,
}
impl Store {
    fn open(path: &Path, create: bool) -> Result<Self, Error> {
        let root = directory(path, create)?;
        for entry in fs::read_dir(&root).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| error("unsafe_path", "Non-UTF-8 archive entry"))?;
            if !matches!(name, "run.json" | "documents" | ".qar.lock" | ".gitignore")
                && !(name.starts_with(".qar-") && name.ends_with(".tmp"))
            {
                return Err(error(
                    "not_run_directory",
                    "Destination contains unrelated files; choose a dedicated run directory",
                ));
            }
        }
        let held = lock(&root.join(".qar.lock"))?;
        // Inspect a fresh listing under the lock; another writer may have
        // renamed temporary files while the preliminary name check ran.
        for entry in fs::read_dir(&root).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| error("unsafe_path", "Non-UTF-8 archive entry"))?;
            let metadata = inspect(&entry.path())?;
            if (name == "documents" && !metadata.is_dir())
                || (name != "documents" && !metadata.is_file())
            {
                return Err(error(
                    "unsafe_path",
                    "Archive entries have unexpected file types",
                ));
            }
            if name == "documents" {
                for blob in fs::read_dir(entry.path()).map_err(io_error)? {
                    let blob = blob.map_err(io_error)?;
                    let name = blob.file_name();
                    let name = name
                        .to_str()
                        .ok_or_else(|| error("unsafe_path", "Non-UTF-8 source blob entry"))?;
                    if !name.strip_suffix(".md").is_some_and(portable::valid_hash)
                        && !(name.starts_with(".qar-") && name.ends_with(".tmp"))
                    {
                        return Err(error(
                            "not_run_directory",
                            "Source directory contains unrelated entries",
                        ));
                    }
                    if !inspect(&blob.path())?.is_file() {
                        return Err(error("unsafe_path", "Source blob must be a regular file"));
                    }
                }
            }
        }
        Ok(Self { root, _lock: held })
    }
    fn load(&self) -> Result<Option<Bundle>, Error> {
        if !regular_if_present(&self.root.join("run.json"))? {
            return Ok(None);
        }
        let bytes = fs::read(self.root.join("run.json")).map_err(io_error)?;
        let manifest: Manifest =
            serde_json::from_slice(&bytes).map_err(|cause| portable::invalid(cause.to_string()))?;
        let mut sources = BTreeMap::new();
        if !manifest.documents.is_empty() {
            directory(&self.root.join("documents"), false)?;
        }
        for document in &manifest.documents {
            if !portable::valid_hash(&document.hash) {
                return Err(portable::invalid("Invalid source hash"));
            }
            let path = self
                .root
                .join("documents")
                .join(format!("{}.md", document.hash));
            if !regular_if_present(&path)? {
                return Err(portable::invalid("Missing source blob"));
            }
            let source = fs::read_to_string(path).map_err(io_error)?;
            sources.insert(document.hash.clone(), source);
        }
        let bundle = Bundle { manifest, sources };
        bundle.validate()?;
        Ok(Some(bundle))
    }
    fn publish(&self, bundle: &Bundle) -> Result<(), Error> {
        bundle.validate()?;
        let documents = directory(&self.root.join("documents"), true)?;
        for (digest, source) in &bundle.sources {
            let name = format!("{digest}.md");
            let path = documents.join(&name);
            if regular_if_present(&path)? {
                if fs::read(&path).map_err(io_error)? != source.as_bytes() {
                    return Err(portable::invalid("Existing source blob is corrupt"));
                }
            } else {
                atomic_file(&documents, &name, source.as_bytes())?;
            }
        }
        let mut bytes = serde_json::to_vec_pretty(&bundle.manifest)
            .map_err(|cause| portable::invalid(cause.to_string()))?;
        bytes.push(b'\n');
        // Failure before this switch leaves the previous manifest authoritative.
        atomic_file(&self.root, "run.json", &bytes)?;
        let ignore = self.root.join(".gitignore");
        if matches!(regular_if_present(&ignore), Ok(false)) {
            // Optional Git hygiene must not turn a committed update into an error.
            if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(ignore) {
                let _ = file.write_all(b".qar.lock\n.qar-*.tmp\ndocuments/.qar-*.tmp\n");
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub enum ExpectedTarget {
    Absent,
    Fingerprint(String),
}

pub fn inspect_run(path: &Path) -> Result<Option<Bundle>, Error> {
    if !path.exists() {
        return Ok(None);
    }
    Store::open(path, false)?.load()
}
pub fn read(path: &Path) -> Result<Bundle, Error> {
    Store::open(path, false)?
        .load()?
        .ok_or_else(|| error("run_not_found", "No run.json in this directory"))
}

/// The caller obtains explicit human confirmation before supplying the reviewed
/// fingerprint. The lock/recheck protects that intent, not user authentication.
pub fn save(path: &Path, bundle: &Bundle, expected: ExpectedTarget) -> Result<(), Error> {
    bundle.validate()?;
    let store = Store::open(path, true)?;
    let existing = store.load()?;
    match (&expected, &existing) {
        (ExpectedTarget::Absent, None) => (),
        (ExpectedTarget::Fingerprint(expected), Some(existing))
            if *expected == existing.fingerprint()? => {}
        _ => {
            return Err(error(
                "destination_changed",
                "Destination differs from the reviewed version; inspect and confirm again",
            ));
        }
    }
    store.publish(bundle)
}

pub fn write_result(
    path: &Path,
    id: &str,
    status: ResultStatus,
    details: Option<serde_json::Value>,
    expected: Option<u64>,
) -> Result<portable::ResultRecord, Error> {
    write_result_for(path, None, id, status, details, expected, None)
}

pub fn write_result_attributed(
    path: &Path,
    id: &str,
    status: ResultStatus,
    details: Option<serde_json::Value>,
    expected: Option<u64>,
    attribution: Option<crate::local_identity::Attribution>,
) -> Result<portable::ResultRecord, Error> {
    write_result_for(path, None, id, status, details, expected, attribution)
}

pub(crate) fn write_result_for(
    path: &Path,
    run_id: Option<Uuid>,
    id: &str,
    status: ResultStatus,
    details: Option<serde_json::Value>,
    expected: Option<u64>,
    attribution: Option<crate::local_identity::Attribution>,
) -> Result<portable::ResultRecord, Error> {
    let store = Store::open(path, false)?;
    let mut run = store
        .load()?
        .ok_or_else(|| error("run_not_found", "No local run"))?;
    if run_id.is_some_and(|id| id != run.manifest.id) {
        return Err(error("run_not_found", "Run directory was replaced"));
    }
    let result = run.write_result_attributed(id, status, details, expected, attribution)?;
    store.publish(&run)?;
    Ok(result)
}

/// Read the manifest under the existing cooperative lock; document bodies stay
/// on disk until requested. Result writes still validate the complete bundle.
pub(crate) fn view_manifest(path: &Path, run: Option<Uuid>) -> Result<Manifest, Error> {
    let store = Store::open(path, false)?;
    let manifest: Manifest =
        serde_json::from_slice(&fs::read(store.root.join("run.json")).map_err(io_error)?)
            .map_err(|cause| portable::invalid(cause.to_string()))?;
    manifest.validate_metadata()?;
    if run.is_some_and(|id| id != manifest.id) {
        return Err(error("run_not_found", "Run directory was replaced"));
    }
    Ok(manifest)
}

pub(crate) fn view_document(path: &Path, run: Uuid, index: usize) -> Result<Bundle, Error> {
    let store = Store::open(path, false)?;
    let mut manifest: Manifest =
        serde_json::from_slice(&fs::read(store.root.join("run.json")).map_err(io_error)?)
            .map_err(|cause| portable::invalid(cause.to_string()))?;
    manifest.validate_metadata()?;
    if manifest.id != run {
        return Err(error("run_not_found", "Run directory was replaced"));
    }
    let doc = manifest
        .documents
        .get(index)
        .cloned()
        .ok_or_else(|| error("run_not_found", "Document not found"))?;
    let source_path = store
        .root
        .join("documents")
        .join(format!("{}.md", doc.hash));
    directory(&store.root.join("documents"), false)?;
    if !regular_if_present(&source_path)? {
        return Err(portable::invalid("Missing source blob"));
    }
    let source = fs::read_to_string(source_path).map_err(io_error)?;
    manifest.cases.retain(|case| case.document_path == doc.path);
    let ids: std::collections::BTreeSet<_> =
        manifest.cases.iter().map(|case| case.id.as_str()).collect();
    manifest
        .results
        .retain(|result| ids.contains(result.case_id.as_str()));
    manifest.documents = vec![doc.clone()];
    let bundle = Bundle {
        manifest,
        sources: BTreeMap::from([(doc.hash, source)]),
    };
    bundle.validate()?;
    Ok(bundle)
}
pub fn close(path: &Path) -> Result<Bundle, Error> {
    let store = Store::open(path, false)?;
    let mut run = store
        .load()?
        .ok_or_else(|| error("run_not_found", "No local run"))?;
    run.close()?;
    store.publish(&run)?;
    Ok(run)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalAcceptance {
    pub version: u32,
    pub branch: String,
    pub commit_id: String,
}

pub fn accept(root: &Path, branch: &str) -> Result<LocalAcceptance, Error> {
    accept_inner(root, branch, None, false)
}

pub fn accept_expected(
    root: &Path,
    branch: &str,
    expected: &str,
) -> Result<LocalAcceptance, Error> {
    accept_inner(root, branch, Some(expected), false)
}

pub fn accept_initial(root: &Path, branch: &str, expected: &str) -> Result<LocalAcceptance, Error> {
    accept_inner(root, branch, Some(expected), true)
}

fn accept_inner(
    root: &Path,
    branch: &str,
    expected: Option<&str>,
    initial: bool,
) -> Result<LocalAcceptance, Error> {
    let common = crate::git::local_repository(root, branch)
        .map_err(|cause| error("git_read_failed", cause.to_string()))?;
    let _held = lock(&common.join("qar-local.lock"))?;
    if initial && let Some(saved) = read_acceptance(&common)? {
        if saved.branch == branch && Some(saved.commit_id.as_str()) == expected {
            return Ok(saved);
        }
        return Err(error(
            "destination_changed",
            "Local acceptance changed during setup; inspect and confirm again",
        ));
    }
    let (source, _) =
        crate::git::read_configured_git_snapshot(&common, None, &format!("refs/heads/{branch}"))
            .map_err(|cause| error("git_read_failed", cause.to_string()))?;
    let accepted = AcceptedCatalog::from_published(source)
        .map_err(|cause| error("invalid_catalog", cause.to_string()))?;
    if expected.is_some_and(|hash| hash != accepted.commit_id()) {
        return Err(error(
            "destination_changed",
            "Published branch moved since review; inspect and confirm again",
        ));
    }
    let result = LocalAcceptance {
        version: 1,
        branch: branch.into(),
        commit_id: accepted.commit_id().into(),
    };
    atomic_file(
        &common,
        "qar-local.json",
        &serde_json::to_vec_pretty(&result)
            .map_err(|cause| portable::invalid(cause.to_string()))?,
    )?;
    Ok(result)
}

fn read_acceptance(common: &Path) -> Result<Option<LocalAcceptance>, Error> {
    let path = common.join("qar-local.json");
    if !regular_if_present(&path)? {
        return Ok(None);
    }
    let accepted: LocalAcceptance = serde_json::from_slice(&fs::read(path).map_err(io_error)?)
        .map_err(|cause| portable::invalid(cause.to_string()))?;
    if accepted.version != 1
        || !matches!(accepted.commit_id.len(), 40 | 64)
        || !accepted
            .commit_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(portable::invalid(
            "Local acceptance requires version 1 and a full lowercase commit hash",
        ));
    }
    Ok(Some(accepted))
}

pub fn acceptance(root: &Path) -> Result<Option<LocalAcceptance>, Error> {
    let checkout =
        crate::git_worktree_root(root).map_err(|e| error("git_read_failed", e.to_string()))?;
    let common = crate::git::local_repository(&checkout, "qar-local-discovery")
        .map_err(|e| error("git_read_failed", e.to_string()))?;
    let _held = lock(&common.join("qar-local.lock"))?;
    read_acceptance(&common)
}

pub fn create(root: &Path) -> Result<Bundle, Error> {
    let checkout = crate::git_worktree_root(root)
        .map_err(|cause| error("git_read_failed", cause.to_string()))?;
    // Common-dir discovery does not require that a particular branch exists.
    let common = crate::git::local_repository(&checkout, "qar-local-discovery")
        .map_err(|cause| error("git_read_failed", cause.to_string()))?;
    let _held = lock(&common.join("qar-local.lock"))?;
    let accepted = read_acceptance(&common)?
        .ok_or_else(|| error("no_accepted_catalog", "Run qar local accept first"))?;
    crate::git::local_repository(&checkout, &accepted.branch)
        .map_err(|cause| error("invalid_local_state", cause.to_string()))?;
    // Resolving the configured ref again only reports discrepancy; it never accepts.
    if crate::git::local_branch_commit(&common, &accepted.branch)
        .ok()
        .as_deref()
        != Some(accepted.commit_id.as_str())
    {
        eprintln!(
            "Published branch differs or is unavailable; using the stored local accepted commit."
        );
    }
    let (source, managed) =
        crate::git::read_configured_git_snapshot(&common, None, &accepted.commit_id)
            .map_err(|cause| error("git_read_failed", cause.to_string()))?;
    let source = AcceptedCatalog::from_published(source)
        .map_err(|cause| error("invalid_catalog", cause.to_string()))?;
    let managed = managed
        .to_str()
        .ok_or_else(|| portable::invalid("Managed path must be UTF-8"))?;
    let managed = if cfg!(windows) {
        managed.replace('\\', "/")
    } else {
        managed.to_owned()
    };
    Bundle::from_accepted(&source, &managed)
}

#[cfg(all(test, unix))]
mod lock_tests {
    use super::*;

    #[test]
    fn dropping_guard_unlocks_even_when_a_duplicate_descriptor_remains_open() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(".qar.lock");
        let held = lock(&path).unwrap();
        // try_clone shares the same open file description, just as fork does.
        // Keeping it open deterministically models the pre-exec inheritance window.
        let inherited = held.0.try_clone().unwrap();
        assert_eq!(lock(&path).err().unwrap().code, "local_busy");
        drop(held);
        let next = lock(&path).expect("completed operations must release their lock immediately");
        drop(inherited);
        // Closing an old descriptor must not release a newly acquired lock.
        assert_eq!(lock(&path).err().unwrap().code, "local_busy");
        drop(next);
        assert!(lock(&path).is_ok());
    }
}
