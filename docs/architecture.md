# Architecture and engineering decisions

Rust modular monolith, explicit types/data flow, and shared domain operations across interfaces. Separate responsibilities do not require separate crates or provider traits. [Product](product.md) owns behavior; [roadmap](roadmap.md) status; [CLI](cli.md) command/wire contracts.

## Code structure and stack

| Module | Responsibility |
| --- | --- |
| `src/lib.rs`, `identity.rs` | Checklist structure, identities, byte ranges, diagnostics |
| `editing.rs` | Minimal in-memory insertion of supplied IDs |
| `catalog.rs` | Source-independent construction and global validation |
| `filesystem.rs`, `config.rs` | Managed discovery, TOML config, offline init |
| `git.rs` | Installed Git CLI; immutable local tree/blob reads |
| `runs.rs` | In-memory accepted snapshots and run/result lifecycle |
| `service.rs` | Axum routes, Tokio runtime, SQLx pool/migrations, health/shutdown |
| `service/catalogs.rs` | Registration, acceptance, catalog persistence, run reads |
| `service/results.rs`, `service/imports.rs` | Transactional results/closure and verified database imports |
| `result_policy.rs`, `portable.rs`, `directory.rs` | Shared transitions, portable data, native file-backed runs |
| `main.rs`, `cli.rs`, `cli/` | Command dispatch, local/HTTP adapters, transfer and viewer output |
| `viewer.rs`, `viewer/` | Shared read-only rendering and browser assets |

Keep one crate. Parent modules use named entry files (`cli.rs`, `service.rs`, `viewer.rs`) with related files in matching directories; core parsing, repository, and run-model modules remain at the root. The CLI tree belongs only to the binary. Service persistence modules are children of `service`; root re-exports preserve the earlier public `local_runs`, `persistent_results`, and `run_import` paths. File moves introduce no new abstraction or runtime boundary.

pulldown-cmark events/ranges preserve source without AST re-rendering; qar owns case/step semantics. TOML/Serde provide configuration; Serde JSON provides reports/details. PostgreSQL supplies shared transactions, relationship constraints, and room for per-case history queries. Its separate installation/backup/update cost is accepted over embedded SQLite/redb for the shared service.

Axum/Tokio handle HTTP/async I/O; SQLx uses parameterized runtime-checked SQL without ORM/query macros, a build-time DB, or generated query metadata. Git/filesystem work stays on blocking workers. Rust generates UUID v4 identifiers without a DB extension; SHA-256 identifies document bytes. Tower is test-only. REST/JSON is selected; add Utoipa/OpenAPI when endpoints stabilize. WebSockets carry invalidation hints; HTTP and existing result locks/revisions remain concurrency control.

## Acquisition, parsing, and validation

Loaders supply owned source and unique managed-relative paths to one pipeline. Acquisition failures return no partial catalog; semantic errors retain candidates with blocking diagnostics. Empty catalogs are valid. Global diagnostics determine uniqueness; an Assigned identity alone does not establish it.

Filesystem discovery parses exact lowercase `.md`, includes hidden entries, ignores other regular files, and requires UTF-8. Reject symlinks, Windows reparse points (junctions/cloud placeholders included), and special files throughout the managed path/tree, including non-Markdown entries. Sorting is deterministic per platform, not guaranteed identical for Unicode across platforms. Read/discovery failures stop acquisition; semantic errors aggregate afterward.

