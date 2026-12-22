# qar

qar is a lightweight execution layer for Git-based test documentation.

The name is short for QA repo. Both the Rust crate and CLI executable are named `qar`.

Keep test cases as plain Markdown in Git. qar validates them, assigns missing case IDs, and creates a local run from saved working files, including uncommitted changes. Humans, automation, and AI agents can record results through the CLI against the same SQLite run. The run retains its membership, labels, and results as the checklist evolves.

This repository's [test catalog](cases/README.md) is `cases/`, configured by root `qar.toml`.

## Try it now

From this checkout, with Rust/Cargo and Git installed:

```powershell
cargo run --locked -- init
cargo run --locked -- validate
cargo run --locked -- run create --name "Smoke"
cargo run --locked -- run list
```

Follow the [standalone walkthrough](docs/development.md#standalone-runs) to configure attribution, record outcomes, and export a closed run to JSON.

The [native VS Code extension](docs/development.md#install-the-vs-code-extension) shows an existing run alongside Markdown and lets you record or edit its results.

Use `--format json` for scripts, `--revision HEAD` for committed validation, and `--mode publish` to require assigned IDs. To validate another catalog, add `--repo-root C:\path\to\repo --managed-dir cases`. No command executes checklist steps automatically. See the [CLI reference](docs/cli.md) for configuration and subset rules.

For a separate standalone executable, run `cargo build-local`. The [artifact walkthrough](docs/development.md#standalone-artifact) covers packaging and the first run. The [standalone test plan](docs/local-testing.md) describes release verification.

To install qar locally, run `cargo install --locked --path .`, then use `qar validate`.

Run `cargo test` for automated checks; [development](docs/development.md) covers fixtures and linting.

## Documentation

- [Product and scope](docs/product.md)
- [Architecture and invariants](docs/architecture.md)
- [Status, roadmap, and open decisions](docs/roadmap.md)
- [Markdown format direction](docs/markdown-format.md)
- [CLI and JSON contracts](docs/cli.md)
- [Setup, walkthrough, and checks](docs/development.md)
- [Agent instructions](AGENTS.md)

Start with the roadmap's approval status and open decisions before implementing a feature. Proposals are not approvals.
