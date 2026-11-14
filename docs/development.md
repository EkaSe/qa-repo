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

Use `--repo-root C:\path\to\repo --managed-dir cases` for another catalog, `--file parser/discovery.md` for working-file selection, or `--mode publish` for ID completeness. This repository's initial pilot cases have assigned IDs from a one-time bootstrap; new unassigned cases block publish validation. [CLI reference](cli.md) documents exit codes/reporting; [architecture](architecture.md) documents source boundaries and limitations.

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

## Local PostgreSQL service

Install a supported native PostgreSQL version; Docker/WSL are optional, not prerequisites. The service uses SQLx's Rust driver, so `psql` is a setup/administration tool rather than a runtime dependency. Create dedicated application/test roles and databases using an administrative `psql` session; for example:

```sql
CREATE ROLE qar LOGIN;
\password qar
CREATE DATABASE qar OWNER qar;
CREATE ROLE qar_test LOGIN;
\password qar_test
CREATE DATABASE qar_test OWNER qar_test;
```

The `\password` commands prompt without embedding passwords in SQL history. The database owner can apply this baseline and create private test schemas; no superuser or cluster-wide CREATEDB privilege is needed by qar itself. Use application credentials, not the administrative account. Set shell variables (replace placeholders; percent-encode URL-special password characters):

```powershell
$env:DATABASE_URL = 'postgres://qar:replace-me@127.0.0.1:5432/qar'
$env:QAR_LISTEN_ADDR = '127.0.0.1:8080'
cargo run --locked -- serve
```

In another terminal, use `Invoke-RestMethod http://127.0.0.1:8080/health/live` and `/health/ready`. Ctrl+C drains requests and closes the pool; startup fails clearly when PostgreSQL is unavailable. Keep actual credentials out of Git/shell history; `.env.example` lists variable names only as documentation, and `.env` is not automatically loaded. Avoid putting real passwords in copied terminal transcripts.

With the service running, create/read a local run from this repository in another shell:

```powershell
$project = (cargo run --quiet --locked -- project register --repo-root . --branch main --format json | ConvertFrom-Json).id
cargo run --quiet --locked -- project accept $project --format json
$run = (cargo run --quiet --locked -- run create $project --format json | ConvertFrom-Json).id
cargo run --quiet --locked -- run show $project $run
```

The pilot case IDs must first be committed to `main` through the ordinary Git workflow; acceptance cannot see working-file IDs. Registration is repeatable. Acceptance validates and stores the exact local branch commit; it does not push/fetch or require that the remote matches. Run creation materializes source only on the first run for that accepted commit. PostgreSQL retains runs across service restarts. These commands create/read snapshots only: recording persistent results, closing runs, and viewing/editing in a browser are next increments. Set `QAR_SERVICE_URL` or pass `--service` for another loopback port. See [HTTP/CLI contracts](cli.md#local-project-and-run-pilot).

Migrations are embedded in the executable and applied/verified at startup, with version/checksum tracking. Migration 1 is a baseline; migration 2 adds the six local-pilot tables. For a new reviewed migration, add a numbered SQL file and include it in `service::migrator()`; no SQLx CLI, query metadata preparation, or running DB is required to compile. Do not edit a migration already applied to a database; add a new migration instead.

Default `cargo test --locked` needs no PostgreSQL. Run the explicit integration suite with a separate disposable test database:

```powershell
$env:QAR_TEST_DATABASE_URL = 'postgres://qar_test:replace-me@127.0.0.1:5432/qar_test'
cargo test --locked --features postgres-tests --test postgres -- --nocapture
```

The opted-in suite must fail if its connection is missing or unavailable. It creates/drops only a uniquely named schema, including cleanup after assertion failure; never point it at production. CI uses a PostgreSQL 18 service container on Linux; native Windows development remains supported. Quality checks use `cargo clippy --locked --all-targets --all-features -- -D warnings` to compile the integration target without connecting. Existing domain/parser tests and examples remain database-independent.

## Repository conventions

- Keep changes focused, commit messages in English, Cargo.lock checked in, and credentials/machine-local files out of Git.
- Use the existing checkout unless another is needed. Never automatically force-push or rewrite history.
- Source-repository Markdown uses UTF-8/LF; these settings never authorize normalizing documents in connected repositories.
- Read `cases/README.md` before changing the self-test catalog; leave new IDs unassigned. Fixtures remain outside the managed directory.
- Product behavior belongs in product.md, technical rationale in architecture.md, scope/open decisions in roadmap.md. Update the relevant source of truth rather than copying the same rule everywhere.
