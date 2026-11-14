# Read-only validation CLI

Run commands from the repository root. See the [CLI contract](../../docs/cli.md) for output fields and the [catalog instructions](../README.md). For negative tests, create a temporary repository instead of corrupting this catalog.

## Both output formats

- [ ] Validate this catalog in human-readable form <!-- test id=13 -->
  - [ ] Run `cargo run --locked -- validate --managed-dir cases`.
  - [ ] Verify exit code 0 and a summary containing file, case, and unassigned counts.
  - [ ] Verify catalog files are unchanged and no IDs were assigned.

- [ ] Validate this catalog with machine-readable output <!-- test id=14 -->
  - [ ] Run `cargo run --locked -- validate --format json` and parse stdout as JSON.
  - [ ] Verify schema_version is 2, status is valid, and scope is managed_directory.
  - [ ] Verify summary counts match the human-readable command and both error arrays are empty.

  Cargo may print build messages on stderr. They are separate from the executable's report.

## Diagnostics and failures

- [ ] Return validation diagnostics in both formats <!-- test id=15 -->
  - [ ] Create a temporary managed catalog with duplicate numeric IDs across files and malformed metadata.
  - [ ] Run validation with each output format and verify exit code 1.
  - [ ] Verify diagnostics include paths and source locations; cross-file duplicates include the first occurrence.

- [ ] Distinguish load and usage failures from invalid content <!-- test id=16 -->
  - [ ] Validate a missing managed directory and verify exit code 2.
  - [ ] Repeat with JSON output and verify status error, null summary, and an io_error entry.
  - [ ] Supply an unknown option with `--format json`; verify valid JSON with usage_error and exit code 2.

## Selection and completeness

- [ ] Report selected-file scope without claiming whole-catalog validity <!-- test id=17 -->
  - [ ] Run `cargo run --locked -- validate --file parser/discovery.md --format json`.
  - [ ] Verify scope is selected_files and summary counts include only that document.
  - [ ] Verify validation_context reports the unselected documents read for identity context.

- [ ] Distinguish draft content from locally publish-ready content <!-- test id=18 -->
  - [ ] Validate a temporary catalog containing a numeric-ID case, a placeholder, a case without a comment, and a nested step.
  - [ ] Verify draft mode permits all unassigned cases.
  - [ ] Verify publish mode returns missing_id errors only for the two unassigned cases, not the step.
  - [ ] Verify syntax and duplicate errors remain errors in either mode and no files change.

These commands validate current local content only. They do not execute tests, check ID allocation/history policies, or publish Git content. Selected publish validation requires complete IDs only within its selected scope.
