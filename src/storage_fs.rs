//! Checked file access and publication shared by allocation and local settings.
use crate::error::{Error, error};
use std::{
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
pub(crate) fn checked_directory(path: &Path) -> Result<PathBuf, Error> {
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
        if !inspect(&checked)?.is_dir() {
            return Err(error("unsafe_path", "Expected a directory"));
        }
    }
    checked.canonicalize().map_err(io_error)
}

pub(crate) fn regular_if_present(path: &Path) -> Result<bool, Error> {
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
