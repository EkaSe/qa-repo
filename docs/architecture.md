# Architecture and engineering decisions

Implemented choices are marked below; future mechanisms remain proposals. [Product](product.md) defines behavior; [roadmap](roadmap.md) records scope/approval and open choices. Rust modular monolith, explicit types, and shared domain operations across interfaces are agreed. Separate responsibilities do not require separate crates or provider traits.

## Implemented modules

| Module | Responsibility |
| --- | --- |
| `src/lib.rs`, `identity.rs` | Checklist/step discovery, identity grammar, source ranges, diagnostics |
| `src/editing.rs` | Minimal in-memory insertion of caller-supplied IDs; no allocation/file writes |
| `src/catalog.rs` | Source-independent construction, global ID checks, scope, draft/publish policy |
| `src/filesystem.rs` | Managed-path discovery, link/type checks, UTF-8, selected-file context |
| `src/config.rs` | Strict version-1 TOML config, Git-root discovery, non-overwriting offline initialization |
| `src/git.rs` | Installed Git CLI, immutable local commits, raw tree/blob reads |
| `src/runs.rs` | Accepted snapshots, current results, per-result revisions, closure |
| `src/service.rs` | Localhost HTTP, PostgreSQL pool/migration baseline, health checks, bounded shutdown |
| `src/main.rs` | Offline setup, read-only validation CLI, human/JSON reporting |

pulldown-cmark's events/byte ranges preserve source with a small dependency footprint. qar handles nesting and case semantics without a Markdown AST round trip. serde_json supplies CLI serialization and arbitrary result details; tempfile is test-only. See [Markdown](markdown-format.md) and [CLI](cli.md) for contracts; Rust API comments/tests cover operation-level behavior.

Offline init/config-aware validation is implemented with `toml` (parse/display/Serde/std features, no default feature set) and direct Serde derives, rather than a handwritten configuration parser. Precedence is explicit managed path, then valid root config, then defaults. Working-file discovery needs no Git process; init uses Git to verify the checkout root. Git-configured reads resolve once and read config/case blobs by that commit. Existing path-driven library loaders keep their contracts. Creation inspects each managed component for links/reparse points and uses create-new for config, preserving existing bytes; initial creation plus validation is not atomic, and the trusted-local filesystem race limits still apply. See the CLI reference for schema/errors and partial-failure behavior.

## Catalog loading and validation

Filesystem/Git loaders supply owned source and unique managed-relative paths to the same construction pipeline. Load failures return no partial catalog; semantic errors return candidates with blocking diagnostics. Empty catalogs are allowed. Global diagnostics, not individual Assigned identities, determine uniqueness. Native `PathBuf` sorting is deterministic per platform; identical cross-platform Unicode ordering is not promised.

`read_catalog(root, managed)` trusts the caller-selected root. Managed paths must be nonempty, relative, normal components without parent traversal. Discovery includes hidden entries, parses exact lowercase `.md`, and ignores other regular files. Reject symlinks, Windows reparse points (including junctions/cloud placeholders), and special files throughout the managed path/tree, even non-Markdown. Content must be UTF-8; displayed filesystem paths may be lossy.

`read_selected_catalog` requires existing exact managed-relative Markdown paths without duplicates/absolute paths/parent traversal. It still reads/parses everything: selected errors/conflicts and identity-hiding unselected metadata errors block; unrelated duplicates are suppressed. All documents remain available for locations. This is not incremental-performance or full-catalog validation. Deleted paths are not change operations. A future cached subset must combine changes/deletions/renames with unchanged identity context from one revision.

Loads default to draft. `Catalog::validate(Publish)` adds missing-case-ID errors within scope; steps need no IDs. Reapplying policy does not accumulate errors; returning to draft removes completeness errors without hiding syntax/duplicates. Local checks do not enforce reservations, historical reuse policy, or server acceptance.

Filesystem metadata checks/reads are not atomic or a hostile-filesystem boundary. Hard links, mounts, linked root anchors, path aliases/case/Unicode differences, and concurrent changes are not fully contained. No size/depth limits exist. Loads fail on the first discovery/read error and aggregate semantic errors only after successful acquisition.

## Immutable Git reads

`read_git_catalog(repository, managed, revision)` returns `GitCatalog { commit_id, catalog }`. Git on PATH is required only for these reads; missing Git is a specific error with no working-file fallback.

