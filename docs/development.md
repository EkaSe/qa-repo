# Development and trying qar

Use native Rust/Cargo and Git on PATH. Windows/PowerShell and Linux are supported; WSL and Docker are not required. Check `rustc --version`, `cargo --version`, and `git --version` before relying on local tools/linkers. Ordinary working-file validation does not need Git; committed validation and Git integration tests do.

## Try it

From the checkout:

```powershell
cargo run --locked -- init
cargo run --locked -- validate
cargo run --locked -- validate --format json
cargo run --locked -- validate --revision HEAD --format json
cargo run --locked --example run_model
```

`init` writes missing root configuration/directories, preserves existing files, and runs draft validation. It works offline from checkout subdirectories; repeated invocation does not overwrite config. Validation resolves explicit managed-directory arguments, then config, then defaults. See [CLI configuration](cli.md#initialization-and-configuration). The run example uses synthetic accepted-source data, prints the lifecycle, and discards results on exit. It makes no repository changes and is not an interface for persistent/shared runs. To inspect the library API, use `cargo doc --no-deps --open`; start with `AcceptedCatalog`, `Run`, and `RunError`.

Use `--repo-root C:\path\to\repo --managed-dir cases` for another catalog, `--file parser/discovery.md` for working-file selection, or `--mode publish` for ID completeness. This repository's cases deliberately have no IDs, so publish validation fails until publication support supplies them. [CLI reference](cli.md) documents exit codes/reporting; [architecture](architecture.md) documents source boundaries and limitations.

To install the current executable locally:

```powershell
cargo install --locked --path .
qar validate --help
```

## Checks and fixtures

```powershell
cargo test --locked -- --nocapture
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

Focused runs: `cargo test --locked --test runs` or `cargo test --locked --test git`. Parser fixtures are extensible Markdown/expected pairs under `tests/fixtures/checklists/` and `identity/`, and source/ID/expected triples under `editing/`; each directory has a README.txt. Fixtures repeat with CRLF. `tests/runs.rs` covers domain invariants; `tests/git.rs` covers temporary local repositories and a local bare clone, without hosting accounts/network.

CI runs native Windows/Linux tests, catalog validation, and the demo; formatting/Clippy run on Linux. Permission-sensitive Unix assertions may skip for privileged users. Windows filesystem symlink assertions may skip without Developer Mode/privileges; junction checks use built-in PowerShell and remain required. Git object-mode link/submodule tests do not need filesystem symlink privileges. Do not infer hosted success from local checks.

## Repository conventions

- Keep changes focused, commit messages in English, Cargo.lock checked in, and credentials/machine-local files out of Git.
- Use the existing checkout unless another is needed. Never automatically force-push or rewrite history.
- Source-repository Markdown uses UTF-8/LF; these settings never authorize normalizing documents in connected repositories.
- Read `cases/README.md` before changing the self-test catalog; leave new IDs unassigned. Fixtures remain outside the managed directory.
- Product behavior belongs in product.md, technical rationale in architecture.md, scope/open decisions in roadmap.md. Update the relevant source of truth rather than copying the same rule everywhere.
