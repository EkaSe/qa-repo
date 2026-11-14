# qar

qar is a lightweight execution layer for Git-based test documentation.

The name is short for QA repo. Both the Rust crate and CLI executable are named `qar`.

It lets you keep test cases as plain Markdown files, with all the flexibility of free-form text, code snippets, and Git versioning, while adding what Markdown alone can't provide: shared test runs for humans, automation, and AI agents, real-time collaboration, and automated test results in the same run.

Test cases are ordinary Markdown files in a user-owned Git repository. qar interprets only a configured test-case directory. Git is authoritative for published content; the server is authoritative for runs and results.

## Project status

The Rust library extracts checklist cases, interprets numeric identity comments, inserts caller-supplied IDs, and validates managed catalogs from working files or Git commits. `qar init` creates repository configuration and missing managed directories; `qar validate` is read-only with human/JSON output. General ID allocation, case-file writes, remote service connection, and publication automation are not implemented. This repository's own [test catalog](cases/README.md) lives in `cases/`, configured by root `qar.toml`.

The library also provides an in-memory run/result model: immutable accepted-catalog snapshots, four result statuses, revision-checked overwrites, and closure. Persistent run creation/read is available through the local service and CLI; persistent result writes and closure are not implemented yet.

`qar serve` provides localhost HTTP/PostgreSQL with migrations, health checks, explicit local project registration and acceptance, and persistent runs sharing immutable catalog snapshots. See [service setup and create/read walkthrough](docs/development.md#local-postgresql-service). The local pilot uses a configured local published branch; remote discovery/synchronization and the viewer remain planned.

## Try it now

From this checkout, with Rust/Cargo and Git installed:

```powershell
cargo run --locked -- init
cargo run --locked -- validate
cargo run --locked -- validate --format json
cargo run --locked -- validate --file parser/discovery.md --format json
cargo run --locked -- validate --revision HEAD --format json
cargo run --locked --example run_model
```

The example prints case snapshots, records/replaces a result, rejects a stale revision, and closes the run. It uses a synthetic catalog/commit and discards results when it exits; it is a library demonstration, not publication or a persistent run command.

To validate another repository, add `--repo-root C:\path\to\repo --managed-dir cases`. Add `--mode publish` to require assigned IDs. No command executes the checklist steps automatically.

From anywhere inside a Git checkout, `qar init` finds its root, creates version-1 `qar.toml` and a missing `cases/` directory, then runs draft validation. Use `--managed-dir qa/checklists` for another layout. Existing configuration and checklist text are preserved. Validation uses an explicit `--managed-dir` first, then configuration, then `cases/`; Git revision checks read configuration from that same commit. Initialization does not connect to a service or establish accepted published state.

To install the CLI locally, run `cargo install --locked --path .`, then use `qar validate`.

Run `cargo test` to verify extraction, identity interpretation, and editing. Extend fixtures under `tests/fixtures/checklists/`, `tests/fixtures/identity/`, and `tests/fixtures/editing/`; each directory has a README.txt explaining its format.

Draft mode is the default. Publish mode requires numeric IDs; this repository's initial pilot cases have assigned IDs. Newly added cases may remain unassigned until allocation support exists. Selected-file checks still read the full catalog for identity context and do not imply full-catalog validity. See the CLI documentation for report version 2 and the limits of local publish checks.

## Documentation

- [Product and scope](docs/product.md)
- [Architecture and invariants](docs/architecture.md)
- [Status, roadmap, and open decisions](docs/roadmap.md)
- [Markdown format direction](docs/markdown-format.md)
- [Validation CLI and JSON report](docs/cli.md)
- [Native Windows development](docs/development.md)
- [Agent instructions](AGENTS.md)

Start with the roadmap's approval status and open decisions before implementing a feature. Proposals are not approvals.
