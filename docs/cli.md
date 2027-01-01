# CLI reference

## Local user identity

`qar config identity` shows the current identity; add `--name NAME --email EMAIL [--kind human|automation|agent]` to configure it. Default kind is human. `--from-git` copies missing name/email from Git's effective configuration in the current directory, preserving existing qar values; explicit flags replace individual fields. `--format human|json` is supported. No settings are silently copied during writes.

The user file is `%APPDATA%/qar/config.toml` on Windows or `$XDG_CONFIG_HOME/qar/config.toml` (default `~/.config/qar/config.toml`) elsewhere. Absolute `QAR_CONFIG_FILE` overrides the path, including for CI/tests. TOML contains `version = 1` and `[user]` with `name`, `email`, and `kind`. Invalid configuration is rejected without rewriting it. This file is separate from repository `qar.toml` and contains no credentials.

Local result writes require configured identity. Missing identity returns `identity_not_configured` with setup instructions. Invalid settings also reject writes. Reading, closure and export need no identity. Each write rereads configuration and retains a copy of the writer.

Every saved result has `attribution: {writer: {name, email, kind}, updated_at, source: "self_declared"}`. The timestamp is UTC with microsecond precision. Each successful write replaces attribution, including comment edits and resets. Conflicts and closure preserve it. Local attribution gives no evidence about the exact wording executed.

## Standalone execution

```text
qar run create [--name NAME]
qar run list [--state open|closed]
qar run include RUN ID
qar run exclude RUN ID
qar run cases RUN [--id ID] [--status STATUS] [--file MANAGED_RELATIVE_PATH]
qar run view RUN --format json
qar result record RUN ID --status STATUS --execution-source SOURCE [--details-file PATH]
qar result import-junit RUN --report FILE.xml [--dry-run]
qar result overwrite RUN ID --expected-revision REV --status STATUS --execution-source SOURCE [--details-file PATH]
qar result set-status RUN ID --expected-revision REV --status STATUS --execution-source SOURCE
qar result comment RUN ID --expected-revision REV --comment TEXT
qar result comment RUN ID --expected-revision REV --clear
qar result reset RUN ID --expected-revision REV
qar run inspect-git RUN
qar run bind-commit RUN --commit HASH --expected-binding-revision REV
qar run close RUN [--expected-binding-revision REV]
```

All commands accept `--repo-root PATH` and `--format human|json` after positionals. Run arguments are UUIDs, and case IDs are decimal strings. The CLI discovers the checkout from the current directory or the supplied path. Creation reads the saved working files from the configured managed directory (default `cases/`) and requires complete assigned-ID validation. It includes saved uncommitted changes. Each successful create captures the current IDs, opening-line labels and original paths in `.qar/runs.db`. It never assigns IDs or edits Markdown. Existing runs use their stored membership even when the working catalog changes or is unavailable.

List returns newest first. Case filters combine by intersection and select existing membership. `--file` matches the exact original path with slash separators. It does not follow a moved file. A query with no matches returns an empty list. `not_run` includes absent and reset results. An absent result is JSON `null`; a reset result retains its record and revision. Case queries use metadata only. Read current checklist instructions in the working files by ID.

`run view` reads a JSON array of case IDs from stdin. It returns progress and every member's compact status, revision and execution source, with full result details and attribution only for the requested IDs. The response also includes `execution_sources`, whose `manual`, `automation`, and `agent` counts cover the latest outcomes across the whole run. The summary, rows and counts come from one read transaction. Use an empty array for compact results only.

`run include` and `run exclude` explicitly change membership in an open run and return its updated summary. Repeating the same inclusion choice is safe. Adding a new ID requires a unique saved target across the complete managed catalog. Unrelated placeholders and duplicate IDs are allowed; acquisition errors and metadata that could hide an ID reject inclusion. Restoring an excluded member requires no source files and preserves its original metadata and result. Exclusion retains results while open but rejects further result writes, including JUnit imports. `run cases` and `run view` include retained excluded members with `included: false`; ordinary members have `included: true`. Progress and source counts cover included cases only. Closing permanently deletes excluded members and their results. Membership changes need no writer identity.

Run summaries contain one nullable `commit_id`, plus decimal-string `binding_revision` starting at `"0"`. Creation initializes the commit to the observed local HEAD when available, including with a dirty checkout. Legacy runs and unavailable/unborn Git sources can have a null commit. The revision is a concurrency token for updates to this reference. `run inspect-git` returns `{run, head, dirty, git_error, excluded_cases}` for advisory UI warnings. Git failures leave `head` and `dirty` null and explain the problem in `git_error`.

