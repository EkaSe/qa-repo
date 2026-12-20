# Repository setup and validation CLI

## Local service

`qar serve` takes no arguments; use `qar serve --help` for usage. Set `DATABASE_URL` to an existing PostgreSQL database and optionally `QAR_LISTEN_ADDR` (default `127.0.0.1:8080`). Numeric loopback addresses only; public/wildcard binds are rejected. Configuration/connection/migration/bind/runtime errors return exit 2 with redacted stage codes on stderr. A clean Ctrl+C shutdown returns 0; Unix also handles SIGTERM. The service does not use the validation JSON report format.

The listener is served only after successful pool creation and embedded migration verification. `GET /health/live` returns `{"status":"alive"}` (200); `GET /health/ready` returns `{"status":"ready"}` (200) after a DB probe, or `{"status":"not_ready","code":"database_unavailable"}` (503). Live checks require no DB query; readiness has a two-second deadline. These are operational probes, not project/catalog acceptance. See [native setup and DB tests](development.md#local-postgresql-service).

## Local project and run pilot

Local service registration identifies a repository by its Git common directory. Creation reads the configured local branch or explicit revision, resolves once and publish-validates the complete committed catalog. It never uses an accepted pointer or an older stored catalog as fallback. Remote projects use the acquisition contract below.

```text
qar project register --repo-root PATH --branch main
qar project show PROJECT_ID
qar run create PROJECT_ID
qar run show PROJECT_ID RUN_ID
qar run list PROJECT_ID --limit 20
qar result record PROJECT_ID RUN_ID CASE_ID --status passed
qar result overwrite PROJECT_ID RUN_ID CASE_ID --expected-revision 1 --status failed
qar run close PROJECT_ID RUN_ID
```

These commands accept `--service http://127.0.0.1:8080` and `--format human|json` (human by default). Service precedence is explicit option, `QAR_SERVICE_URL`, then that default. Only numeric loopback HTTP origins are supported: no credentials, URL paths, redirects, proxies, TLS, or automatic retries. Commands call HTTP, never PostgreSQL. Success returns exit 0; usage, connection, and service errors return exit 2 on stderr. JSON mode prints the successful response as JSON; errors currently remain text. `run show` human output includes complete saved Markdown; `run create` prints its IDs, commit, and case count. Project human output currently uses readable JSON.

Local registration requires an explicit checkout path and branch visible to the service on the same machine. A canonical Git common directory makes repeated registration and linked worktrees converge; conflicting branch settings return settings_conflict. Separate clones use explicit remote registration/association below. Local creation reads the selected commit and its committed configuration without fetching.

Run creation includes the whole publish-valid catalog from the configured branch or explicit revision. Concurrent creators share an identical stored catalog, but each request creates a distinct run. Fresh creation still requires source access and validation; only saved run reads/resume/export are Git-independent. Project show returns configured metadata without Git inspection. After a lost response, inspect run list/show before retrying; creation idempotency remains deferred. Source editing is future work.

| HTTP method/path | Request | Success |
| --- | --- | --- |
| `POST /api/projects` | `{"repository_path":"...","published_branch":"main"}` | 200 project with UUID, local identity/path, branch and source revision |
| `GET /api/projects/{project}` | None | 200 `{project}` |
| `POST /api/projects/{project}/runs` | `{}` or `{"revision":"REV"}` | 201 run snapshot |
| `GET /api/projects/{project}/runs/{run}` | None | 200 saved run snapshot |
| `GET /api/projects/{project}/runs?limit=20&before=RUN_ID` | Optional pagination query | 200 summary page |
| `POST /api/projects/{project}/runs/{run}/results/{case}` | `{"status":"passed","details":...}` | 201 first result, revision 1 |
| `PUT /api/projects/{project}/runs/{run}/results/{case}` | `{"status":"failed","expected_revision":1,"details":...}` | 200 replacement result |
| `POST /api/projects/{project}/runs/{run}/close` | `{}` | 200 closed run snapshot |

Mutation requests require `application/json`; unknown fields are rejected. Run responses include `id`, `project_id`, `starting_catalog_id`, `commit_id`, optional `origin_commit_id` and `source_branch`, `managed_directory`, `index_version`, `created_at` (UTC), `documents` (`path`, `document_version_id`, complete `source`), and `cases` (`id`, `document_path`, `source_start`, `source_end`). Offsets are UTF-8 bytes with exclusive ends into the matching saved document. JSON escapes control characters without changing source. Database DTOs differ from the portable format below.

Application errors use `{code,message}`: 400 invalid JSON/UUID, 404 unknown or cross-project run, 409 source/settings conflicts, 422 Git/catalog rejection, 503 storage failure. Framework routing/body-size failures may use their own response format; OpenAPI generation remains deferred. Browser Origin headers are rejected for the pilot API; token mode supports authenticated CLI clients; public hosting and browser sign-in remain excluded.

## Remote project settings

```text
qar project register --remote https://host/team/repo.git --branch main
qar project register --remote git@host:team/repo.git --branch main --project EXISTING_PROJECT_UUID
qar project show PROJECT_UUID
```

Set an absolute QAR_GIT_CACHE_DIR on the service first. POST /api/projects/remote takes {repository_url, published_branch, project_id?} and returns project metadata. Remote projects have a repository_url; repository_key/path are null for new remote registrations and retained as legacy metadata for explicit associations. Exact URL strings are unique; registration repeats converge only when the branch also matches. URL aliases and branch/source replacement are unsupported. --remote and --repo-root are mutually exclusive; --project applies only to remote registration. No Git access or checkout is required for new registration, and no cache is created yet.

Use --project explicitly for an existing pilot project; registration never guesses which checkout represents a URL. Association preserves UUID/history and reconciles pending allocation seeds before switching source settings. Errors include invalid_remote_settings, cache_not_configured, invalid_cache_root, settings_conflict, remote_already_registered, source_changed and remote_source_pending. GET project returns {project} without Git access or an accepted-head claim. Remote uploads and allocation use their contracts below. Configuration alone proves neither remote access nor catalog validity. See [settings](architecture.md#remote-project-settings).

## Remote shared creation

qar run create PROJECT_ID [--revision REV] uses the service-configured remote. POST /api/projects/{project}/runs accepts {} or {"revision":"..."}; unknown fields are rejected. Default creation freshly observes/fetches the configured branch; explicit revisions use the remote adapter's named-ref/full-ID contract. A local checkout's unpublished branch is unavailable to the service.

Complete acquisition/validation occurs before the transaction. The project lock rechecks source settings, verifies cached bytes/index/configuration or inserts a new catalog, advances the counter above validated IDs, and inserts the run with optional branch provenance atomically. No acceptance or older-valid fallback applies to remote creation. Failures create no run; cache_busy requires an explicit retry and lost successful responses remain ambiguous. Existing runs resume/read/export without Git. Remote uploads use the acquisition and exact-source verification contract below; online allocation is implemented below. Local service projects read their configured local branch or explicit revision without network access; both require complete publish validation. Project show returns {project}, without accepted/published discrepancy state.

## Results and closure

All statuses are lowercase `passed`, `failed`, `skipped`, `blocked`, or `not_run`; absence also means not run. Reset uses `overwrite --status not_run` with the observed revision. The browser retains comment/details; CLI/API callers must supply the details to retain, as with any overwrite. Reset retains the row and increments its revision, including across export/import. `record` requires absence; it never overwrites. `overwrite` requires an existing result and a positive `--expected-revision` (signed 64-bit). Both accept `--details-file PATH`, a UTF-8 file containing any single JSON value. No details file, or JSON null, clears replacement details. This is a single-result command, not batch import. Revisions are per run/case, starting at 1; every successful overwrite increments once and retains no old result.

Result responses contain `case_id`, `status`, `details`, `revision`, and `execution_version: "unknown"`. These are ID-only submissions. A run's saved commit does not prove the submitted result executed that version. Top-level tested-version/provenance fields are not accepted; arbitrary details remain uninterpreted. `run show` adds `state` (`open`/`closed`), nullable UTC `closed_at`, and a `results` array to its existing snapshot fields. Human output includes current results and the unknown execution-version limitation. Reads retain source and annotations across service restarts.

Errors include 400 `invalid_result`, 404 `unknown_case`/`not_found`, and 409 `result_exists`, `result_missing`, `revision_conflict`, `revision_exhausted`, or `run_closed`. Closure permits unexecuted cases; closed runs reject writes and repeated closure. Failed requests preserve state. After ambiguous delivery inspect `run show`; clients never retry automatically. See [product](product.md#runs-and-results) for invariants and [architecture](architecture.md#current-transactions) for locking.

### Run listing

`qar run list PROJECT_ID [--limit N] [--before RUN_ID]` supports the usual `--service`/`--format` options. It lists all open/closed runs, newest creation time first, with descending UUID ties. Default limit is 20, maximum 100. Supply the returned `next_before` as `--before` to continue; null means the last page. Each request is a live page, not a frozen cross-page snapshot: results/state can change between requests.

JSON is `{project_id, runs, next_before}`. Each summary has `id`, `commit_id`, UTC `created_at`/nullable `closed_at`, `state`, `case_count`, and `results` counts (`passed`, `failed`, `skipped`, `blocked`, `not_run`). Source and result details are not loaded. An empty project returns an empty page; a missing project returns 404. Invalid limits/query fields give 400 `invalid_pagination`; an unknown or cross-project cursor gives 400 `invalid_cursor`. Use run UUIDs from listing with `run show` or to reconcile an ambiguous create response.

## Local user identity

`qar config identity` shows the current identity; add `--name NAME --email EMAIL [--kind human|automation|agent]` to configure it. Default kind is human. `--from-git` copies missing name/email from Git's effective configuration in the current directory, preserving existing qar values; explicit flags replace individual fields. `--format human|json` is supported. No settings are silently copied during writes.

The user file is `%APPDATA%/qar/config.toml` on Windows or `$XDG_CONFIG_HOME/qar/config.toml` (default `~/.config/qar/config.toml`) elsewhere. Absolute `QAR_CONFIG_FILE` overrides the path, including for CI/tests. TOML contains `version = 1` and `[user]` with `name`, `email`, and `kind`. Invalid configuration is rejected without rewriting it. This file is separate from repository `qar.toml` and contains no credentials.

Local CLI/browser result writes, including the local PostgreSQL service, require identity. The service uses its own process configuration; wire callers cannot provide attribution. Missing identity returns `identity_not_configured` with setup instructions (HTTP 400); invalid settings also reject writes. Reading, closure and export need no identity. Configuration is reread for each write; old annotations retain their snapshots. Programmatic legacy model operations may still create unattributed fixtures/results explicitly.

Result metadata is optional `attribution: {writer: {name, email, kind}, updated_at, source: "self_declared"}`. Timestamp is UTC with microsecond precision. Every successful replacement, including comment edits/resets, replaces attribution; conflicts and closure preserve it. Hover the viewer's status control/cell for authorship. Import/export preserves original author metadata; token-mode writes add service-authenticated actor attribution, and uploads downgrade such source claims to imported. Local write time/identity does not prove case wording was executed.

## Standalone runs and export

The local-only executable supports repository validation, offline ID allocation, local identity and the commands below. Shared service and credential commands require the default build. With no allocation setting, the local-only build defaults to offline. An explicit online setting is rejected unless overridden with `--offline`.

```text
qar local run create --repo-root PATH --out DIR [--branch NAME | --revision REV]
qar local run show DIR
qar local result record DIR CASE_ID --status passed --execution-source manual
qar local result overwrite DIR CASE_ID --expected-revision 1 --status failed --execution-source automation
qar local run close DIR
qar local run export DIR --out DESTINATION
qar run export PROJECT_ID RUN_ID --out DESTINATION
```

Local storage/state commands use no HTTP/database runtime; start/open/serve run a temporary localhost viewer. Creation resolves a local branch/revision once and completely validates its committed configuration/catalog. No acceptance step or older-valid fallback exists locally. Legacy acceptance metadata remains only for allocation seed compatibility. Normal result/closure rules match the service, including unknown execution version. Results accept --details-file; commands accept --format human|json. local run show JSON is the portable bundle, not database DTO/report schema 2. Keep run directories outside the configured managed catalog. Source bytes and existing run identity/state survive export.

An explicit `--execution-source manual|agent|automation` is required on standalone CLI `record` and `overwrite` for `passed`, `failed`, `skipped`, or `blocked`, including an overwrite with the same status. Missing or invalid values fail before any mutation. Existing callers that write outcomes will need to pass the flag. A `--status not_run` reset clears the source and rejects the flag. Use the existing viewer comment edit to change only a comment, including on a legacy result with unknown source.

Portable v1–6 disk layout is `run.json` plus `documents/<sha256>.md`. The manifest has `format_version`, `id`, `commit_id`, optional `origin_commit_id` and `source_branch`, `managed_directory`, `index_version`, UTC `created_at`/nullable `closed_at`, documents (`path`, `hash`), complete case ranges, and current results (`case_id`, `status`, `details`, `revision`, `execution_version: "unknown"`, optional `attribution` and `execution_source`). Attribution requires v2 or newer. A write with `execution_source` upgrades the manifest to v6. Legacy execution sources stay unknown. Shared service uploads accept v1–5 and reject v6 with `unsupported_archive_version`. Service-authenticated/imported actor metadata requires v5. Optional nonempty single-line `name` labels require v3 or newer; names need not be unique. Legacy writers remain unknown, and reads/closure never backfill them. New attributed writes upgrade to at least v2. Optional relative `source_branch` requires v4 and remains descriptive provenance; absent means unknown. Existing reads never infer it. There are no catalog/document database storage identifiers; v5 actor IDs are identity metadata, treated as claims on transfer. `GET /api/projects/{project}/runs/{run}/archive` returns `{manifest, sources}`, with exact source strings keyed by hash; service export writes that same disk format.

A differing export destination requires an interactive warning and typing `replace`. Noninteractive calls fail with `confirmation_required`; after reviewing the printed destination fingerprint, `--confirm-replace HASH` explicitly confirms that version. Both paths recheck under the file lock, returning `destination_changed` on stale intent. Identical exports are no-ops. Destination directories containing unrelated entries or corrupt archives are refused. Replacement changes the logical run in full, without merging or changing its source run; old unreferenced blobs may remain. A held lock gives `local_busy`. Invalid archives/acceptance metadata are rejected before execution. These are trusted-local files, not a general multi-writer synchronization protocol.

`qar run import PROJECT_ID DIR [--revision REV]` uploads an open or closed archive as a new database run with a fresh UUID. By default its recorded commit is verified; `--revision` selects another commit available in the registered repository. Publish validation and exact complete-catalog agreement are required, including line endings, context-only files, paths, and index. Source mismatch gives `source_mismatch`; no run-specific edits are allowed. The CLI pins the resolved hash after preview. Import preserves name, results/revisions, attribution, timestamps, state, and optional original-commit/branch provenance; retargeting to a different commit clears source_branch; local files and project acceptance are unchanged. Timestamps normalize to microseconds. The archive UUID is never a destination ID; every upload creates another run, even for identical input. Existing runs are never merged into or replaced, and `--confirm-replace` is rejected for import. Delivery failures are ambiguous: no automatic retries; inspect the project run list before retrying to avoid duplicate copies.

`POST /api/projects/{project}/runs/import/preview` takes `{archive, revision?}` and returns `source_run_id`, verified `commit_id`, and `incoming_fingerprint`; it allocates no destination. `POST /api/projects/{project}/runs/import` takes the same body and returns 200 `{id, source_run_id, commit_id, fingerprint}` after atomic creation. `id` is newly generated; `source_run_id` identifies the input archive and is response-only, without a stored lineage relationship. The returned fingerprint describes the new copy, including its new UUID. Both endpoints require JSON and verify source without advancing acceptance. Legacy `expected_destination` fields are rejected as unknown input, including null. No existing result revision can be reset by database import.

### Local convenience commands

`qar local start [--name NAME] [--out DIR]` always creates a new run and opens its browser UI. Default output is `<checkout>/.qar/runs/<run-id>/`; add only the targeted Git-ignore entry, preserving existing content. Optional names are manifest display labels. Source selection follows the [local workflow](product.md#local-run-workflow).

`qar local list` discovers runs in the current checkout's default store and shows name, creation date, progress, and state. `qar local open` offers Resume or New run; `qar local open DIR` opens an explicit directory independently of repository discovery. Initial listing does not index custom output directories globally. Browser closure/export controls reuse existing run operations.

Start/list and interactive open accept --repo-root PATH (default: discover from the current directory). Start always creates a new run, supports mutually exclusive --branch/--revision, and requires local identity. No acceptance flags or prompts remain. Explicit open DIR needs neither Git nor identity, preserves saved data, and permits closed-run viewing. Local source precedence and configuration are documented below.

Start/open use `--no-browser` for headless operation and `--format human|json`. Both remain in the foreground until Ctrl+C. JSON emits one startup object `{id,name,path,commit_id,state,url}`; interactive open without a directory requires a terminal/human format. Browser-launch failure leaves the printed URL usable. If viewer startup fails after creation, the error identifies the saved run directory. Stopping the helper never closes/deletes the run.

List JSON is `{runs,warnings}`; each run has `id`, nullable `name`, `path`, UTC `created_at`, `state`, `case_count`, `completed`, and `counts` ordered passed/failed/skipped/blocked/not-run. Completed counts any non-not-run status. Reads load manifests only; busy, damaged, or mismatched UUID directories produce warnings. Other entries are ignored. Order is newest creation time then descending UUID; listing is not a frozen snapshot across runs.

### Read-only viewer

```text
qar local run view RUN_DIR --out run.html
qar run view PROJECT_ID RUN_ID --out run.html
```

Open the generated entry file in a browser and keep its sibling `qar-view-UUID/` folder with it when moving/sharing. Both commands use the same renderer; the service command reads the archive endpoint. The file chooser navigates one sandboxed frame, loading only the selected document page. Markdown remains continuous in the center, with ID/status columns on the left and one-line comments on the right; hover a comment for full JSON details. A compact run-wide bar shows passed in green, failed in red, and skipped/blocked/not-run in grey; its tooltip gives the breakdown. Drag column borders (or focus a separator and use arrow keys/Home/End) to resize. IDs are hidden by default; Show IDs in the cog menu at the far right of the column header reveals/restores the ID column. Layout choices carry across files while the page remains open. Hover/focus on metadata highlights its matching cells without highlighting Markdown. Export still reads the complete run once; inactive sources are not embedded in the entry page. Regenerate under a new filename for updates. No running server or frontend installation is needed. Small embedded scripts handle selection/alignment without API calls or result writes. Raw HTML is shown as text, comments hidden, images reduced to alt text, and relative/unsafe links disabled. Output must be new, outside the local run directory, and have an existing parent. JSON output is `{id,file}`; `--confirm-replace` does not apply. Pages contain source/results, so share them with the same care as an archive.

### Interactive viewer

```text
qar run view PROJECT_ID RUN_ID
qar local run serve RUN_DIR
```

Service `view` without `--out` checks the run and prints its localhost UI URL (`--service`/`--format json` apply). Local `serve` starts a temporary loopback HTTP server for one directory, prints its URL, and runs until Ctrl+C/SIGTERM; set `QAR_LOCAL_LISTEN_ADDR` to a numeric loopback IP:port if needed (default `127.0.0.1:0`, an available port). It needs neither PostgreSQL nor another service. Offline `view --out` remains read-only.

Pass/fail buttons and the skipped/blocked dropdown save immediately. Comments save on blur once a status is selected. These actions replace existing results against the observed revision; unchanged values are no-ops. Selecting Not run resets the status, keeps comment/details, and restores the pass/fail shortcuts. The small ✕ beside the comment discards its unsaved draft. Conflicts/uncertain delivery retain the draft and expose Review: inspect the latest JSON, then Use latest (discard draft) or explicitly Replace with my draft. Other JSON object fields survive comment edits; opaque details remain unchanged. Closed runs disable writes. Unsaved drafts block file changes/Refresh until saved or discarded. Live updates and manual Refresh update current-file annotations and the overview without reloading Markdown. Reload the workspace after local archive replacement or service restart. Source editing is not implemented. Revisions beyond JavaScript's safe integer range are read-only in the browser; CLI/API signed-bigint support remains unchanged.

Both backends share `/ui/{project}/{run}` (local uses literal project `local`), `GET .../state`, `GET .../document/{index}`, and `GET/POST .../case/{id}`. State returns file paths, closure and aggregate counts without source bodies; document reads acquire only the selected source and case/results slice. POST takes `{status,details?,expected_revision?}`; omitted/null revision means first write. The page supplies a per-process `X-Qar-Token`; mutations also require exact same-origin Origin and JSON. All routes verify the numeric Host and reject cross-site requests. No CORS/public access is enabled. Existing `/api` CLI endpoints retain their browser-Origin rejection. Errors include stale/duplicate results, closed runs, unavailable sources, and local lock contention; no mutation is automatically retried.

`GET .../updates?document=N` returns `{counts,closed,document_hash,results}` without Markdown, source maps, or other files' result details. Indices match the initial file list. Omitting `document` returns counts/closure only (`document_hash:null`, `results:[]`); an invalid index gives 404, invalid query syntax gives 400. PostgreSQL reads counts/results in one read-only snapshot; local directories read one locked manifest. Counts use the existing `[passed,failed,skipped,blocked,not_run]` order.

`GET .../events` upgrades to WebSocket with the exact viewer Origin and `Sec-WebSocket-Protocol: qar-live, TOKEN`, where TOKEN is the page's per-process request token; only `qar-live` is negotiated back. The server sends only `{"type":"resync"}` hints, never comments or result payloads. Clients reread `/updates` on connection/reconnect and hints. No replay cursor or event revision exists; results retain their own revisions. Server capacity is bounded and returns 503 `live_capacity` when full. Only ping/pong/close input is accepted; mutations remain HTTP. Clean rows update in place while conflicting drafts require Review. Source-hash changes disable editing until reload. Stop/restart rotates the request token; reload the workspace afterward. Direct run-file editing and replacing an executing local run directory are unsupported.

## Creation source contract

Local and shared source selection below is implemented.

```toml
# In version = 1 root qar.toml
[local]
default_branch = "main"
```

```text
qar local start [--branch NAME | --revision REV]
qar local run create --repo-root PATH --out PATH [--branch NAME | --revision REV]
```

Local precedence is explicit selector, then checkout `[local].default_branch`, then an error with setup instructions. Reject both flags together. `--branch NAME` accepts a relative local branch name (for example `main` or `feature/checklists`), resolved only as `refs/heads/NAME`; tags or remote-tracking refs cannot satisfy it. Use `--revision` for other supported locally readable revisions. No network, HEAD fallback, persistent command override, or first-acceptance prompt. After pinning the source, read its committed config for managed-path validation; do not use its local default to select again. Existing `qar project register --branch` configures a service project, unlike a one-command local override.

Shared default creation fetches the service-configured published branch; explicit revisions resolve in the service repository. Checkout `[local]` cannot redirect the service or make unpublished local objects available there. Supported selectors/acquisition budgets are documented in [architecture](architecture.md#supported-selectors-and-acquisition-limits). Both modes validate the complete selected catalog and never use an older valid fallback. Creation output reports the selector, resolved commit and relevant excluded working changes; an uncommitted checkout default used for local selection is identified separately. Successful creation retains applicable branch provenance, not just transient display output.

HTTP creation: `POST /api/projects/{project}/runs` takes `{}` for the freshly acquired configured branch or `{"revision":"..."}` for an explicit revision. Breaking API changes are permitted; no tagged source discriminator, API-version bridge, or old-client compatibility handshake is required. GET run/list/export and result/closure behavior retain the existing snapshot/result rules.

Local `qar local accept` and `--accept` are removed. Acceptance commands/endpoints, accepted-head fields and discrepancy states are removed. A stored legacy seed cannot select new runs.

Creation errors must identify acquisition/resolution/validation stage, requested source, the resolved commit when available, and actionable managed-file diagnostics, without credentials. Cache reuse cannot hide a failed required fetch/resolution. Failure before successful creation leaves no run; delivery failure after commit remains ambiguous and must not auto-retry. Local migration preserves counter seeds and old run directories, but does not use or silently copy the legacy saved branch as a checkout default. Existing `qar-local.json` acceptance fields are legacy migration input only. Branch provenance uses the approved [storage/format contract](architecture.md#remote-project-settings). No editor, patch, or upstream-integration endpoint is implemented by this contract change.

## ID allocation

```powershell
qar fix --offline
qar fix --online --project PROJECT_UUID --service http://127.0.0.1:8080
qar fix --repo-root C:\path\to\checkout --format json
```

Requires installed Git, a working checkout, and valid root `qar.toml` from `qar init`. Options are `--repo-root`, `--offline`, `--online`, `--project`, `--service`, and `--format human|json`. No file selection yet: the complete configured managed catalog supplies identity context and receives missing IDs. Existing syntax/duplicate diagnostics prevent allocation; run `qar validate` for locations. Assigned IDs remain unchanged. A fully assigned catalog is a no-op without contacting the service.

Mode precedence is explicit flag > root `allocation_mode` > online. Set `allocation_mode = "offline"` alongside `version` and `managed_directory` for a local-only repository. Existing version-1 configs remain valid; older executables may reject the new field. Offline mode rejects service/project flags. Online currently requires explicit `--project UUID` from `qar project register`; service selection uses `--service`, then `QAR_SERVICE_URL`, then `http://127.0.0.1:8080`, with the existing loopback-only restrictions. There is no automatic fallback or retry.

IDs are positive decimal strings, assigned in sorted managed-relative path and case order, above the persisted counter and IDs in working/configured branch catalogs. Pending legacy hashes are reconciled for allocation only; no accepted commit is required. Online allocation requires a readable committed configured branch, with placeholders allowed. Each invocation supports at most 100000 missing IDs. Offline state lives in the Git common directory, shared by linked worktrees, outside committed configuration. Other clones and online/offline modes have independent counters and can collide; validate merged catalogs before run creation.

Counter advancement precedes source writes; failures/lost replies may leave gaps. Files are rechecked and individually replaced while preserving unrelated bytes. A later file failure keeps earlier replacements and reports their paths; inspect before retrying. No Git index/ref, commit, push, or acceptance changes occur. Success exits 0; usage, validation, storage, and source-change failures exit 2 with an error on stderr. JSON success is `{command:"fix", report_version:1, result:{mode, assigned, changed_files, allocation?}}`; the optional allocation contains `first`, `last`, and `count`, with IDs encoded as strings and paths relative to the managed directory.

`POST /api/projects/{project}/ids/allocate` accepts `{repository_path, minimum_exclusive, count}`: local checkout path, canonical nonnegative decimal string, and integer 1..100000. It returns `{first,last,count}` after committing. Unknown fields/invalid input are rejected, unknown projects return 404, and a checkout belonging to another project returns 409 `repository_mismatch`. The server combines the requested floor with its persisted counter/configured draft-valid branch and any pending legacy seed; it cannot infer unsubmitted working-file IDs. No catalog snapshots are materialized. Requests use the existing local API browser-origin rejection.

For remote-configured projects, use `{repository_url, minimum_exclusive, count}` instead; mixing URL and path fields is rejected. `qar fix --online --project UUID` reads project settings and requires an exact URL match among the checkout's configured Git remotes (including `upstream`), without URL normalization or automatic project discovery. The service checks the claimed URL against the project; neither check establishes authentication. No checkout path is sent for remote projects. `QAR_GIT_CACHE_DIR` is required. The service freshly acquires its configured branch under the shared acquisition limits and validates the complete catalog in draft mode: missing IDs/placeholders are allowed, malformed or duplicate IDs fail. Allocation uses the maximum of persisted counter, remote assigned IDs and requested working-catalog floor. Failures never fall back to cached/accepted source or offline mode. Source-setting conflicts and cache contention require explicit retry; uncertain replies can consume numbers. The allocation HTTP client allows 150 seconds for acquisition and storage. Remote allocation does not create snapshots, publish changes, or alter run-creation validation.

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

There are two required fields, optional `allocation_mode = "online" | "offline"` (default `"online"`), and optional `[local]` / `default_branch` for standalone creation; unknown fields, duplicate keys, unsupported versions, and malformed TOML are errors. Tracked paths are UTF-8, slash-separated, relative normal components without `.git`, parent traversal, trailing dots/spaces, Windows-reserved names/characters, or collision with root `qar.toml`. Windows CLI path separators are converted when creating configuration. This stricter config-path policy does not claim complete filesystem containment.

Existing configuration is validated and preserved byte-for-byte. Repeating init with a different `--managed-dir` fails with `configuration_conflict`; edit the file explicitly instead. No source text, IDs, Git index/refs, credentials, or service state is changed. Configuration creation uses create-new semantics to prevent overwriting another file; this is not a transactional multi-file operation. A failed draft check leaves configuration/directories in place. Concurrent readers during initial writing may need to retry; an interrupted initial write may need manual correction. No files are deleted for rollback.

After setup, init runs draft validation: exit 0 for successful checks (unassigned cases allowed), 1 for semantic diagnostics, 2 for operational/usage errors. JSON uses command `init` with the draft catalog report and an `initialization` object: `configured`, `created`, `repository_root`, `managed_directory`, `connected: false`, and `accepted_catalog: false`. Failures before catalog reporting use the normal error envelope; a catalog-load failure explicitly says configuration exists. Successful setup/checks never imply publication readiness or connection. Only `--repo-root`, `--managed-dir`, and `--format` are accepted by init.

Validation precedence: explicit `--managed-dir` > valid root `qar.toml` > `cases/`. Invalid existing config is never silently ignored, even with an override. Without `--repo-root`, working-file validation discovers the nearest `.git` marker without invoking Git, falling back to the current directory outside Git. Explicit `--repo-root` is the caller's anchor and is not searched upward. Only root configuration is read; nested configs do not shadow it. Ordinary working-file validation remains available without installed Git and outside repositories. It never creates files/directories.

For `--revision`, config and case contents come from the same resolved commit, including in bare repositories. Uncommitted config is ignored; a missing committed config uses `cases/`. An explicit managed path still overrides valid committed config. Config must be a regular blob. The existing `read_git_catalog` library function remains explicitly path-driven; `read_configured_git_catalog` adds optional override/config/default resolution.

Config errors use `invalid_default_branch`, `invalid_configuration`, `unsupported_configuration_version`, `invalid_managed_directory`, `configuration_conflict`, or ordinary link/path/I/O codes. Git config parse/version failures use `invalid_configuration` with an explanatory message. No service/project UUID or machine settings belong in this file. `qar connect` is not implemented.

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

Remote-configured upload preview/import requires QAR_GIT_CACHE_DIR and uses the same bounded acquisition and Git credentials as run creation. Omitted revision selects the archive commit, never the default branch. Explicit revisions follow the remote named-ref/full-commit contract. Preview pins the exact hash for import; import reacquires and validates it, with no cached fallback. Complete source bytes, managed path and case index must match; open and closed archives each create a fresh run UUID. Source settings are rechecked under the project lock, cached snapshots are verified, and catalog/results/counter updates commit atomically. Client requests allow 150 seconds per acquisition.

Acceptance commands/endpoints and accepted-head/discrepancy response fields are removed. Project metadata exposes source_revision; internal allocation_seed_commit is migration-only and never returned. Local service --revision supports the existing network-free Git revision syntax; defaults resolve strictly under refs/heads/. Fresh creation always validates Git, even when a catalog is stored. Resume/show/export remain Git-independent. Offline counter v2 reads/upgrades v1 and reconciles legacy qar-local.json once; older executables may reject v2.

## Service authentication and provisioning

QAR_AUTH_MODE accepts local (default) or token; invalid values stop startup. Token mode requires Authorization: Bearer TOKEN on project API reads/writes. Absent/invalid/revoked credentials return 401 unauthorized with WWW-Authenticate: Bearer; another project returns 403 project_forbidden. Registration endpoints return 403 admin_required. Local mode rejects supplied credentials with 409 auth_mode_mismatch. Browser Origin headers are rejected on the CLI API in both modes. Token-mode UI routes are unavailable; health endpoints remain public on loopback.

Administrator commands require DATABASE_URL, use the existing connection/migration checks, and return JSON metadata:

```text
qar admin project register --repo-root PATH --branch main
qar admin project register --remote URL --branch main [--project UUID]
qar admin actor create --name NAME --email EMAIL [--kind human|automation|agent]
qar admin token issue --actor UUID --project UUID --out ABSOLUTE_PRIVATE_FILE
qar admin token revoke --id TOKEN_UUID
qar config credential --project UUID (--from-file PRIVATE_FILE | --remove) [--service URL]
```

Remote administration also requires QAR_GIT_CACHE_DIR. Token issue creates a new file outside Git; existing files are refused. Its response contains token UUID/file path, never the secret. Save the UUID for revocation. Failed file delivery revokes the new token; failed revocation reports its UUID for explicit recovery. Revocation is idempotent for known IDs. Actors never merge by name/email. No credential value is accepted as a command argument.

Clients load QAR_TOKEN first, otherwise the saved credential for the chosen origin/project; invalid configured tokens fail without fallback. Credentials do not require/modify local identity. Authenticated results carry attribution.source=service_authenticated and actor_id; overwrite/reset/comment saves use their current writer. Raw attribution fields in result request bodies remain rejected. Imported service actor IDs are claims (source=imported); run show separately exposes nullable imported_by for the authenticated uploader. Portable v5 carries actor attribution; legacy v1–4 remain readable. Uploader metadata is not accepted from archives or exported as identity proof.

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
