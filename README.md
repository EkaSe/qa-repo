# qar

qar is a lightweight execution layer for Git-based test documentation.

The name is short for QA repo. Both the Rust crate and CLI executable are named `qar`.

It lets you keep test cases as plain Markdown files, with all the flexibility of free-form text, code snippets, and Git versioning, while adding what Markdown alone can't provide: shared test runs for humans, automation, and AI agents, real-time collaboration, and automated test results in the same run.

Test cases are ordinary Markdown files in a user-owned Git repository. qar interprets only a configured test-case directory. Git is authoritative for published content; the server is authoritative for runs and results.

## Project status

The Rust library extracts checklist cases, interprets numeric identity comments, inserts caller-supplied IDs, and loads a managed directory with document and cross-file diagnostics. A read-only CLI validates catalogs with human-readable or JSON output. ID allocation, file writes, and publication are not implemented. This repository's own [test catalog](cases/README.md) lives in `cases/`. No configuration-file format has been introduced.

The library also provides an in-memory run/result model: immutable accepted-catalog snapshots, four result statuses, revision-checked overwrites, and closure. Runs are not yet exposed through the CLI, persisted, or shared over a server.

## Try it now

From this checkout, with Rust/Cargo and Git installed:

```powershell
cargo run --locked -- validate
cargo run --locked -- validate --format json
cargo run --locked -- validate --file parser/discovery.md --format json
cargo run --locked -- validate --revision HEAD --format json
cargo run --locked --example run_model
```

The example prints case snapshots, records/replaces a result, rejects a stale revision, and closes the run. It uses a synthetic catalog/commit and discards results when it exits; it is a library demonstration, not publication or a persistent run command.

To validate another repository, add `--repo-root C:\path\to\repo --managed-dir cases`. Add `--mode publish` to require assigned IDs. No command executes the checklist steps automatically.

To install the CLI locally, run `cargo install --locked --path .`, then use `qar validate`.

Run `cargo test` to verify extraction, identity interpretation, and editing. Extend fixtures under `tests/fixtures/checklists/`, `tests/fixtures/identity/`, and `tests/fixtures/editing/`; each directory has a README.txt explaining its format.

Draft mode is the default. Publish mode requires numeric IDs; our catalog currently has unassigned cases, so it intentionally fails that completeness check until IDs are supplied. Selected-file checks still read the full catalog for identity context and do not imply full-catalog validity. See the CLI documentation for report version 2 and the limits of local publish checks.

## Documentation

- [Product and scope](docs/product.md)
- [Architecture and invariants](docs/architecture.md)
- [Status, roadmap, and open decisions](docs/roadmap.md)
- [Markdown format direction](docs/markdown-format.md)
- [Validation CLI and JSON report](docs/cli.md)
- [Native Windows development](docs/development.md)
- [Agent instructions](AGENTS.md)

Start with the roadmap's approval status and open decisions before implementing a feature. Proposals are not approvals.