`run bind-commit` requires the exact current HEAD hash, a clean checkout and the observed binding revision. It replaces `commit_id` and increments that revision, preserving membership and results. Missing/stale HEAD, dirty checkout, stale revision and closure reject the write. No Git commit is created. Optional `--expected-binding-revision` guards closure against a concurrent binding change; CLI closure otherwise remains unconditional. Binding and closure require no writer identity. The commit does not establish the wording executed.

Outcomes use `passed`, `failed`, `skipped`, or `blocked` and require `manual`, `agent`, or `automation` as execution source. First write requires absence. Explicit overwrite replaces the full outcome and details. `set-status` changes the outcome and execution source of an existing result and leaves its details intact, including non-object details. Comment updates preserve status, execution source, and other JSON object fields. Absent details and explicit JSON `null` both mean no details for comment editing; clearing either leaves null details. A comment update on non-object details returns `opaque_details`. Reset keeps details, clears execution source, and advances the revision. Every successful write updates attribution from the configured identity. Closing freezes the run and its timestamp. A repeated close fails. Creation, reads, and close do not require identity.

JSON success uses stdout with `schema_version: 1`, `command`, and `result`. Writes return the UUID, case ID and updated result. Result revisions are positive decimal **strings** so a client can round-trip them exactly. Failures use the same envelope on stderr with `error.code` and `error.message`; catalog diagnostics also include `error.diagnostics` and exit 1. Other failures exit 2. Important codes include `result_exists`, `result_missing`, `revision_conflict`, `run_closed`, `unknown_run`, `unknown_case`, and `storage_busy`. A timeout or lost response calls for a fresh read before another write.

### Case attributes

`qar case attributes` reads checkout-local execution attributes without selecting a run or creating a database. The JSON result has a `cases` object keyed by decimal case ID, with boolean `automated` and `agent_executed` fields. An absent ID has both attributes off.

`qar case set-attribute ID automation|agent on|off` explicitly sets one attribute for a unique ID in the saved catalog. The JSON result contains `id`, `attribute`, and `enabled`. The command does not require writer identity. Successful outcome writes establish attributes for their sources. Later reports preserve explicit settings.

### JUnit XML results

Run `qar result import-junit RUN --report FILE.xml` against an open local run. To link a test, emit an explicit property directly under its `testcase`:

```xml
<testcase classname="Authentication" name="sign in">
  <properties>
    <property name="qar.case_id" value="17"/>
  </properties>
</testcase>
```

Tests without that property are ignored. IDs use the same positive decimal syntax as `result record`. A `failure` or `error` child records Failed, a `skipped` child records Skipped, and a mapped case without those children records Passed. The importer saves the outcome with execution source `automation` and the configured writer. Report diagnostics and output stay in the XML.

An invalid ID, duplicate mapping, unknown member, existing result (including a reset), or closed run rejects the whole import. `--dry-run` performs the same run and result checks without recording results or requiring a writer. An empty set of mapped cases records zero results. JSON success contains `run_id`, `dry_run`, `recorded`, `ignored_unmapped`, and `outcomes`, an object keyed by case ID. The input is UTF-8 JUnit XML with an unnamespaced `testsuite` or `testsuites` root. A mapped testcase with a namespaced `failure`, `error` or `skipped` element rejects the report as unsupported, including during a dry run. Limits are 32 MiB and one million XML nodes, with DTD processing disabled.

## Closed-run JSON export

Run `qar run export RUN --out FILE.json` after closing the run. The parent directory must exist. A failed export leaves the closed run available for another attempt. Use a new destination each time. If the file exists, even with identical contents, qar returns `destination_exists` and preserves it. Open runs return `run_open` without creating a file. Export reads the local database and requires neither Markdown nor a configured writer.

The archive is one UTF-8 JSON object with `format_version: 3`, `run` (the closed run summary, including the single `commit_id`), and `cases` (every member with its saved label, original path and final result). Previously exported version 1 and 2 archives remain unchanged on disk. Case order is original path, then numeric ID. An untouched member has a null result. A reset member has a revisioned `not_run` record. Outcomes retain their details, execution source, writer, and timestamps. Revisions are decimal strings, like the CLI. Repeated exports of the same closed run produce identical bytes. The JSON command response reports the run ID and output path.

Read the archive with any JSON tool, independently of qar or Git history. Store it outside the managed catalog if you commit it. The archive can contain writer emails and free-form notes. Evidence references travel as text and remain separate from any files they point to.