1. Verify the local repository; reject configured partial/promisor clones to prevent implicit fetching, including with older Git.
2. Resolve once to a full commit ID (`rev-parse --verify` with commit peeling).
3. Locate/traverse the managed tree via `ls-tree --full-tree -z`; read `.md` blobs with `cat-file blob` by object ID.

Use argument arrays without a shell. NUL-delimited records preserve spaces/tabs/newlines. Branches, annotated tags, commit expressions, bare repositories, and repository subdirectory anchors work; option-like revisions are rejected. Replacement objects are disabled and common repository/object environment overrides removed. Other local Git configuration is trusted.

No checkout, index/ref mutation, fetch/push, filters, or line-ending conversion occurs. Ranges refer to committed bytes and can differ from working-file CRLF offsets. The managed tree must exist; an existing tree without Markdown is valid. Reject links/submodules, including non-Markdown. Regular/executable blobs are supported. Managed names/content must be UTF-8; backslash, colon, and ambiguous components are rejected without claiming complete filename portability.

Git reads currently require the full directory (`--revision` cannot combine with `--file`). Complete repositories and locally available shallow history work. Concurrent pruning causes failure, not partial success. One subprocess per tree/blob favors simplicity; batching, caching, timeouts, cancellation, and resource limits are deferred. This is trusted-local functionality.

