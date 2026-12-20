# qar

qar is a lightweight execution layer for Git-based test documentation.

The name is short for QA repo. Both the Rust crate and CLI executable are named `qar`.

It lets you keep test cases as plain Markdown files, with all the flexibility of free-form text, code snippets, and Git versioning, while adding what Markdown alone can't provide: shared test runs for humans, automation, and AI agents, real-time collaboration, and automated test results in the same run.

Test cases are ordinary Markdown files in a user-owned Git repository. qar interprets only a configured test-case directory. Git is authoritative for published content; the server is authoritative for runs and results.

## Project status

Today qar validates checklists from working files or Git commits and supports persistent runs/results through its localhost PostgreSQL service or standalone Git-friendly directories. Local start/list/open commands create and resume named runs with browser launch. The browser UI records statuses/comments for either backend, with live WebSocket updates for browser and CLI writes; read-only HTML exports remain available. Local writes automatically attach configured, self-declared authorship. Explicit token mode adds project-scoped CLI/API credentials, stable actors and authenticated last-writer/uploader attribution; its browser login remains deferred. Results are ID-only, with executed wording unknown. ID allocation supports online project counters and explicit offline use. Standalone creation selects and validates a local branch/revision at creation, retaining branch provenance. Local service projects also validate source at creation without acceptance or fallback. Remote acquisition uses bare partial caches and existing Git credentials; remote project settings support exact URL registration and explicit legacy association. Remote-configured projects support fetch-on-creation and explicit revisions; remote online allocation uses exact checkout URL matching; remote imports are supported; source editing remains a future increment. See the [roadmap](docs/roadmap.md#creation-migration-proposal) for scope.

This repository's [test catalog](cases/README.md) is `cases/`, configured by root `qar.toml`.

## Try it now

From this checkout, with Rust/Cargo and Git installed:

```powershell
cargo run --locked -- init
cargo run --locked -- validate
cargo run --locked --example run_model
```

The example demonstrates the in-memory lifecycle with synthetic data and discards results on exit. For persistent runs, follow the [standalone walkthrough](docs/development.md#standalone-runs) or [PostgreSQL service setup](docs/development.md#local-postgresql-service).

Use `--format json` for scripts, `--revision HEAD` for committed validation, and `--mode publish` to require assigned IDs. To validate another catalog, add `--repo-root C:\path\to\repo --managed-dir cases`. No command executes checklist steps automatically. See the [CLI reference](docs/cli.md) for configuration and subset rules.

For a separate standalone executable, run `cargo build-local`. The [artifact walkthrough](docs/development.md#standalone-artifact) covers packaging and the first run. The [standalone test plan](docs/local-testing.md) describes release verification.

To install the full CLI locally, run `cargo install --locked --path .`, then use `qar validate`.

Run `cargo test` for database-independent checks; [development](docs/development.md) covers fixtures, linting, and opt-in PostgreSQL tests.

## Documentation

- [Product and scope](docs/product.md)
- [Architecture and invariants](docs/architecture.md)
- [Status, roadmap, and open decisions](docs/roadmap.md)
- [Markdown format direction](docs/markdown-format.md)
- [CLI, HTTP, and JSON contracts](docs/cli.md)
- [Setup, walkthrough, and checks](docs/development.md)
- [Agent instructions](AGENTS.md)

Start with the roadmap's approval status and open decisions before implementing a feature. Proposals are not approvals.
