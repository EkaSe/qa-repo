# Read-only validation CLI

Run commands from the repository root. See the [CLI contract](../../docs/cli.md) for output fields and the [catalog instructions](../README.md). For negative tests, create a temporary repository instead of corrupting this catalog.

## Both output formats

- [ ] Validate this catalog in human-readable form
  - [ ] Run `cargo run --locked -- validate --managed-dir cases`.
  - [ ] Verify exit code 0 and a summary containing file, case, and unassigned counts.
  - [ ] Verify catalog files are unchanged and no IDs were assigned.

- [ ] Validate this catalog with machine-readable output
  - [ ] Run `cargo run --locked -- validate --format json` and parse stdout as JSON.
  - [ ] Verify schema_version is 1, status is valid, and scope is managed_directory.
  - [ ] Verify summary counts match the human-readable command and both error arrays are empty.

  Cargo may print build messages on stderr. They are separate from the executable's report.

## Diagnostics and failures

- [ ] Return validation diagnostics in both formats
  - [ ] Create a temporary managed catalog with duplicate numeric IDs across files and malformed metadata.
  - [ ] Run validation with each output format and verify exit code 1.
  - [ ] Verify diagnostics include paths and source locations; cross-file duplicates include the first occurrence.

- [ ] Distinguish load and usage failures from invalid content
  - [ ] Validate a missing managed directory and verify exit code 2.
  - [ ] Repeat with JSON output and verify status error, null summary, and an io_error entry.
  - [ ] Supply an unknown option with `--format json`; verify valid JSON with usage_error and exit code 2.

These commands validate current local content only. They do not execute tests, check permanent deleted-ID reservations, validate a selected subset, or publish Git content.
