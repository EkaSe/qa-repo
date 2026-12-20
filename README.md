# qar

qar is a lightweight execution layer for Git-based test documentation.

The name is short for QA repo. Both the Rust crate and CLI executable are named `qar`.

Keep test cases as plain Markdown in Git. qar validates them, assigns missing case IDs, and creates a local run from a validated commit. Record results through the CLI or browser while humans, automation, and AI agents work in the same run directory. The run retains its source snapshot and results independently of the checkout.

This repository's [test catalog](cases/README.md) is `cases/`, configured by root `qar.toml`.

## Try it now

From this checkout, with Rust/Cargo and Git installed:

```powershell
cargo run --locked -- init
cargo run --locked -- validate
cargo run --locked --example run_model
```

The example demonstrates the in-memory lifecycle with synthetic data and discards results on exit. For persistent runs, follow the [standalone walkthrough](docs/development.md#standalone-runs).

Use `--format json` for scripts, `--revision HEAD` for committed validation, and `--mode publish` to require assigned IDs. To validate another catalog, add `--repo-root C:\path\to\repo --managed-dir cases`. No command executes checklist steps automatically. See the [CLI reference](docs/cli.md) for configuration and subset rules.

For a separate standalone executable, run `cargo build-local`. The [artifact walkthrough](docs/development.md#standalone-artifact) covers packaging and the first run. The [standalone test plan](docs/local-testing.md) describes release verification.

To install qar locally, run `cargo install --locked --path .`, then use `qar validate`.

Run `cargo test` for automated checks; [development](docs/development.md) covers fixtures and linting.

## Documentation

- [Product and scope](docs/product.md)
- [Architecture and invariants](docs/architecture.md)
- [Status, roadmap, and open decisions](docs/roadmap.md)
- [Markdown format direction](docs/markdown-format.md)
- [CLI, HTTP, and JSON contracts](docs/cli.md)
- [Setup, walkthrough, and checks](docs/development.md)
- [Agent instructions](AGENTS.md)

Start with the roadmap's approval status and open decisions before implementing a feature. Proposals are not approvals.
