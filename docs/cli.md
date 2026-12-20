# Repository setup and validation CLI

## Local user identity

`qar config identity` shows the current identity; add `--name NAME --email EMAIL [--kind human|automation|agent]` to configure it. Default kind is human. `--from-git` copies missing name/email from Git's effective configuration in the current directory, preserving existing qar values; explicit flags replace individual fields. `--format human|json` is supported. No settings are silently copied during writes.

The user file is `%APPDATA%/qar/config.toml` on Windows or `$XDG_CONFIG_HOME/qar/config.toml` (default `~/.config/qar/config.toml`) elsewhere. Absolute `QAR_CONFIG_FILE` overrides the path, including for CI/tests. TOML contains `version = 1` and `[user]` with `name`, `email`, and `kind`. Invalid configuration is rejected without rewriting it. This file is separate from repository `qar.toml` and contains no credentials.

Local CLI/browser result writes require configured identity. The viewer uses its process configuration. Missing identity returns `identity_not_configured` with setup instructions (HTTP 400); invalid settings also reject writes. Reading, closure and export need no identity. Configuration is reread for each write; old annotations retain their snapshots. Programmatic legacy model operations may still create unattributed fixtures/results explicitly.

Result metadata is optional `attribution: {writer: {name, email, kind}, updated_at, source: "self_declared"}`. Timestamp is UTC with microsecond precision. Every successful replacement, including comment edits/resets, replaces attribution; conflicts and closure preserve it. Hover the viewer's status control/cell for authorship. Archive export preserves original author metadata. Local write time/identity does not prove case wording was executed.

## Standalone runs and export

```text
qar local run create --repo-root PATH --out DIR [--branch NAME | --revision REV]
qar local run show DIR
qar local result record DIR CASE_ID --status passed --execution-source manual
qar local result overwrite DIR CASE_ID --expected-revision 1 --status failed --execution-source automation
qar local run close DIR
qar local run export DIR --out DESTINATION
```

Local storage/state commands operate directly on run directories; start/open/serve run a temporary localhost viewer. Creation resolves a local branch/revision once and completely validates its committed configuration/catalog. No acceptance step or older-valid fallback exists locally. Legacy acceptance metadata remains only for allocation seed compatibility. Execution version stays unknown. Results accept --details-file; commands accept --format human|json. `local run show --format json` returns the portable bundle. Keep run directories outside the configured managed catalog. Source bytes and existing run identity/state survive export.

An explicit `--execution-source manual|agent|automation` is required on standalone CLI `record` and `overwrite` for `passed`, `failed`, `skipped`, or `blocked`, including an overwrite with the same status. Missing or invalid values fail before any mutation. Existing callers that write outcomes will need to pass the flag. A `--status not_run` reset clears the source and rejects the flag. Use the existing viewer comment edit to change only a comment, including on a legacy result with unknown source.

Portable v1–6 disk layout is `run.json` plus `documents/<sha256>.md`. The manifest has `format_version`, `id`, `commit_id`, optional `origin_commit_id` and `source_branch`, `managed_directory`, `index_version`, UTC `created_at`/nullable `closed_at`, documents (`path`, `hash`), complete case ranges, and current results (`case_id`, `status`, `details`, `revision`, `execution_version: "unknown"`, optional `attribution` and `execution_source`). Attribution requires v2 or newer. A write with `execution_source` upgrades the manifest to v6. Legacy execution sources stay unknown. Service-authenticated/imported actor metadata requires v5. Optional nonempty single-line `name` labels require v3 or newer; names need not be unique. Legacy writers remain unknown, and reads/closure never backfill them. New attributed writes upgrade to at least v2. Optional relative `source_branch` requires v4 and remains descriptive provenance; absent means unknown. Existing reads never infer it. The format retains legacy actor metadata from older archives.

A differing export destination requires an interactive warning and typing `replace`. Noninteractive calls fail with `confirmation_required`; after reviewing the printed destination fingerprint, `--confirm-replace HASH` explicitly confirms that version. Both paths recheck under the file lock, returning `destination_changed` on stale intent. Identical exports are no-ops. Destination directories containing unrelated entries or corrupt archives are refused. Replacement changes the logical run in full, without merging or changing its source run; old unreferenced blobs may remain. A held lock gives `local_busy`. Invalid archives/acceptance metadata are rejected before execution. These are trusted-local files, not a general multi-writer synchronization protocol.

