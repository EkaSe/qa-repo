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

Axum/Tokio handle HTTP/async I/O; SQLx uses parameterized runtime-checked SQL without ORM/query macros, a build-time DB, or generated query metadata. Git/filesystem work stays on blocking workers. Rust generates UUID v4 identifiers without a DB extension; SHA-256 identifies document bytes. Tower is test-only. REST/JSON is selected; add Utoipa/OpenAPI when endpoints stabilize. WebSockets are future notifications, not concurrency control.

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

Migrations 2–5 define seven application tables. Catalog/document/index rows are append-only through the API; administrative SQL is outside that guarantee.

| Table | Columns and constraints |
| --- | --- |
| `projects` | UUID `id`, unique `repository_key`, `repository_path`, `published_branch`, nullable `accepted_commit`, monotonic bigint `acceptance_revision` |
| `document_versions` | Bigint `id`, `project_id`, unique project-scoped SHA-256 `content_hash`, complete `source_bytes` (`BYTEA`) |
| `catalogs` | UUID `id`, `project_id`, `commit_id`, committed `managed_directory`, `index_version`; unique project/commit/index version |
| `catalog_documents` | `project_id`, `catalog_id`, unique catalog-relative `path`, `document_version_id` |
| `catalog_cases` | `catalog_id`, unique catalog `case_id` string, `document_path`, inclusive `source_start`/exclusive `source_end` byte offsets |
| `runs` | UUID `id`, `project_id`, `starting_catalog_id`, UTC-aware `created_at`, nullable UTC-aware `closed_at`, optional `origin_commit_id` provenance when import verifies against another commit |
| `run_results` | Primary key `(run_id, case_id)`, derived `catalog_id`, four-value `status`, nullable JSON `details`, positive bigint `revision` |

Composite foreign keys prevent cross-project catalogs/documents and bind results to their run's starting cases. This membership constraint must evolve before editable runs add cases.

Hash complete original UTF-8 bytes, including whitespace, line endings, metadata, and context-only documents. Paths stay on catalog entries so renames reuse bytes. Verify exact bytes on hash reuse; fail on collision. `BYTEA` preserves UTF-8 NUL that PostgreSQL `TEXT` cannot store. Ranges identify complete items, not future opening-row fingerprints. `index_version` identifies interpretation; parser changes must not silently replace retained indexes.

Details use opaque PostgreSQL `JSON`, serialized/read as text in Rust. This preserves Serde strings including escaped NUL that JSONB rejects; no SQL JSON operators/indexes or new driver feature is needed. Revisions use signed bigint; exhaustion fails without mutation.

## Acceptance and transactions

Acceptance reads the configured `refs/heads/<branch>`, validates committed content, and conditionally updates its hash/revision. It stores no snapshot. A slow validator cannot replace acceptance advanced since it started. This pilot's local branch is publication authority, without remote-push proof/synchronization. A moving ref may change after observation; acceptance names the exact validated commit. Project inspection reports the observed discrepancy.

The first run for an accepted commit reads/validates Git objects before opening a transaction. Under a project-row lock, recheck acceptance revision and insert missing document versions, catalog/index, and run together. Concurrent creators converge; failure leaves no partial snapshot. Later runs reuse storage without Git; first materialization still requires its objects. Run reads use one read-only repeatable-read transaction for coherent source/state/results.