`qar case history ID [--exclude-run RUN]` reads local closed runs and current format-3 JSON archives directly in the configured archive directory. The JSON result has `entries` and `warnings` arrays. An entry contains `run`, the matching `member`, and `archive_path`, which is null for local-only entries. The command examines up to ten merged runs, ordered by creation time and UUID descending, after exclusions and deduplication. Conflicting copies are omitted and reported. The command reads the checkout as it exists on disk and does not create run storage.

## Catalog index

`qar catalog index [--repo-root PATH] [--format json] [--overlays]` reads the complete managed catalog for editor integration. With `--overlays`, stdin supplies the `repository_root` and `managed_directory` from the saved-file index, and a `files` object mapping exact managed-relative Markdown paths to unsaved text. qar checks the catalog location before substituting text for existing discovered files. It never writes the supplied text or reads the run database.

The version 1 response on stdout contains `command: "catalog index"` and `result` with the discovered `repository_root`, `managed_directory`, `absence_reliable`, and `files`. Each file contains a managed-relative `path`, a `sha256` of its UTF-8 text with the initial BOM removed and line endings normalized to LF, and arrays of `cases` and `diagnostics`. A case has a decimal string or null `id`, an `identity` of `assigned`, `missing`, `invalid`, or `duplicate`, and the checkbox marker `range`. Diagnostic entries carry `code`, `message`, and `range`. Positions use zero-based lines and UTF-16 character offsets.

Cases also carry the opening-line `label`, zero-based `case_index`, and nullable `comment_range` for the first identity comment. Editor actions prefer the comment range. The marker range and parser's checklist semantics retain their existing meaning.

Semantic diagnostics accompany a successful index. A malformed, misplaced, or repeated identity comment makes `absence_reliable` false because it can hide an ID. Acquisition and usage failures return a versioned `error` object on stderr with exit 2 and no partial index.

## ID allocation

`qar fix [--repo-root PATH] [--offline] [--format human|json] [--file PATH --case-index INDEX --expected-hash SHA256 [--reassign-duplicate]]`

Supply all three selection flags to assign only one missing ID. The file is managed-relative, the zero-based case index and normalized source hash come from `catalog index`. A stale hash or already assigned target fails before consuming IDs. Other placeholders remain unassigned. Complete-catalog syntax and uniqueness checks, the shared counter lock and exact-byte write guards still apply.

Add `--reassign-duplicate` with all three selection flags to replace only the selected duplicated ID. It must occur at least twice in the saved catalog. Remaining duplicates and placeholders are allowed in this mode, while other syntax errors still reject allocation. The new ID exceeds every valid catalog ID, including duplicated IDs, and the allocation high-water mark. Only the selected numeric bytes change; existing run annotations remain attached to their original ID. A stale hash or unique target consumes no numbers.

Allocation requires an initialized Git checkout. Ordinary missing-ID allocation processes the entire managed directory, preserves existing IDs and rejects invalid or duplicate metadata. The default is offline; for a repository with legacy `allocation_mode = "online"`, explicitly pass `--offline` or change the setting.

IDs are positive decimal strings assigned in path and case order, above the local high-water mark, catalog IDs, and any pending legacy seed. The counter and its lock live in the Git common directory and are shared by linked worktrees. Independent clones can allocate the same number. Each invocation supports at most 100000 missing IDs.

Allocation advances the counter before checked, byte-preserving file replacements. Failures can leave gaps and partial file changes. Inspect the diff before retrying. Success exits 0; usage, validation, storage, and source-change errors exit 2. JSON success returns `{command:"fix",report_version:1,result:{mode,assigned,changed_files,allocation?}}`, with optional allocation `{first,last,count}`.

## Initialization and configuration

```powershell
qar init
qar init --managed-dir qa/checklists --format json
qar init --repo-root C:\path\to\checkout
```

`init` requires installed Git and an existing working checkout, not a bare repository. From any subdirectory it discovers the worktree root (including linked worktrees), creates missing managed-directory components, and creates root `qar.toml`:

```toml
version = 1
managed_directory = "cases"
```

The two shown fields are required. The optional `archive_directory` field uses the same portable relative path rules and must be separate from the managed directory and `.qar`. The optional `allocation_mode = "online" | "offline"` defaults to `"offline"`. Existing online values require an explicit override when calling `fix`. Historical configs with `[local].default_branch` are still readable for explicit Git revision validation and seed reconciliation. Unknown fields, duplicate keys, unsupported versions, and malformed TOML are errors. Tracked paths are UTF-8, slash-separated, relative normal components without `.git`, parent traversal, trailing dots/spaces, Windows-reserved names/characters, or collision with root `qar.toml`. Windows CLI path separators are converted when creating configuration. This path policy does not claim complete filesystem containment.