### Local convenience commands

`qar local start [--name NAME] [--out DIR]` always creates a new run and opens its browser UI. Default output is `<checkout>/.qar/runs/<run-id>/`; add only the targeted Git-ignore entry, preserving existing content. Optional names are manifest display labels. Source selection follows the [local workflow](product.md#local-run-workflow).

`qar local list` discovers runs in the current checkout's default store and shows name, creation date, progress, and state. `qar local open` offers Resume or New run; `qar local open DIR` opens an explicit directory independently of repository discovery. Initial listing does not index custom output directories globally. Browser closure/export controls reuse existing run operations.

Start/list and interactive open accept --repo-root PATH (default: discover from the current directory). Start always creates a new run, supports mutually exclusive --branch/--revision, and requires local identity. No acceptance flags or prompts remain. Explicit open DIR needs neither Git nor identity, preserves saved data, and permits closed-run viewing. Local source precedence and configuration are documented below.

Start/open use `--no-browser` for headless operation and `--format human|json`. Both remain in the foreground until Ctrl+C. JSON emits one startup object `{id,name,path,commit_id,state,url}`; interactive open without a directory requires a terminal/human format. Browser-launch failure leaves the printed URL usable. If viewer startup fails after creation, the error identifies the saved run directory. Stopping the helper never closes/deletes the run.

List JSON is `{runs,warnings}`; each run has `id`, nullable `name`, `path`, UTC `created_at`, `state`, `case_count`, `completed`, and `counts` ordered passed/failed/skipped/blocked/not-run. Completed counts any non-not-run status. Reads load manifests only; busy, damaged, or mismatched UUID directories produce warnings. Other entries are ignored. Order is newest creation time then descending UUID; listing is not a frozen snapshot across runs.

### Read-only viewer

```text
qar local run view RUN_DIR --out run.html
```

Open the generated entry file in a browser and keep its sibling `qar-view-UUID/` folder with it when moving/sharing. The file chooser navigates one sandboxed frame, loading only the selected document page. Markdown remains continuous in the center, with ID/status columns on the left and one-line comments on the right; hover a comment for full JSON details. A compact run-wide bar shows passed in green, failed in red, and skipped/blocked/not-run in grey; its tooltip gives the breakdown. Drag column borders (or focus a separator and use arrow keys/Home/End) to resize. IDs are hidden by default; Show IDs in the cog menu at the far right of the column header reveals/restores the ID column. Layout choices carry across files while the page remains open. Hover/focus on metadata highlights its matching cells without highlighting Markdown. Export still reads the complete run once; inactive sources are not embedded in the entry page. Regenerate under a new filename for updates. No running server or frontend installation is needed. Small embedded scripts handle selection/alignment without API calls or result writes. Raw HTML is shown as text, comments hidden, images reduced to alt text, and relative/unsafe links disabled. Output must be new, outside the local run directory, and have an existing parent. JSON output is `{id,file}`; `--confirm-replace` does not apply. Pages contain source/results, so share them with the same care as an archive.

### Interactive viewer

```text
qar local run serve RUN_DIR
```

`serve` starts a temporary loopback HTTP server for one directory, prints its URL, and runs until Ctrl+C/SIGTERM; set `QAR_LOCAL_LISTEN_ADDR` to a numeric loopback IP:port if needed (default `127.0.0.1:0`, an available port). Offline `view --out` remains read-only.

Pass/fail buttons and the skipped/blocked dropdown save immediately. Comments save on blur once a status is selected. These actions replace existing results against the observed revision; unchanged values are no-ops. Selecting Not run resets the status, keeps comment/details, and restores the pass/fail shortcuts. The small ✕ beside the comment discards its unsaved draft. Conflicts/uncertain delivery retain the draft and expose Review: inspect the latest JSON, then Use latest (discard draft) or explicitly Replace with my draft. Other JSON object fields survive comment edits; opaque details remain unchanged. Closed runs disable writes. Unsaved drafts block file changes/Refresh until saved or discarded. Live updates and manual Refresh update current-file annotations and the overview without reloading Markdown. Reload the workspace after archive replacement or helper restart. Source editing is not implemented. Revisions beyond JavaScript's safe integer range are read-only in the browser; CLI writes support signed 64-bit revisions.

The viewer uses `/ui/local/{run}`, `GET .../state`, `GET .../document/{index}`, and `GET/POST .../case/{id}`. State returns file paths, closure and aggregate counts without source bodies; document reads acquire only the selected source and case/results slice. POST takes `{status,details?,expected_revision?}`; omitted/null revision means first write. The page supplies a per-process `X-Qar-Token`; mutations also require exact same-origin Origin and JSON. All routes verify the numeric Host and reject cross-site requests. No CORS/public access is enabled. Errors include stale/duplicate results, closed runs, unavailable sources, and local lock contention; no mutation is automatically retried.

`GET .../updates?document=N` returns `{counts,closed,document_hash,results}` without Markdown, source maps, or other files' result details. Indices match the initial file list. Omitting `document` returns counts/closure only (`document_hash:null`, `results:[]`); an invalid index gives 404, invalid query syntax gives 400. A single locked manifest supplies counts and results. Counts use the existing `[passed,failed,skipped,blocked,not_run]` order.

`GET .../events` upgrades to WebSocket with the exact viewer Origin and `Sec-WebSocket-Protocol: qar-live, TOKEN`, where TOKEN is the page's per-process request token; only `qar-live` is negotiated back. The server sends only `{"type":"resync"}` hints, never comments or result payloads. Clients reread `/updates` on connection/reconnect and hints. No replay cursor or event revision exists; results retain their own revisions. Server capacity is bounded and returns 503 `live_capacity` when full. Only ping/pong/close input is accepted; mutations remain HTTP. Clean rows update in place while conflicting drafts require Review. Source-hash changes disable editing until reload. Stop/restart rotates the request token; reload the workspace afterward. Direct run-file editing and replacing an executing local run directory are unsupported.

## Creation source contract

```toml
# In version = 1 root qar.toml
[local]
default_branch = "main"
```

```text
qar local start [--branch NAME | --revision REV]
qar local run create --repo-root PATH --out PATH [--branch NAME | --revision REV]
```

Local precedence is explicit selector, then checkout `[local].default_branch`, then an error with setup instructions. Reject both flags together. `--branch NAME` accepts a relative local branch name (for example `main` or `feature/checklists`), resolved only as `refs/heads/NAME`; tags or remote-tracking refs cannot satisfy it. Use `--revision` for other supported locally readable revisions. No network, HEAD fallback, persistent command override, or first-acceptance prompt. After pinning the source, read its committed config for managed-path validation; do not use its local default to select again.

The complete source must pass publish validation before creation. Success reports the resolved commit, branch when applicable, and relevant excluded working changes. Existing run directories are independent of Git. Legacy acceptance metadata is read solely as an allocation counter seed.

## ID allocation

`qar fix [--repo-root PATH] [--offline] [--format human|json]`

Allocation requires an initialized Git checkout. It processes the entire managed directory and preserves existing IDs. Invalid or duplicate metadata prevents allocation. The default is offline; for a repository with legacy `allocation_mode = "online"`, explicitly pass `--offline` or change the setting.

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

There are two required fields, optional `allocation_mode = "online" | "offline"` (default `"offline"`; existing online values require an explicit override when calling `fix`), and optional `[local]` / `default_branch` for standalone creation; unknown fields, duplicate keys, unsupported versions, and malformed TOML are errors. Tracked paths are UTF-8, slash-separated, relative normal components without `.git`, parent traversal, trailing dots/spaces, Windows-reserved names/characters, or collision with root `qar.toml`. Windows CLI path separators are converted when creating configuration. This stricter config-path policy does not claim complete filesystem containment.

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

Publish mode currently enforces local content rules only. It does not verify accepted Git state, online reservations, published-ID history, or the configured reuse policy. These future checks must be added before claiming end-to-end publication eligibility. Empty/documentation-only catalogs remain allowed.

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

## Proposed standalone execution commands

The current CLI supports an initial agent-assisted trial. The commands in the proposed column are candidates for review.

| Need | Current CLI | Proposed increment |
| --- | --- | --- |
| Discover open runs | `qar local list --repo-root PATH --format json` already emits the name, UUID, path, source, state and progress, newest first. It discovers UUID directories under that checkout's `.qar/runs`. Use a known path for custom locations. | Keep the current listing. Filter open runs in the caller. |
| Select outstanding work | `qar local run show DIR --format json` returns the complete portable bundle. Join its manifest cases and results and filter in the caller. | `qar local case list DIR [--file PATH \| --directory PATH \| --id ID] [--status STATUS] --format json`. Return metadata and current revisions without reading Markdown bodies. |
| Read context and review a conflict | Read the matching saved document in `sources` by its hash and use the case's UTF-8 byte range. | `qar local case show DIR ID --format json` returns the full saved document for that case, its byte span, and the current result. Fetch linked context with the full bundle when needed. |
| Submit a result | `local result record` is first-write only. `overwrite` requires `--expected-revision`. Both accept `--details-file` and require `--execution-source` for outcomes. | Add optional `--expect-run UUID`. |
| Interpret failures | The CLI writes text to stderr and exits 2. Domain errors already have codes internally. | For these query/write commands in JSON mode, keep stdout for success and emit one structured error on stderr. Preserve exit 2. |
| Keep evidence | `details` already carries structured notes. Export preserves the JSON value. | Use references in `details`. Defer attaching or copying evidence files into the archive. |

Filters select views of existing membership. File and directory paths are relative to the run's managed root. Directory matches use complete path components. The single path or ID selector can be combined with a status. `--status not_run` includes both absent and explicitly reset results. Preserve this distinction in the response. A valid filter with no matches returns an empty list. A direct show of an unknown ID returns `unknown_case`. Read the manifest under the existing lock. A focused show verifies the selected saved blob, using the same scoped reader as the viewer or an adaptation that chooses by case ID under one lock.

Illustrative response to `qar local case list RUN --directory auth --status not_run --format json`

```json
{"run_id":"20a12cda-f43c-44f1-907a-07a82fe0600c","state":"open","cases":[
  {"id":"41","document_path":"auth/sign-in.md","status":"not_run","revision":null},
  {"id":"42","document_path":"auth/sign-in.md","status":"not_run","revision":3}
]}
```

A missing revision means a first write is possible. Revision 3 indicates a reset result already exists. The default agent policy skips it unless the user asks to rerun reset cases.

Illustrative response to `qar local case show RUN 41 --format json`

```json
{"run_id":"20a12cda-f43c-44f1-907a-07a82fe0600c","state":"open",
 "case":{"id":"41","document_path":"auth/sign-in.md","source_start":33,"source_end":80},
 "source":"# Sign-in\n\nUse the test tenant.\n\n- [ ] Sign in successfully <!-- test id=41 -->\n",
 "result":null}
```

Proposed submit command

```text
qar local result record RUN 41 --expect-run 20a12cda-f43c-44f1-907a-07a82fe0600c --status failed --execution-source agent --details-file result.json --format json
```

```json
{"comment":"Valid staging credentials returned HTTP 500.",
 "expected":"The test account reaches the home page.",
 "actual":"The sign-in request returned HTTP 500.",
 "steps":["Open staging sign-in","Submit the assigned test account"],
 "evidence":[{"kind":"screenshot","ref":"evidence/sign-in-41.png"}]}
```

qar can keep the details schema open. Define the example relative to an agreed evidence directory and record its location in the execution handoff. Archive export carries the reference text. The referenced file travels separately. Keep secrets and sensitive account data out of evidence and notes.

A proposed rejection returns `{"code":"result_exists","message":"Result already exists at revision 1; explicit overwrite is required"}` on stderr. Use stable codes for revision conflicts, a closed run, lock contention, a replaced run and invalid input. A lock rejection can be retried after a fresh read confirms the same run and eligible result. A timeout or lost output calls for reconciliation, including rereading the saved result. Treat an already-present matching result as observed state and do not infer who wrote it from equality. No automatic overwrite follows a conflict. For a specifically authorized rerun of an explicitly reset case, reread, require the matching run UUID and submit an overwrite using the observed revision.

Check `--expect-run` inside the same directory lock as the write, using the run identity guard already available to the viewer. This closes the race between a CLI read and directory replacement. Rechecking before executing reduces overlap. It cannot reserve an application action, so coordinate case or account ownership with the human tester when actions cannot safely run twice. Defer work claiming and batch writes until the single-case workflow shows a concrete need.