Selected validation still reads/parses the complete directory for identity context. It reports selected conflicts and identity-hiding unselected metadata errors, suppressing unrelated duplicates. It is neither incremental acquisition nor full-catalog validation. A future cache must combine changes/deletions/renames with unchanged context from one revision. Reapplying draft/publish policy does not accumulate diagnostics or hide syntax/duplicates. See [selection rules](cli.md#selected-files).

Configuration-aware reads use explicit managed path, valid root config, then defaults. Working-file discovery needs no Git process; init uses Git root discovery. Init inspects components and uses create-new for config, but creation plus validation is not atomic. Metadata checks/reads are trusted-local, not a hostile-filesystem boundary: hard links, mounts, root aliases, concurrent changes, and case/Unicode aliases are not fully contained. Resource limits remain open.

## Immutable Git reads

`read_git_catalog` returns source plus its resolved commit; `read_configured_git_catalog` reads config/source from that same commit. Missing Git produces a specific error with no working-file fallback.

1. Verify the repository; reject partial/promisor clones before object access, including on older Git.
2. Resolve once to a full commit ID with commit peeling.
3. Traverse `ls-tree --full-tree -z`; read blobs by object ID through `cat-file`.

Commands use argument arrays, not a shell. NUL-delimited records preserve filenames; replacement objects and common repository/object environment overrides are disabled. Other local Git configuration is trusted. Tags/revisions, bare repositories, subdirectory anchors, and available shallow history work; option-like revisions are rejected.

No checkout, index/ref mutation, fetch/push, filters, or line-ending conversion occurs. Committed ranges may differ from worktree CRLF ranges. The managed tree must exist. Reject links/submodules, non-UTF-8 source/names, and backslash/colon/ambiguous managed components; regular/executable blobs are supported. Git subset reads are not implemented. Pruning causes failure; one subprocess per tree/blob favors simplicity over batching. Deadlines, cancellation, and resource bounds remain open.

Future remote access must use bare partial clones, fetching needed managed blobs at exact commits, with no silent full-clone fallback. Bare means no worktree; partial filtering such as `blob:none` defers contents, unlike sparse checkout. Metadata can extend beyond the managed directory; filtering is not a path-permission boundary. Detect unsupported filtering explicitly. Credentials, ref/history limits, and fetch policy still need design. See [Git partial clone](https://git-scm.com/docs/partial-clone).

## Snapshots and local identity

`AcceptedCatalog::from_published` checks scope/hash/path shape, reparses public mutable inputs, and reruns publish validation. Its caller supplies publication eligibility. In-memory `Run` shares immutable documents/ranges through `Arc`; private fields protect snapshots and `&mut self` serializes local writes. This borrowing guarantee does not extend across clients; PostgreSQL provides persistent coordination.

Local registration keys the canonical Git common directory, so linked worktrees converge. Conflicting branch settings fail. Service UUIDs are independent of paths; separate-clone matching/relocation remain unresolved. This physical key is not the future remote identity/authentication policy. Remote uniqueness needs verified aliases and a DB constraint, not check-then-insert. See [onboarding behavior](product.md).

## Persistent schema

Migrations 2–9 define seven application tables. Catalog/document/index rows are append-only through the API; administrative SQL is outside that guarantee.

| Table | Columns and constraints |
| --- | --- |
| `projects` | UUID `id`, unique `repository_key`, `repository_path`, `published_branch`, nullable `accepted_commit`, monotonic bigint `acceptance_revision`, decimal-text `allocation_counter` (migration 9) |
| `document_versions` | Bigint `id`, `project_id`, unique project-scoped SHA-256 `content_hash`, complete `source_bytes` (`BYTEA`) |
| `catalogs` | UUID `id`, `project_id`, `commit_id`, committed `managed_directory`, `index_version`; unique project/commit/index version |
| `catalog_documents` | `project_id`, `catalog_id`, unique catalog-relative `path`, `document_version_id` |
| `catalog_cases` | `catalog_id`, unique catalog `case_id` string, `document_path`, inclusive `source_start`/exclusive `source_end` byte offsets |
| `runs` | UUID `id`, `project_id`, `starting_catalog_id`, UTC-aware `created_at`, nullable UTC-aware `closed_at`, optional `origin_commit_id` provenance when import verifies against another commit, nullable `name` display label (migration 8) |
| `run_results` | Primary key `(run_id, case_id)`, derived `catalog_id`, five-value `status`, nullable JSON `details`, positive bigint `revision`, nullable JSON `attribution` (migration 7) |

Composite foreign keys prevent cross-project catalogs/documents and bind results to their run's starting cases. This membership constraint must evolve before editable runs add cases.

Hash complete original UTF-8 bytes, including whitespace, line endings, metadata, and context-only documents. Paths stay on catalog entries so renames reuse bytes. Verify exact bytes on hash reuse; fail on collision. `BYTEA` preserves UTF-8 NUL that PostgreSQL `TEXT` cannot store. Ranges identify complete items, not future opening-row fingerprints. `index_version` identifies interpretation; parser changes must not silently replace retained indexes.

Details use opaque PostgreSQL `JSON`, serialized/read as text in Rust. This preserves Serde strings including escaped NUL that JSONB rejects; no SQL JSON operators/indexes or new driver feature is needed. Revisions use signed bigint; exhaustion fails without mutation.

## Acceptance and transactions

Acceptance reads the configured `refs/heads/<branch>`, validates committed content, and conditionally updates its hash/revision. It stores no snapshot. A slow validator cannot replace acceptance advanced since it started. This pilot's local branch is publication authority, without remote-push proof/synchronization. A moving ref may change after observation; acceptance names the exact validated commit. Project inspection reports the observed discrepancy.

The first run for an accepted commit reads/validates Git objects before opening a transaction. Under a project-row lock, recheck acceptance revision and insert missing document versions, catalog/index, and run together. Concurrent creators converge; failure leaves no partial snapshot. Later runs reuse storage without Git; first materialization still requires its objects. Run reads use one read-only repeatable-read transaction for coherent source/state/results.

Result writes and closure lock the same project-scoped run row with `FOR UPDATE`. Check openness, membership, and per-result revision under that lock. Record uses INSERT; overwrite uses conditional UPDATE. Reset is an overwrite to `not_run`, retaining details supplied by the UI and incrementing the revision rather than deleting the row. Absence and explicit `not_run` both count as unexecuted. Closure sets its time once. An overlapping write commits before closure or fails as closed. Different cases have independent revisions but briefly serialize on the run lock. See [result invariants](product.md#runs-and-results) and [wire errors](cli.md#results-and-closure).

Result DTOs always report execution version unknown; no tested-version column exists. Immutable run source cannot establish executed wording. Tested-version claims are rejected. Lost mutation responses remain ambiguous: clients disable automatic retries; listing helps inspect state, while automated reconciliation/idempotency remain undesigned.

Only commits used by runs get snapshots. No deletion/GC is implemented. Future cleanup must retain catalogs referenced by runs/patch bases and document versions referenced by catalogs, overrides, tested versions, or deleted rows.

## Standalone directories and portable data

`local_identity.rs` owns validated user configuration and self-declared writer snapshots. CLI/HTTP adapters resolve it per write, keeping ambient configuration out of pure run models. Native locks and atomic replacement protect configuration updates. Browser and API bodies cannot supply writer metadata; service-side configuration is authoritative only for this single-user localhost mode, not shared authentication. Import stores validated original metadata separately from result details and never upgrades trust.

Portable v1/v2 remain readable; v2 carries self-declared attribution and v3 permits optional run names. Named runs retain v3 when results change. Older binaries reject unsupported versions. Logical fingerprints normalize the version to the fields present, preserving transfer idempotence for equivalent representations. It is a validated manifest plus exact UTF-8 sources, without database row IDs or machine paths. Disk layout is `run.json`, immutable `documents/<sha256>.md`, an ignored `.qar.lock`, and `.gitignore`. Paths live in the manifest; blobs deduplicate within a bundle and Git can reuse identical blobs across run directories. Full replacement switches the manifest to the incoming run; unused old blobs may remain and are not part of its logical contents. No merging or automatic GC occurs.

One manifest contains both state and results so closure/result writes need one publication point. Native `File::try_lock` serializes cooperating processes; a busy lock fails explicitly. A scoped guard explicitly unlocks before closing its handle, preventing duplicated Unix descriptors from extending a completed operation’s lock lifetime. Handle closure remains the fallback on unlock failure. Write/sync a unique temporary file beside the target, then rename; immutable blobs are published first. Failed staging leaves the prior manifest authoritative. Leftover temporary/unreferenced files can survive a crash; this is not a PostgreSQL-level power-loss durability guarantee. Reject symlinks/reparse points, parent traversal, unexpected entry types, and unrelated destination content; trusted-local metadata race limits still apply.

Local acceptance saves a versioned full hash/branch in the Git common directory (`qar-local.json`), guarded by a separate native lock. Creation reads that accepted commit and committed configuration, never a moving revision expression or worktree draft. Invalid newer content preserves acceptance. Saved run reads/execution need neither Git nor a service. Chrono with only `std` formats/parses portable UTC timestamps; native standard-library file locks coordinate local writers.

`local_workflow.rs` owns default storage, targeted Git-ignore append, manifest-only listing, and creation preconditions. First setup rechecks the reviewed ref hash under the acceptance lock; concurrent identical initial setups converge, conflicting acceptance changes fail. Startup also rechecks its observed accepted hash before persisting the new run. Existing output ancestors are inspected/canonicalized before containment checks, including Windows short-path aliases. Git-ignore updates preserve existing bytes under a native lock. Acceptance, ignore edits, and run creation are not one filesystem transaction.

`cli/local_lifecycle.rs` owns terminal selection/confirmation. Start/open reuse the foreground localhost viewer and print a URL before launching the system browser (`rundll32` on Windows, `open` on macOS, `xdg-open` on Linux), using argument arrays without a shell. Launch is best-effort and optional; no daemon or new runtime dependency is introduced. The extension helper protocol remains undesigned.

`result_policy.rs` supplies pure writable/revision checks to memory, PostgreSQL, and directory models; backends own locking/atomicity. Portable validation verifies hashes, reparses source in publish mode, and checks the complete case index, membership, positive signed-bigint-compatible revisions, timestamps, and unknown execution-version labels. It validates contents, not membership in a project's published history. Local and service exports use the same bundle conversion and artifact confirmation helper. A reviewed fingerprint is rechecked under the file lock; no broad force flag bypasses stale confirmation. Identical exports are no-ops. Existing unrelated/corrupt destinations are refused rather than deleted.

Run listing uses a project-scoped `(created_at, id)` descending keyset cursor and a migration-4 ordering index. It limits candidate runs before aggregating case/status counts, with no source/details reads. A single statement gives coherent counts within each page; pages are live, not a long-lived snapshot. Axum's query extractor validates pagination; no new storage tables are introduced.

Database upload reads any selected commit in the registered project repository, validates in publish mode, and compares the complete managed documents, exact bytes, and index before storage. CLI preview resolves a moving revision once and submits its full hash. Under the project lock, import stores/reuses the verified catalog and atomically inserts a run with a fresh UUID and its results; failures roll back everything. It never looks up an existing run using the archive UUID or updates/deletes existing runs/results. Every upload creates another copy; no acceptance change or deduplication occurs. `source_run_id` is returned as an input/output mapping, without a database lineage field. `commit_id` describes imported documents; optional `origin_commit_id` retains the original source hash as archive-supplied provenance, not a verified ancestry claim. Timestamps normalize to database microseconds. No schema change or database replacement-generation token is needed.

## Service operation and trust

Viewer rendering uses pulldown-cmark, embedded CSS, and small nonce-authorized scripts. Offline exports retain separate local document pages. Interactive pages use the same renderer/layout against a shared Axum transport (`viewer/live.rs`) with explicit PostgreSQL/directory adapters. Workspace reads load only paths, state, and counts; document requests read/reparse one body and its case/results slice. Directory manifests are checked independently of source bodies; local result writes still validate the complete bundle. PostgreSQL reads use coherent read-only snapshots and project-scoped queries. No new tables or framework are needed. Raw HTML stays escaped, comments omitted, and images reduced to alt text.

Service/client commands create Tokio runtimes; init/validation stay synchronous. Startup binds loopback, connects a pool, and verifies embedded migrations before serving. SQLx migration locks/checksums stay enabled. Installed binaries need no migration directory. Apply new migrations rather than edit applied ones; setup/tests live in [development](development.md#local-postgresql-service).

Bounds: five connections, five-second connect, two-second acquire/readiness probe, 15-second migrations, ten-second request drain, five-second pool close, and five-second runtime teardown. Ctrl+C works on Windows/Unix; Unix also handles SIGTERM. Cancelling HTTP cannot cancel an already-running blocking Git subprocess.

CLI clients use numeric-loopback HTTP without proxies/redirects/TLS or automatic retries. Existing `/api` routes still reject browser Origin headers. Dedicated `/ui` routes enforce the exact numeric Host/origin, reject cross-site requests, and require JSON plus a per-process token for writes. Responses use no-store, nosniff, and same-origin frame ancestry. The trusted parent brokers writes for the sandboxed Markdown frame; messages are bound to its exact window and request IDs are unique per document. CSP permits only generated scripts and same-origin parent fetches. This is request protection, not authentication: never expose the unauthenticated service publicly. Remote origin/authentication and Git credential policies remain separate.

Interactive saves reuse the existing revision/closure operations. Status shortcuts and comment blur save against the observed revision; unchanged values cause no write. Blur into a status/discard control defers to that action, and the busy guard coalesces blur/focusout events. Conflicts preserve drafts and require reading the latest result before another replacement; no automatic retry occurs after ambiguous delivery. Comment editing preserves other object fields and leaves opaque details unchanged. Unsaved drafts block file changes/refresh. UI submissions remain ID-only. Database uploads never reset existing run revisions; local artifact replacement still requires a workspace reload. Local viewer shutdown drains for at most ten seconds; both servers bind loopback only.

## ID allocation

`allocation.rs` plans minimal edits using the existing insertion library. Migration 9 adds `projects.allocation_counter`, canonical nonnegative decimal text (IDs have no machine-integer limit). Online allocation locks the project row, verifies the checkout's Git common-directory identity, reads its exact accepted commit if present, takes the largest seed, updates the counter, and commits before returning. Acceptance uses the same project row. No reservation ledger or automatic mutation retry is needed; ambiguous failures consume gaps. Offline uses version-1 `qar-allocation.json` (`last_id`) and an advisory `qar-allocation.lock` in the Git common directory; all `fix` calls hold this lock through source replacement. Counters across independent clones/modes do not synchronize.

Source replacement preflights insertions before allocating, checks the full catalog/configuration before applying, then checks each target immediately before its same-directory rename. Temporary files preserve source permissions; unchanged Markdown bytes and line endings survive. Each file is atomic, not the complete catalog: failures report already changed paths and do not roll them back. Locks coordinate qar processes; byte checks cannot prevent every race with external editors. Each fix supports at most 100000 new cases.

## Live delivery

`live_events.rs` supplies a bounded, process-owned notification feed. Result writes and closure call PostgreSQL `pg_notify` inside their transaction, so rollbacks produce no notifications. One dedicated listener connection per service, separate from its five request connections, fans out project/run-scoped hints. Listener startup/reconnect and channel lag trigger resync. Standalone helpers read/hash the atomically replaced manifest once per second without taking the writer lock; hints are untrusted until the locked metadata refresh validates the archive. Neither polling nor refresh reads Markdown blobs. Local manifests still contain all results internally, before filtering. Each feed allows 64 sockets and buffers 64 hints; slow sends time out after five seconds. Every connection requests an initial resync and another every 30 seconds as a recovery fallback. Shutdown stops observers and closes sockets. No event log, sequence, schema change, or broker is introduced.

`viewer/live/delivery.rs` reads one coherent metadata snapshot: current-file results and aggregate counts/closure. Browser refreshes are serialized and coalesced over 200 ms. Reads overtaken by a save or navigation are discarded and repeated; read requests time out after ten seconds, while uncertain writes retain existing review semantics. Clean rows update in place; dirty/uncertain rows retain their original revision and require Review. Source-hash changes disable writes and request a workspace reload. Replacing a local directory during execution is outside the supported writer contract; source editing remains future work. Network reconnects resync automatically, but restarting the helper/service rotates its token and requires a workspace reload.

## Future integration boundaries

- **Synchronization proposal:** fetch/poll, later webhooks; validate exact commits and conditionally advance acceptance. Duplicate/delayed work must not replace newer state. Git merge and DB acceptance are separate transactions; Git indexes must be rebuildable and metadata needs recovery beyond Git content.
- **Remaining standalone integration:** the shared UI now runs over local directories as well as PostgreSQL; offline CLI commands still need no server. Import currently requires Git objects even for a previously stored catalog; offline verification against retained catalogs is deferred.
- **Agreed editing direction:** immutable starting catalog, patch base initially pointing to it, and run-specific document-version overrides. Save/apply merges against the expected open-document revision. Fingerprint opening-row instruction text excluding ID, path, and offsets. Generate patches from the base; advance it only after reviewed three-way integration of base/working/new accepted source. Resolve conflicts explicitly and preserve closure. Working membership, deleted rows, and manual tested-version references remain undesigned.

Brokers, microservices, Kubernetes, and custom Git hosting are outside the implemented stack. Native Windows does not require Docker/WSL.