Existing configuration is validated and preserved byte-for-byte. Repeating init with a different `--managed-dir` fails with `configuration_conflict`; edit the file explicitly instead. No source text, IDs, or Git index/refs is changed. Configuration creation uses create-new semantics to prevent overwriting another file; this is not a transactional multi-file operation. A failed draft check leaves configuration/directories in place. Concurrent readers during initial writing may need to retry; an interrupted initial write may need manual correction. No files are deleted for rollback.

After setup, init runs draft validation: exit 0 for successful checks (unassigned cases allowed), 1 for semantic diagnostics, 2 for operational/usage errors. JSON uses command `init` with the draft catalog report and an `initialization` object: `configured`, `created`, `repository_root`, `managed_directory`. Failures before catalog reporting use the normal error envelope; a catalog-load failure explicitly says configuration exists. Successful setup/checks never imply publication readiness. Only `--repo-root`, `--managed-dir`, and `--format` are accepted by init.

Validation precedence: explicit `--managed-dir` > valid root `qar.toml` > `cases/`. Invalid existing config is never silently ignored, even with an override. Without `--repo-root`, working-file validation discovers the nearest `.git` marker without invoking Git, falling back to the current directory outside Git. Explicit `--repo-root` is the caller's anchor and is not searched upward. Only root configuration is read; nested configs do not shadow it. Ordinary working-file validation remains available without installed Git and outside repositories. It never creates files/directories.

For `--revision`, config and case contents come from the same resolved commit, including in bare repositories. Uncommitted config is ignored; a missing committed config uses `cases/`. An explicit managed path still overrides valid committed config. Config must be a regular blob. The existing `read_git_catalog` library function remains explicitly path-driven; `read_configured_git_catalog` adds optional override/config/default resolution.

Config errors use `invalid_default_branch`, `invalid_configuration`, `unsupported_configuration_version`, `invalid_managed_directory`, `configuration_conflict`, or ordinary link/path/I/O codes. Git config parse/version failures use `invalid_configuration` with an explanatory message. Keep machine settings outside this file.

Run from the repository root using native Cargo:

```powershell
cargo run --locked -- validate
cargo run --locked -- validate --managed-dir cases --format json
cargo run --locked -- validate --mode publish --format json
cargo run --locked -- validate --repo-root C:\path\to\repo --managed-dir tests/catalog --format human
cargo run --locked -- --help
```

Validation defaults to discovered checkout root (current directory outside Git), configured directory or `cases`, draft mode, and human output. Quote paths containing spaces. ID assignment is a separate explicit `fix` command; no publisher is implemented.

## Draft and publish modes