Result writes and closure lock the same project-scoped run row with `FOR UPDATE`. Check openness, membership, and per-result revision under that lock. Record uses INSERT; overwrite uses conditional UPDATE. Closure sets its time once. An overlapping write commits before closure or fails as closed. Different cases have independent revisions but briefly serialize on the run lock. See [result invariants](product.md#runs-and-results) and [wire errors](cli.md#results-and-closure).

Result DTOs always report execution version unknown; no tested-version column exists. Immutable run source cannot establish executed wording. Tested-version claims are rejected. Lost mutation responses remain ambiguous: clients disable automatic retries; listing helps inspect state, while automated reconciliation/idempotency remain undesigned.

Only commits used by runs get snapshots. No deletion/GC is implemented. Future cleanup must retain catalogs referenced by runs/patch bases and document versions referenced by catalogs, overrides, tested versions, or deleted rows.

## Standalone directories and portable data

Portable v1 is a validated manifest plus exact UTF-8 sources, without database row IDs or machine paths. Disk layout is `run.json`, immutable `documents/<sha256>.md`, an ignored `.qar.lock`, and `.gitignore`. Paths live in the manifest; blobs deduplicate within a bundle and Git can reuse identical blobs across run directories. Full replacement switches the manifest to the incoming run; unused old blobs may remain and are not part of its logical contents. No merging or automatic GC occurs.

One manifest contains both state and results so closure/result writes need one publication point. Native `File::try_lock` serializes cooperating processes; a busy lock fails explicitly and is released when its handle/process exits. Write/sync a unique temporary file beside the target, then rename; immutable blobs are published first. Failed staging leaves the prior manifest authoritative. Leftover temporary/unreferenced files can survive a crash; this is not a PostgreSQL-level power-loss durability guarantee. Reject symlinks/reparse points, parent traversal, unexpected entry types, and unrelated destination content; trusted-local metadata race limits still apply.

Local acceptance saves a versioned full hash/branch in the Git common directory (`qar-local.json`), guarded by a separate native lock. Creation reads that accepted commit and committed configuration, never a moving revision expression or worktree draft. Invalid newer content preserves acceptance. Saved run reads/execution need neither Git nor a service. Chrono with only `std` formats/parses portable UTC timestamps; native standard-library file locks coordinate local writers.

`result_policy.rs` supplies pure writable/revision checks to memory, PostgreSQL, and directory models; backends own locking/atomicity. Portable validation verifies hashes, reparses source in publish mode, and checks the complete case index, membership, positive signed-bigint-compatible revisions, timestamps, and unknown execution-version labels. It validates contents, not membership in a project's published history. Local and service exports use the same bundle conversion and artifact confirmation helper. A reviewed fingerprint is rechecked under the file lock; no broad force flag bypasses stale confirmation. Identical exports are no-ops. Existing unrelated/corrupt destinations are refused rather than deleted.

Run listing uses a project-scoped `(created_at, id)` descending keyset cursor and a migration-4 ordering index. It limits candidate runs before aggregating case/status counts, with no source/details reads. A single statement gives coherent counts within each page; pages are live, not a long-lived snapshot. Axum's query extractor validates pagination; no new storage tables are introduced.

Database import reads any selected commit in the registered project repository, validates in publish mode, and compares the complete managed documents, exact bytes, and index before storage. CLI preview resolves a moving revision once and submits its full hash. Under project-then-run locks, import rechecks the reviewed destination fingerprint and atomically stores/reuses the verified catalog, replaces results, and sets state. Failures roll back everything. No acceptance change occurs. Identical imports are no-ops, including closed destinations; differing closed destinations are rejected. `commit_id` describes imported documents; optional `origin_commit_id` retains the original source hash as archive-supplied provenance, not a verified ancestry claim. Timestamps normalize to database microseconds. Whole-run replacement retains incoming result revisions; old clients must refresh afterward, as result revisions alone cannot distinguish separate archive copies or replacement generations. Future editable imports can add working overrides without admitting unverified content to shared catalogs.

## Service operation and trust

The read-only viewer uses pulldown-cmark HTML rendering and embedded CSS, plus small nonce-authorized scripts for file selection and annotation alignment. An entry HTML page contains only the file tree and one sandboxed frame; separate document pages load on selection. Each document is rendered continuously, with case anchors aligning ID/status columns on the left and one-line comments on the right. No source is embedded in the entry page. Run-wide aggregate counts produce a compact result bar without loading document pages. CSS variables and pointer/keyboard separators resize columns; metadata hover/focus highlights only annotation cells. Sandboxed pages exchange layout preferences with the exact parent/frame windows via validated messages; preferences stay in memory. Export still reads/validates the complete portable bundle once; this is browser-level lazy loading, not lazy database acquisition. Raw HTML is escaped, comments omitted, images reduced to alt text, and only HTTP/HTTPS/mailto links enabled. CSP permits only generated scripts and local document frames; no API calls or framework are involved. Keep the entry file and its companion folder together. Output is create-new and outside standalone run directories; future browser writes remain undesigned.

Service/client commands create Tokio runtimes; init/validation stay synchronous. Startup binds loopback, connects a pool, and verifies embedded migrations before serving. SQLx migration locks/checksums stay enabled. Installed binaries need no migration directory. Apply new migrations rather than edit applied ones; setup/tests live in [development](development.md#local-postgresql-service).

Bounds: five connections, five-second connect, two-second acquire/readiness probe, 15-second migrations, ten-second request drain, five-second pool close, and five-second runtime teardown. Ctrl+C works on Windows/Unix; Unix also handles SIGTERM. Cancelling HTTP cannot cancel an already-running blocking Git subprocess.

Clients use numeric-loopback HTTP, no proxy/redirect/TLS, and a 60-second deadline. Mutations require JSON; browser Origin headers are rejected. This is not authentication. Never expose the unauthenticated API publicly; Git permissions do not protect HTTP. A viewer/public deployment needs origin/authentication design; future Git credentials stay server-side. Debug/errors redact DB settings/raw driver errors; statement logging is disabled. Readiness checks connectivity, not acceptance.

## Future integration boundaries

- **Synchronization proposal:** fetch/poll, later webhooks; validate exact commits and conditionally advance acceptance. Duplicate/delayed work must not replace newer state. Git merge and DB acceptance are separate transactions; Git indexes must be rebuildable and metadata needs recovery beyond Git content.
- **Live delivery proposal:** REST writes plus bounded WebSocket notifications, event revisions, and gap/reconnect resync. Event ordering differs from result revisions; coordinate publication with commits/closure.
- **Agreed allocation direction:** persistent atomic project counter, no initial reservation ledger. Seeding/retries/gaps/offline conflicts remain in the roadmap; retired-ID reuse does not imply recycling.
- **Remaining standalone integration:** a future frontend can reuse portable types/HTTP contracts through a local adapter; the standalone CLI needs no server. Import currently requires Git objects even for a previously stored catalog; offline verification against retained catalogs is deferred.
- **Agreed editing direction:** immutable starting catalog, patch base initially pointing to it, and run-specific document-version overrides. Save/apply merges against the expected open-document revision. Fingerprint opening-row instruction text excluding ID, path, and offsets. Generate patches from the base; advance it only after reviewed three-way integration of base/working/new accepted source. Resolve conflicts explicitly and preserve closure. Working membership, deleted rows, and manual tested-version references remain undesigned.

Brokers, microservices, Kubernetes, and custom Git hosting are outside the implemented stack. Native Windows does not require Docker/WSL.
