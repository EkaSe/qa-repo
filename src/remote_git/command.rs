//! Bounded, noninteractive Git processes. Never include raw Git output in errors.
use super::{Error, Limits, failure};
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(super) struct Git<'a> {
    pub root: &'a Path,
    pub deadline: Instant,
    pub limits: &'a Limits,
    pub initial_bytes: u64,
}

pub(super) struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub(super) fn directory_bytes(path: &Path) -> Result<u64, Error> {
    let mut total = 0u64;
    let mut pending = vec![path.to_owned()];
    while let Some(path) = pending.pop() {
        for entry in fs::read_dir(path).map_err(|_| failure("cache_io", "Cannot inspect cache"))? {
            let entry = entry.map_err(|_| failure("cache_io", "Cannot inspect cache entry"))?;
            let metadata = match crate::filesystem::inspect(&entry.path()) {
                Ok(metadata) => metadata,
                Err(error) if matches!(&error.kind, crate::CatalogReadErrorKind::Io(cause) if cause.kind() == std::io::ErrorKind::NotFound) =>
                {
                    continue;
                }
                Err(_) => {
                    return Err(failure(
                        "unsafe_cache",
                        "Cache contains a link, reparse point or unreadable entry",
                    ));
                }
            };
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                total = total.saturating_add(metadata.len());
            } else {
                return Err(failure("unsafe_cache", "Cache contains a special file"));
            }
        }
    }
    Ok(total)
}

pub(super) fn terminate(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        let _ = Command::new("taskkill.exe")
            .creation_flags(0x08000000)
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

struct Process(Child, bool);
impl Drop for Process {
    fn drop(&mut self) {
        if !self.1 {
            terminate(&mut self.0);
        }
    }
}

fn drain(
    mut reader: impl Read + Send + 'static,
    cap: usize,
) -> mpsc::Receiver<Result<Vec<u8>, ()>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut buffer = [0; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => {
                    let _ = sender.send(Ok(bytes));
                    break;
                }
                Ok(count) if bytes.len().saturating_add(count) <= cap => {
                    bytes.extend_from_slice(&buffer[..count])
                }
                _ => {
                    let _ = sender.send(Err(()));
                    break;
                }
            }
        }
    });
    receiver
}

impl Git<'_> {
    pub fn run(&self, args: &[&str], cap: usize, trace_packets: bool) -> Result<Output, Error> {
        let mut command = Command::new("git");
        #[cfg(test)]
        command
            .env(
                "GIT_CONFIG_GLOBAL",
                self.root.join("qar-test-no-global-config"),
            )
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
            .arg("--no-lazy-fetch")
            .arg("-C")
            .arg(self.root)
            .args([
                "-c",
                "protocol.version=2",
                "-c",
                "protocol.allow=never",
                "-c",
                "protocol.https.allow=always",
                "-c",
                "protocol.ssh.allow=always",
                "-c",
                "protocol.git.allow=always",
                "-c",
                "fetch.unpackLimit=1",
                "-c",
                "transfer.unpackLimit=1",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "-c",
                "credential.interactive=false",
                "-c",
                "core.askPass=",
            ])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if name.starts_with("GIT_TRACE")
                || matches!(
                    name.as_ref(),
                    "GIT_DIR"
                        | "GIT_WORK_TREE"
                        | "GIT_COMMON_DIR"
                        | "GIT_INDEX_FILE"
                        | "GIT_OBJECT_DIRECTORY"
                        | "GIT_ALTERNATE_OBJECT_DIRECTORIES"
                        | "GIT_NAMESPACE"
                        | "GIT_CONFIG_PARAMETERS"
                        | "GIT_CONFIG_COUNT"
                        | "GIT_CURL_VERBOSE"
                        | "GIT_SSH"
                        | "GIT_ASKPASS"
                        | "SSH_ASKPASS"
                )
            {
                command.env_remove(key);
            }
        }
        command
            .env("LC_ALL", "C")
            .env("GIT_CEILING_DIRECTORIES", self.root)
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "Never")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .env("GIT_SSH_VARIANT", "ssh")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -oBatchMode=yes -oStrictHostKeyChecking=yes",
            );
        if trace_packets {
            command.env("GIT_TRACE_PACKET", "1");
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        if Instant::now() >= self.deadline {
            return Err(failure(
                "acquisition_timeout",
                "Acquisition deadline exceeded",
            ));
        }
        let mut child = Process(
            command.spawn().map_err(|_| {
                failure(
                    "git_unavailable",
                    "Install modern Git on the service process PATH",
                )
            })?,
            false,
        );
        let stdout = drain(child.0.stdout.take().unwrap(), cap);
        let stderr = drain(child.0.stderr.take().unwrap(), 4 * 1024 * 1024);
        let mut out = None;
        let mut err = None;
        loop {
            if Instant::now() >= self.deadline {
                return Err(failure(
                    "acquisition_timeout",
                    "Git or its credential helper exceeded the acquisition deadline",
                ));
            }
            if directory_bytes(self.root)?.saturating_sub(self.initial_bytes)
                > self.limits.max_cache_growth_bytes
            {
                return Err(failure(
                    "cache_growth_limit",
                    "Acquisition exceeded the monitored cache-growth budget",
                ));
            }
            if out.is_none()
                && let Ok(value) = stdout.try_recv()
            {
                out =
                    Some(value.map_err(|_| {
                        failure("output_limit", "Git output exceeded its read limit")
                    })?);
            }
            if err.is_none()
                && let Ok(value) = stderr.try_recv()
            {
                err = Some(value.map_err(|_| {
                    failure("output_limit", "Git diagnostics exceeded their read limit")
                })?);
            }
            let status = child
                .0
                .try_wait()
                .map_err(|_| failure("git_failed", "Cannot inspect Git process"))?;
            if let Some(status) = status
                && out.is_some()
                && err.is_some()
            {
                child.1 = true;
                let stderr = err.unwrap();
                if !status.success() {
                    return Err(failure(
                        "git_failed",
                        &format!(
                            "Git {} failed; check revision, repository access, credential helper/SSH agent and known_hosts. Raw diagnostics are withheld to protect credentials",
                            args[0]
                        ),
                    ));
                }
                return Ok(Output {
                    stdout: out.unwrap(),
                    stderr,
                });
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}
