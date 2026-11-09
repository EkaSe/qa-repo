# Native Windows development

## Current setup

A Rust library and read-only validation CLI provide local catalog checks. Native Windows compilation and integration tests have succeeded. No server or database exists yet. Cargo.lock is retained for reproducible development checks.

Run `cargo run --locked -- validate` for human output or add `--format json` for structured output. See [CLI documentation](cli.md) for arguments, exit codes, and reporting guarantees.

Git on PATH is required for `validate --revision` and `tests/git.rs`; ordinary working-file validation does not require it. Git tests use temporary local repositories, including a local bare clone, with no hosting account or network needed. See [Git reading](git-reading.md).

Tools detected on 2026-10-25:

| Tool | Reported version |
| --- | --- |
| Git for Windows | 2.20.1.windows.1 |
| rustc | 1.99.0 (b940084d7 2026-09-28) |
| Cargo | 1.99.0 (5f94df478 2026-08-27) |

## Check the environment

Run in PowerShell:

```powershell
git --version
rustc --version
cargo --version
git status --short --branch
```

Do not assume these tools or a native linker exist on another machine. Before the approved Rust milestone, verify the selected native toolchain and build prerequisites with a minimal build as part of that milestone. Do not require WSL or Docker.

Run checks in PowerShell from the repository root:

```powershell
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Add paired fixtures under `tests/fixtures/checklists/` or `tests/fixtures/identity/`, or editing triples under `tests/fixtures/editing/`. Each suite has a README.txt. Fixtures repeat with CRLF. Catalog filesystem tests use the test-only `tempfile` dependency for isolated directory trees.

The GitHub Actions workflow runs `cargo test --locked` on Windows and Linux, plus formatting and Clippy on Linux. Initial hosted CI succeeded for commit 426133b; later changes need fresh verification. Use `cargo test --locked -- --nocapture` to see explicitly skipped permission-sensitive assertions. Windows junction setup uses built-in Windows PowerShell; symlink creation may need Developer Mode or privileges. No WSL or Docker is needed. See [catalog validation](catalog-validation.md) for limits and the future selected-file validation requirement.

## Git conventions

- Use main as the initial local branch.
- Use English commit messages and review focused changes before committing.
- Do not configure a remote, push, or change global Git configuration as part of bootstrap.
- Commit Cargo.lock when a runnable Rust application is introduced.
- Markdown uses UTF-8 and LF in this source repository. These source-repository settings do not authorize rewriting Markdown in connected QA repositories.
- Keep credentials and machine-local environment files out of version control.
