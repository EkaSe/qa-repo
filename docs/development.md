# Development and trying qar

Use native Rust/Cargo and Git on PATH. Windows/PowerShell and Linux are supported; WSL and Docker are not required. Check `rustc --version`, `cargo --version`, and `git --version` before relying on local tools/linkers. Ordinary working-file validation does not need Git; committed validation and Git integration tests do.

## Try it

Standalone creation now resolves and validates its branch/revision at creation without acceptance. Shared PostgreSQL creation fetches/resolves/validates remote source or validates a configured local source on each creation. Existing saved runs/archives remain readable.

Start with the [README quick start](../README.md#try-it-now); use the [CLI reference](cli.md) for options and output contracts. `cargo doc --no-deps --open` opens the library API; start with `AcceptedCatalog`, `Run`, and `RunError`.

To install the current executable locally:

```powershell
cargo install --locked --path .
qar validate --help
```

## Checks and fixtures

```powershell
cargo test --locked -- --nocapture
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
```

Focused runs: `cargo test --locked --test runs` or `cargo test --locked --test git`. Parser fixtures are extensible Markdown/expected pairs under `tests/fixtures/checklists/` and `identity/`, and source/ID/expected triples under `editing/`; each directory has a README.txt. Fixtures repeat with CRLF. `tests/runs.rs` covers domain invariants; `tests/git.rs` covers temporary local repositories and a local bare clone, without hosting accounts/network.

CI runs native Windows/Linux tests, catalog validation, and the demo; formatting/Clippy and the three viewer-control scripts run on Linux with Node 24. Node is test-only, with no npm packages or frontend build. Permission-sensitive Unix assertions may skip for privileged users. Windows filesystem symlink assertions may skip without Developer Mode/privileges; junction checks use built-in PowerShell and remain required. Git object-mode link/submodule tests do not need filesystem symlink privileges. Do not infer hosted success from local checks.

To try live updates, open the same run URL in two browser windows and record a result through the UI or the corresponding CLI result command. Both viewers update their current-file annotations and overall bar without reloading Markdown. Local directory updates are detected about once per second. Reload after restarting the service/helper because its request token changes. Focused checks: `cargo test --locked --test live_viewer`, the opt-in PostgreSQL suite, and `node tests/viewer_live_shell.cjs` / `node tests/viewer_live_ui.cjs`.

## Assigning case IDs

After `qar init`, run `qar fix --offline` to assign missing IDs without PostgreSQL, then review and commit the Markdown normally. Set `allocation_mode = "offline"` in root `qar.toml` to make this the repository default. Online use requires the existing service/project registration: `qar fix --project PROJECT_UUID`. See [allocation contracts](cli.md#id-allocation) for seeding, failure handling, and offline conflicts. Automated coverage lives in `tests/allocation.rs` and the opt-in PostgreSQL suite.

## Standalone artifact

Run `cargo build-local` from the repository root with native Rust and Cargo. It builds a release executable with the default Cargo features disabled in a separate target directory.

| Platform | Executable | Optional packaging |
| --- | --- | --- |
| Windows | `target/standalone/release/qar.exe` | `Compress-Archive -LiteralPath target/standalone/release/qar.exe -DestinationPath target/standalone/qar-local-windows.zip -Force` |
| Linux | `target/standalone/release/qar` | `tar -czf target/standalone/qar-local-linux.tar.gz -C target/standalone/release qar` |

Build on the OS and architecture where the executable will run. Copy the executable to a directory on PATH. The viewer assets are embedded. Git is used for repository discovery, ID allocation and run creation. The interactive viewer opens in a browser and uses a foreground loopback helper. Existing portable run directories can be opened by path without their source checkout.

A clean checkout can start with `qar init`, `qar fix` and `qar validate --mode publish`. Review and commit the catalog and configuration. Configure authorship with `qar config identity --from-git` or provide your name and email explicitly. Then use `qar local start --branch main --name "Smoke"` with your branch name. Use `qar local list` and `qar local open PATH` for saved runs. A repository that explicitly sets online allocation requires `qar fix --offline` or a change to its allocation setting.

Use `cargo test --locked --no-default-features` for the standalone suite. The [local testing plan](local-testing.md) covers release smoke, UI, manual and performance work.

## Standalone runs

After installing qar and configuring identity, set [local] default_branch = "main" in root qar.toml, then use qar local start --name "Smoke test". Each start resolves and validates the current local branch tip and always creates a new run. Override per call with --branch NAME or --revision REV (not both); creation never fetches or silently chooses HEAD. Only committed catalog content is used; relevant working changes are reported. Browser launch is automatic; stop its foreground helper with Ctrl+C. qar local list shows saved runs and qar local open offers a selection. qar local open PATH resumes without the original repository. Use --no-browser --format json for headless helpers. Defaults live in ignored .qar/runs/; export elsewhere deliberately before committing archives to Git.

Use stable Rust 1.94 or newer (declared in `Cargo.toml`; SQLx sets the dependency minimum). Native standard-library file locks need no extra service. PostgreSQL is unnecessary; CLI-only execution also needs no HTTP helper:

```powershell
cargo run --locked -- config identity --from-git
cargo run --locked -- local run create --repo-root . --branch main --out runs/my-run
cargo run --locked -- local result record runs/my-run 1 --status passed
cargo run --locked -- local run show runs/my-run
cargo run --locked -- local run close runs/my-run
cargo run --locked -- local run export runs/my-run --out exports/my-run
```

Commit case IDs/source changes before creation; current worktree drafts are excluded. Saved directories can be executed/read without the original repository. Manually add an export to Git if desired; qar never commits/pushes it. Keep archives outside `cases/`. Generated `.gitignore` excludes locks/temp files. Test with `cargo test --locked --test portable_directory`; see [transfer contracts](cli.md#standalone-runs-and-export).

With the service running and a registered project, upload an open or closed run using `qar run import PROJECT_ID runs/my-run`. Its source must match the recorded commit in the service's registered repository. Add `--revision COMMIT` to verify against another valid commit instead; the entire managed catalog must match, without changing project source settings. Each upload creates a fresh database run; use the returned UUID to open it. Repeated uploads create additional copies, without merging or replacing any existing run.

To view a local run, use `qar local run view runs/my-run --out run.html`; for a service run, use `qar run view PROJECT_ID RUN_ID --out run.html`. Open the entry file and keep its generated sibling `qar-view-UUID/` folder alongside it. Choose files in the sidebar; only the selected document page loads. Regenerate under a new filename for updated results. The demo needs no database: `cargo run --locked --example viewer_demo` writes `target/viewer-demo.html` plus companion pages (supply a different output argument if it exists). Focused checks: `cargo test --locked --test viewer`; optional framework-free control checks: `node tests/viewer_ui.cjs`.

For an interactive directory run, execute `cargo run --locked -- local run serve runs/my-run` and open the printed URL. For a synthetic demo without setup, use `cargo run --locked --example viewer_demo -- --serve`; the example prints its generated run directory and UI URL. Stop with Ctrl+C; the run data remains under ignored `target/`. The same UI is available from the PostgreSQL service via `qar run view PROJECT_ID RUN_ID` without `--out`. Pass/fail shortcuts and the other-status dropdown save immediately; comments save on blur. Use the small ✕ to discard a draft and Review to resolve conflicts. Native HTTP checks: `cargo test --locked --test live_viewer`; UI state checks: `node tests/viewer_live_ui.cjs`.

## Remote acquisition proof

This example fetches/validates a catalog without registering a project, creating a run, or changing shared acceptance:

```powershell
cargo run --locked --example remote_catalog -- https://github.com/owner/private.git target/remote-cache main
# Optional fourth argument: full commit ID or named branch/tag
cargo run --locked --example remote_catalog -- git@github.com:owner/private.git target/ssh-cache main refs/tags/v1
```

Use a full modern Git installation on PATH (2.45+ recommended) and an empty, dedicated cache directory outside the managed catalog. Older installations report unsupported_git; upgrade the Git executable found first on PATH. The example emits only commit/branch provenance, managed path, and counts. A remote catalog must pass publish validation, including IDs. Do not put credentials in URLs or repository files.

Configure the credential helper/SSH agent as the OS account running qar. Run Git interactively once outside qar to establish access (for example git ls-remote with the credential-free HTTPS URL). For SSH, establish known_hosts and agent keys first; qar will not ask for passwords, open login prompts, or accept new host keys. OpenSSH Host aliases/IdentityFile work; custom Git SSH wrappers are deferred. A service account does not inherit another user's credentials merely because they cloned the repository.

Focused verification: cargo test --locked --lib remote_git. Fixtures use a loopback-only git daemon, without private hosting accounts or actual credentials. Git must include daemon and shell helpers. A minimal client bundle can use QAR_TEST_GIT_DAEMON to name a full Git executable for the fixture server. Network/process sandbox restrictions may require running these tests outside the sandbox. CI exercises the same fixtures on Windows/Linux. See [resource limits and activation gates](architecture.md#private-access-and-acquisition-proof); the cache-growth limit is monitored, not a hard transfer quota.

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

For remote project configuration, optionally set QAR_GIT_CACHE_DIR to an absolute dedicated cache root before starting the service (for example $env:QAR_GIT_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'qar\git-cache'). Linux can use an absolute user-owned directory outside checkouts. The setting reserves root/project-UUID locations; registration creates no directory or clone. Without it, local service projects work, but remote registration returns cache_not_configured. Configure a remote with qar project register --remote URL --branch main; add --project UUID to associate an existing pilot project and retain its history/counter. Create a shared run with qar run create PROJECT_UUID, optionally --revision REV. Creation fetches/validates the remote and requires no acceptance step. Remote uploads and online allocation use the same cache and credentials; existing saved runs remain usable. Use qar run import PROJECT_UUID ARCHIVE_DIR to upload a standalone archive matching an available publish-valid remote commit.

In another terminal, use `Invoke-RestMethod http://127.0.0.1:8080/health/live` and `/health/ready`. Ctrl+C drains requests and closes the pool; startup fails clearly when PostgreSQL is unavailable. Keep actual credentials out of Git/shell history; `.env.example` lists variable names only as documentation, and `.env` is not automatically loaded. Avoid putting real passwords in copied terminal transcripts.

With the service running, create/read a local run from this repository in another shell:

```powershell
$project = (cargo run --quiet --locked -- project register --repo-root . --branch main --format json | ConvertFrom-Json).id
$run = (cargo run --quiet --locked -- run create $project --format json | ConvertFrom-Json).id
cargo run --quiet --locked -- run show $project $run
cargo run --quiet --locked -- result record $project $run 1 --status passed
cargo run --quiet --locked -- result overwrite $project $run 1 --expected-revision 1 --status failed
cargo run --quiet --locked -- run show $project $run --format json
cargo run --quiet --locked -- run close $project $run
```

Creation reads and validates committed `main`, so commit catalog changes first. The example uses this repository's case ID 1; use `run show` IDs for other catalogs. Set `QAR_SERVICE_URL` or pass `--service` for another loopback port. Result/closure semantics and errors are in the [HTTP/CLI reference](cli.md#results-and-closure).

For details, save one JSON value to a UTF-8 file, for example `{"comment":"Observed error","defect":"BUG-7"}`, then pass `--details-file PATH`. After an ambiguous mutation failure, inspect `run show` before retrying.

Migrations are embedded and verified at startup. Add reviewed numbered SQL files to `service::migrator()`; no SQLx CLI, query preparation, or running DB is required to compile. Never edit an applied migration; add another. Schema/transaction rationale is in [architecture](architecture.md#persistent-schema).

Default `cargo test --locked` needs no PostgreSQL. Run the explicit integration suite with a separate disposable test database:

```powershell
$env:QAR_TEST_DATABASE_URL = 'postgres://qar_test:replace-me@127.0.0.1:5432/qar_test'
cargo test --locked --features postgres-tests --test postgres -- --nocapture
```

The opted-in suite must fail if its connection is missing or unavailable. It creates/drops only a uniquely named schema, including cleanup after assertion failure; never point it at production. CI uses a PostgreSQL 18 service container on Linux; native Windows development remains supported. Quality checks use `cargo clippy --locked --all-targets --all-features -- -D warnings` to compile the integration target without connecting. Existing domain/parser tests and examples remain database-independent.

## Repository conventions

For online ID allocation against a remote-configured project, start the localhost service with `QAR_GIT_CACHE_DIR` set to an absolute dedicated cache root and Git credentials available to that service account. Register the exact repository URL with `qar project register --remote URL --branch main`, configure the same URL on a checkout Git remote, then run `qar fix --online --project PROJECT_UUID` there. The remote branch may contain placeholders for this bootstrap; assigned IDs must pass draft validation. Review, commit and push the rewritten local Markdown normally. `qar fix --offline` remains an explicit backup with an independent counter; it does not coordinate with the service.

Follow [AGENTS.md](../AGENTS.md). Check in Cargo.lock; keep credentials and machine-local files out of Git. Project Markdown uses UTF-8/LF, which does not authorize normalizing connected repositories' documents.

## Token-mode CLI and agents

Local-only execution/browser use needs no login. Provision a project and actor with the DB administrator account, then issue a token to a new absolute file outside any checkout:

```powershell
$project = (qar admin project register --repo-root C:\path\to\repo --branch main | ConvertFrom-Json).id
$actor = (qar admin actor create --name 'QA agent' --email 'qa-agent@example.invalid' --kind agent | ConvertFrom-Json).id
$secretFile = Join-Path $env:LOCALAPPDATA 'qar\agent-token'
$issued = qar admin token issue --actor $actor --project $project --out $secretFile | ConvertFrom-Json
qar config credential --project $project --from-file $secretFile
$env:QAR_AUTH_MODE = 'token'
qar serve
```

Use run/result commands in another terminal with the same user profile; no per-run executor selection is required. CI/agents may supply QAR_TOKEN through their secret environment. Never commit the delivery file or credentials.json. Unix files are owner-only; on Windows keep the directory private to the user account. Store the returned token UUID for qar admin token revoke --id UUID. Remove the delivery file after configuring its credential. Browser sign-in/non-loopback hosting are excluded; local browser workflows continue with QAR_AUTH_MODE=local and no token.

Use qar config credential --project UUID --remove to clear a saved credential when returning that service/project to local mode. Clear QAR_TOKEN separately if it is set. Token-mode users can still generate read-only HTML snapshots with qar run view --out; the interactive service browser requires the future sign-in increment.