Use `--revision REV` to read a local Git commit instead of working files. The installed Git CLI is required only for this option. Human output includes the resolved commit; JSON adds `validation_context.source: "git_commit"` and `validation_context.commit_id` to schema 2. Without this option the source remains `working_tree`. Git reads cannot currently be combined with `--file`. See [local Git reads](architecture.md#immutable-git-reads) for supported entries and limitations.

`--mode draft` is the default and permits missing comments or `<!-- test -->` placeholders. `--mode publish` adds a `missing_id` error for each unassigned case in scope, pointing to its placeholder or checkbox marker. Steps never require independent IDs. Malformed identities remain syntax errors rather than being relabeled as missing IDs. Existing syntax, placement, and duplicate checks apply in both modes. Neither mode edits files or allocates IDs.

For partial publish checks, only selected cases require complete IDs; unassigned context cases do not block that selection. Full publish checks require IDs in every case. Use full-directory publish validation for a required completeness gate, not a selected-only check.

Publish mode currently enforces local content rules only. It does not verify accepted Git state, online reservations, published-ID history, or historical ID reuse. These future checks must be added before claiming end-to-end publication eligibility. Empty/documentation-only catalogs remain allowed.

## Selected files

```powershell
cargo run --locked -- validate --file parser/discovery.md --file parser/identity.md --format json
```

Repeat `--file` for each existing lowercase `.md` file, using exact paths relative to the managed directory, not the repository. Empty, absolute, parent-traversing, missing/deleted, non-Markdown, and repeated paths are rejected with `invalid_selection` (exit 2). Paths are matched against discovered path spelling; Windows filesystem aliases are not silently resolved. No globbing or directory selectors are implemented.

The entire catalog is still read and parsed for identity context. Selected errors and conflicts with other files are reported; duplicate errors wholly unrelated to the selection are omitted. Malformed/misplaced/multiple metadata in unselected files blocks validation because it can hide identity context. Such diagnostics carry `context: true` and human output labels them context errors. Read/link/UTF-8 errors anywhere in the context fail the operation. This is deliberately conservative, not incremental indexing.

Selected-file summary counts include only selected files/cases. `validation_context.files` counts unselected files. Successful partial validation does not imply full-catalog validity. A duplicate is anchored to a selected occurrence even when it sorts before the other file; related locations are other occurrences, not necessarily the first in path order.

Validation is read-only and uses the library's discovery and catalog checks. Unassigned cases and empty catalogs are allowed. Passing means these local checks found no errors; it does not establish accepted Git state, allocation/history-policy validity, or publication eligibility.

## Why JSON

Human wording may change. JSON provides stable fields/codes for CI, scripts, editors, and agents; use them instead of scraping sentences. Both formats run the same checks and provide the same guarantees.

## Exit codes and streams

| Code | Meaning | Human format | JSON format |
| --- | --- | --- | --- |
| 0 | Validation passed, or help displayed | stdout | stdout |
| 1 | Catalog semantic diagnostics | stdout | stdout |
| 2 | Usage, load, or output failure | stderr for usage/load failures | JSON on stdout for usage/load failures |

Human validation output lists diagnostics followed by file, case, unassigned-case, and error counts. Cases exclude nested steps. Diagnostic paths are managed-directory-relative; locations are one-based line/column values.

JSON emits exactly one report on stdout for validation, usage, and load results. A valid `--format json` pair is honored for usage errors even if another argument is invalid. Help is plain text. A broken output stream may prevent a report; the process returns 2 and attempts to describe that failure on stderr. Cargo's own build output is on stderr and is not part of the CLI report; execute the built binary directly if you require only application output.

## JSON report version 2

Version 2 adds selected-file scope and explicit context reporting. Consumers requiring version 1 must update before using this release.

Top-level fields:

| Field | Meaning |
| --- | --- |
| schema_version | Integer `2`; breaking report changes require a new version |
| command | `validate` or `init` |
| scope | `managed_directory` or `selected_files`; never implies publication validation |
| mode | `draft` or `publish`; null for an invalid mode argument |
| selected_files | Sorted managed-relative selected paths, or null for a full-directory report |
| validation_context | Source `working_tree` or `git_commit`, number of unselected files read, and `commit_id` for Git; available after successful loading |
| status | `valid`, `invalid` (semantic diagnostics), or `error` (usage/load failure) |
| summary | `files`, `cases`, `unassigned_cases`; null if loading failed or arguments were invalid |
| diagnostics | Array of blocking semantic diagnostics |
| errors | Array of usage/load errors; empty after a complete load |

Each diagnostic contains `code`, `severity` (`error`), `message`, `location`, `related_locations`, and `context`. Codes are `malformed_metadata`, `misplaced_metadata`, `multiple_metadata`, `duplicate_id`, and `missing_id`. Cross-file duplicates provide another occurrence as a related location. Consumers should use codes rather than compare message text.

Each location contains:

- `path`: managed-directory-relative path with `/` separators.
- `path_scope`: `managed_directory`.
- `byte_range`: zero-based UTF-8 byte offsets, with an exclusive end.
- `line` and `column`: one-based; columns count Unicode scalar values, not UTF-8 bytes, UTF-16 units, or screen cells. A tab counts as one scalar. LF, CRLF, and bare CR delimit lines.

Usage/load errors contain `code`, `message`, `path`, and `path_scope`. Path and scope are null for usage errors. Most load-error paths use native filesystem spelling and `filesystem` scope; invalid selections use the caller-supplied managed-relative path and `managed_directory` scope. Codes include `usage_error`, `invalid_managed_directory`, `invalid_selection`, `link_or_reparse_point`, `unsupported_file_type`, `not_directory`, and `io_error`. OS-generated I/O messages are platform-specific. Non-Unicode filenames may be displayed lossily; byte ranges always refer to original UTF-8 document content.

Git load errors have null path/scope and use `git_not_found`, `git_process_io`, `invalid_repository`, `invalid_revision`, `invalid_managed_directory`, `unsupported_git_entry`, `git_invalid_utf8`, `git_invalid_output`, `git_partial_clone_unsupported`, or `git_command_failed`. No fallback to working files occurs.

Test commands and extensible fixtures are documented in [development](development.md#checks-and-fixtures).

Offline counter v2 reads and upgrades v1 and reconciles legacy `qar-local.json` once.