Agreed future remote integration: keep a bare partial clone per connected remote repository, track its configured published branch, and fetch required managed-directory contents at an exact commit instead of downloading a complete repository. A bare clone has no working tree; partial-clone filtering (for example, `blob:none`) defers file contents. This is not sparse checkout, which limits a working tree rather than object downloads. Git metadata can extend beyond the managed directory; partial clone is not a path-permission boundary. Detect remote filtering support and report incompatibility instead of silently falling back to a full clone. Ref/history limits, managed-blob fetching/batching, credentials, and timeouts require design. The current local reader deliberately rejects partial/promisor clones; remote support is deferred, not implemented. See [Git clone](https://git-scm.com/docs/git-clone) and [partial clone](https://git-scm.com/docs/partial-clone).

## In-memory runs

`AcceptedCatalog::from_published` consumes a Git catalog, checks full scope/hash/path shape, reparses source, and reruns publish content validation. It does not trust public mutable parser fields. The trusted caller identifies the actual stored accepted published commit and matching content; this model does not verify branch eligibility or store acceptance.

`Run::new(&accepted)` shares immutable full documents/case ranges through `Arc`; runs own independent current results. Private fields/read-only accessors protect snapshots. Writes use exclusive `&mut self`; record requires absence, overwrite compares the revision before replacing all fields, closure prevents writes. Revision overflow fails without mutation. No result history, generated run IDs, clearing/reopening, version adoption, or freshness transitions are implemented.

A future service must transactionally coordinate writes and closure. Rust borrowing protects this object in one process; it is not shared-client/database concurrency control.

## Implemented service foundation

`qar serve` builds a Tokio runtime only for the service command. Axum serves loopback IP addresses only, default `127.0.0.1:8080`; `QAR_LISTEN_ADDR` may select another numeric loopback address/port. PostgreSQL settings come from `DATABASE_URL`, never repository configuration, command-line credentials, or automatically loaded `.env`. SQLx enables only PostgreSQL, Tokio, rustls TLS, and migrations; no ORM/query macros or build-time database is needed. Tower utilities are test-only for handler requests. Database options/debug/errors never expose URLs/passwords, and SQL statement logging is disabled. HTTP startup errors are stage-specific; raw database errors are intentionally not printed.

Startup binds the local listener, connects with a five-connection maximum pool (five-second overall connection deadline, two-second acquisition timeout), and applies/verifies embedded versioned SQL with a 15-second migration deadline before serving HTTP. `migrations/0001_service_foundation.sql` is a no-op SQL baseline; SQLx creates `_sqlx_migrations` with version/checksum state. No application tables or project/run schema are introduced. Reviewed migrations are embedded explicitly through `include_str!` and `Migration::new`, so installed binaries need no migration directory. SQLx's migration locking/checksums remain enabled; incompatible or failed migrations stop startup.

`GET /health/live` returns 200 while serving, independent of PostgreSQL. `GET /health/ready` probes `SELECT 1` with a two-second deadline, returning 200/ready or 503/not_ready with `database_unavailable`. It indicates connectivity, not project readiness, catalog acceptance, or a database backup guarantee. Ctrl+C on Windows/Unix and SIGTERM on Unix initiate Axum graceful shutdown. Request draining is bounded to ten seconds, followed by at most five seconds for pool closure; failures return exit 2. Service signals are injectable for cross-platform integration tests. No application routes, authentication, CORS policy, WebSocket protocol, or remote deployment are implemented.

Default tests remain database-independent. The `postgres-tests` feature enables a separate integration target that requires `QAR_TEST_DATABASE_URL` and fails if absent/unavailable. It creates a generated private schema, scopes service connections there, verifies restart/idempotent migrations, checksum rejection, real HTTP readiness and shutdown, and cleans up that schema. It never resets the supplied database or drops another schema. CI runs this suite against PostgreSQL 18 separately from Windows/Linux domain tests. See development.md for native setup.

## Future service — proposals

Selected onboarding separates offline `init` (versioned root `qar.toml`, managed path) from service-backed `connect` (remote-based discovery, optional explicit project URL, local association). The service owns stable project identity; checkout/configuration does not carry a mandatory UUID. Git remote URLs are discovery inputs, not sufficient proof of identity or authorization. Matching must handle supported URL forms/aliases without treating forks as the same repository. Concurrent create must be backed by a database uniqueness rule/transaction rather than a check-then-insert race. Uniqueness is one project per Git repository per service; managed directory and published branch are settings, not identity components. Multiple checkouts of that repository share the project. The exact canonical repository key and alias verification rules remain undecided. Name, filesystem location, and published branch changes must not silently mint a new identity. Default-service lookup, local association storage, and mismatch handling still need contracts. This supersedes the earlier suggestion to put a shared UUID in Git. Offline init is implemented; service connection/registration remain planned.

PostgreSQL is selected for the next persistent service increment: shared transactional state and flexible per-case history queries justify the separate database service. SQL also provides relationship/uniqueness constraints without maintaining equivalent key-value indexes in application code. Embedded SQLite/redb were considered for simpler deployment; PostgreSQL's installation, backups, updates, and test-service setup are accepted tradeoffs. One service/database should hold isolated projects, durable runs/results, snapshots, and acceptance metadata; JSONB is a possible details representation. Native Windows must work without WSL or mandatory Docker. Defer brokers, microservices, Kubernetes, custom Git hosting, and speculative infrastructure.

The selected stack is now integrated for health/service infrastructure: Axum for HTTP, Tokio for async I/O/tasks, SQLx for PostgreSQL pooling/transactions/migrations, and Serde for typed JSON. Use parameterized runtime-checked SQL so compilation needs no live database or generated query metadata; real PostgreSQL integration tests must validate SQL and concurrency. Application commands/queries will use REST-style HTTP/JSON with OpenAPI; CLI clients never access the database directly. Add Utoipa-generated OpenAPI when endpoints stabilize. WebSockets carry live notifications later; endpoint contracts and the event/reconnect protocol still require design. Keep synchronous Git/filesystem work off async request-processing threads. These library/API choices do not approve the application schema or entire service scope.

Proposed synchronization: fetch/poll the published branch, later add webhooks triggering the same operation. Validate an exact commit and atomically advance catalog/hash/derived metadata; retain accepted state on failure. Duplicate/delayed triggers must be harmless; older operations must not replace newer accepted state. Git merge and database update are separate transactions. Git indexes must be rebuildable; reservations/acceptance metadata need recovery beyond Git content. Never automatically rewrite history.

Proposed live delivery: REST writes plus WebSocket notifications, run revisions, reconnect/gap resync, and bounded delivery. Event ordering is separate from per-result overwrite revisions. Transactional coordination with closure remains to be designed.

Agreed initial allocation: a persistent atomic project-scoped counter, used by the formatter-like workflow before publication. A reservation ledger is not required initially. Counter initialization/advancement around existing or manually supplied IDs, retries, gaps, offline numbering, and housekeeping still need bounded rules. Payload-bound idempotency and richer reservation records remain later proposals. Retired-ID reuse does not imply allocator recycling.

Proposed source submission: retain source base and originating run/case, show minimal diffs, validate, then branch/commit/push and open a PR/MR through a provider API. Recheck conflicts around publication. Track pending/failed/accepted operations and make completion retry-safe. Acceptance and originating-run adoption are separate coordinated actions; respect closure and intervening results/version switches. Content fingerprints are proposed for detecting newer cases; scope/formatting semantics remain undecided. Store paths/commits separately from identity.

The initial trust model is localhost development. Authentication is deferred; never expose an unauthenticated write API publicly. Git permissions do not secure HTTP. Broader deployment needs a separate security decision; eventual repository credentials remain server-side with minimal permissions.
