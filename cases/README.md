# qar test catalog

This is the managed directory for testing qar against its own repository. Root `qar.toml` configures it for the CLI; explicit library calls can use `read_catalog(repository_root, Path::new("cases"))`.

Include only implemented behavior; the [roadmap](../docs/roadmap.md) owns feature status. Follow the [development walkthrough](../docs/development.md) for local runs/results and opt-in PostgreSQL coverage. Design documents alone are not executable acceptance claims.

## How to use these files

Read each document's setup, input examples, checklist, and expected outcomes together. Outermost checkboxes are cases; nested checkboxes describe execution steps. Checkbox state is not a recorded execution result, so leave cases unchecked when recording a result elsewhere.

The initial 46 cases received IDs 1–46 in an explicitly approved, one-time local pilot bootstrap. Preserve those identities. New cases can remain unassigned while drafting; use explicit `qar fix` to allocate before publication. Follow the [allocation walkthrough](../docs/development.md#assigning-case-ids); online/offline counters are independent.

Run the existing automated checks from the repository root in PowerShell:

```powershell
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Run `cargo run --locked -- validate` or `cargo run --locked -- validate --format json` to validate this entire catalog. These read-only commands do not execute the described checks or assign IDs. For direct API checks, invoke `qar::parse_checklist` in a Rust integration test with the example input. An item's `parent` is a zero-based index into that document's returned vector, not a permanent case ID. `None` means a case; `Some(index)` means a nested step.

## Contents

- [Checklist discovery](parser/discovery.md)
- [Source ranges and preservation](parser/source-preservation.md)
- [Identity comments and diagnostics](parser/identity.md)
- [ID source editing](parser/editing.md)
- [ID allocation](cli/allocation.md)
- [Catalog discovery and validation](catalog/loading.md)
- [Local Git reads](catalog/git-reading.md)
- [In-memory runs/results](runs/model.md)
- [Live run updates](runs/live-updates.md)
- [Validation CLI](cli/validation.md)
- [Initialization and configuration](cli/initialization.md)
- [Local service foundation](service/foundation.md)

These documents intentionally mix prose, ordinary lists, inline code, comments, fenced examples, and real checklists. Fenced examples are inputs to individual checks, not additional catalog cases. This README contains no actual test checkboxes.

The catalog is separate from `tests/fixtures/checklists/`, whose `.expected` files drive automated regression checks. Adding a catalog case does not automatically add an automated test today. Keep intentionally invalid future publication samples in fenced examples or automated fixtures, rather than as active catalog metadata.
