# Validation CLI

Run from the repository root using native Cargo:

```powershell
cargo run --locked -- validate
cargo run --locked -- validate --managed-dir cases --format json
cargo run --locked -- validate --repo-root C:\path\to\repo --managed-dir tests/catalog --format human
cargo run --locked -- --help
```

The command defaults to repository root `.` (the current working directory), managed directory `cases`, and human-readable output. Quote paths containing spaces. Only the full-directory `validate` command exists. There is no configuration-file loader, selected-file option, ID allocator, or publisher.

Validation is read-only and uses the library's discovery and catalog checks. Unassigned cases and empty catalogs are allowed. Passing means these local checks found no errors; it does not establish accepted Git state, allocation/history-policy validity, or publication eligibility.

## Why JSON

Human output is intended for reading in a terminal and may change wording. JSON is for CI, scripts, editor integrations, and AI agents: consumers can use explicit diagnostic codes and fields rather than scrape sentences. Both formats use the same catalog checks and exit codes. JSON does not add validation guarantees.

`serde_json` performs serialization and escaping, including paths and messages. CLI reporting is separate from domain types; the library does not need serialization derives or depend on the CLI format.

## Exit codes and streams

| Code | Meaning | Human format | JSON format |
| --- | --- | --- | --- |
| 0 | Validation passed, or help displayed | stdout | stdout |
| 1 | Catalog semantic diagnostics | stdout | stdout |
| 2 | Usage, load, or output failure | stderr for usage/load failures | JSON on stdout for usage/load failures |

Human validation output lists diagnostics followed by file, case, unassigned-case, and error counts. Cases exclude nested steps. Diagnostic paths are managed-directory-relative; locations are one-based line/column values.

JSON emits exactly one report on stdout for validation, usage, and load results. A valid `--format json` pair is honored for usage errors even if another argument is invalid. Help is plain text. A broken output stream may prevent a report; the process returns 2 and attempts to describe that failure on stderr. Cargo's own build output is on stderr and is not part of the CLI report; execute the built binary directly if you require only application output.

## JSON report version 1

Top-level fields:

| Field | Meaning |
| --- | --- |
| schema_version | Integer `1`; breaking report changes require a new version |
| command | `validate` |
| scope | `managed_directory`; never implies selected-file or publication validation |
| status | `valid`, `invalid` (semantic diagnostics), or `error` (usage/load failure) |
| summary | `files`, `cases`, `unassigned_cases`; null if loading failed or arguments were invalid |
| diagnostics | Array of blocking semantic diagnostics |
| errors | Array of usage/load errors; empty after a complete load |

Each diagnostic contains `code`, `severity` (`error`), `message`, `location`, and `related_locations`. Codes are `malformed_metadata`, `misplaced_metadata`, `multiple_metadata`, and `duplicate_id`. Cross-file duplicates provide the first occurrence as a related location. Consumers should use codes rather than compare message text.

Each location contains:

- `path`: managed-directory-relative path with `/` separators.
- `path_scope`: `managed_directory`.
- `byte_range`: zero-based UTF-8 byte offsets, with an exclusive end.
- `line` and `column`: one-based; columns count Unicode scalar values, not UTF-8 bytes, UTF-16 units, or screen cells. A tab counts as one scalar. LF, CRLF, and bare CR delimit lines.

Usage/load errors contain `code`, `message`, `path`, and `path_scope`. Path and scope are null for usage errors; load-error paths use native filesystem spelling and `filesystem` scope. Codes are `usage_error`, `invalid_managed_directory`, `link_or_reparse_point`, `unsupported_file_type`, `not_directory`, and `io_error`. OS-generated I/O messages are platform-specific. Non-Unicode filenames may be displayed lossily; byte ranges always refer to original UTF-8 document content.

## Tests and extension

`tests/cli.rs` launches the actual executable, verifies both output formats and exit codes, checks JSON decoding, Unicode columns, CRLF offsets, related duplicate locations, argument errors, and unchanged source. Library fixture sets remain independently extensible.

CI runs both CLI formats against this repository's `cases/` directory on Windows and Linux. The initial workflow for commit 426133b succeeded; later changes require fresh CI results.
