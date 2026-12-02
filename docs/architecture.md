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

`AcceptedCatalog::from_published` currently checks scope/hash/path shape, reparses public mutable inputs, and reruns publish validation; it does not itself prove publication or acceptance. Its name/caller contract are legacy: migration should expose a validated catalog without implying project-wide acceptance authority. In-memory `Run` shares immutable documents/ranges through `Arc`; private fields protect snapshots and `&mut self` serializes local writes. This borrowing guarantee does not extend across clients; PostgreSQL provides persistent coordination.

Local registration keys the canonical Git common directory, so linked worktrees converge. Conflicting branch settings fail. Service UUIDs are independent of paths; separate-clone matching/relocation remain unresolved. This physical key is not the future remote identity/authentication policy. Remote uniqueness needs verified aliases and a DB constraint, not check-then-insert. See [onboarding behavior](product.md).

## Persistent schema

Migrations 2–11 currently define seven application tables. This is the implemented schema, not the proposed migration. Catalog/document/index rows are append-only through the API; administrative SQL is outside that guarantee. The target design retires `projects.accepted_commit` and `acceptance_revision` as creation authority, preserving existing runs and catalog references.

| Table | Columns and constraints |
| --- | --- |
| `projects` | UUID `id`, nullable unique legacy `repository_key` / nullable `repository_path`, exact unique nullable `repository_url` (migration 11), `published_branch`, nullable `accepted_commit`, monotonic bigint `acceptance_revision`, decimal-text `allocation_counter` (migration 9) |
| `document_versions` | Bigint `id`, `project_id`, unique project-scoped SHA-256 `content_hash`, complete `source_bytes` (`BYTEA`) |
| `catalogs` | UUID `id`, `project_id`, `commit_id`, committed `managed_directory`, `index_version`; unique project/commit/index version |
| `catalog_documents` | `project_id`, `catalog_id`, unique catalog-relative `path`, `document_version_id` |
| `catalog_cases` | `catalog_id`, unique catalog `case_id` string, `document_path`, inclusive `source_start`/exclusive `source_end` byte offsets |
| `runs` | UUID `id`, `project_id`, `starting_catalog_id`, UTC-aware `created_at`, nullable UTC-aware `closed_at`, optional `origin_commit_id` provenance when import verifies against another commit, nullable `name` display label (migration 8), nullable `source_branch` descriptive provenance (migration 10) |
| `run_results` | Primary key `(run_id, case_id)`, derived `catalog_id`, five-value `status`, nullable JSON `details`, positive bigint `revision`, nullable JSON `attribution` (migration 7) |

Composite foreign keys prevent cross-project catalogs/documents and bind results to their run's starting cases. This membership constraint must evolve before editable runs add cases.

Hash complete original UTF-8 bytes, including whitespace, line endings, metadata, and context-only documents. Paths stay on catalog entries so renames reuse bytes. Verify exact bytes on hash reuse; fail on collision. `BYTEA` preserves UTF-8 NUL that PostgreSQL `TEXT` cannot store. Ranges identify complete items, not future opening-row fingerprints. `index_version` identifies interpretation; parser changes must not silently replace retained indexes.

Details use opaque PostgreSQL `JSON`, serialized/read as text in Rust. This preserves Serde strings including escaped NUL that JSONB rejects; no SQL JSON operators/indexes or new driver feature is needed. Revisions use signed bigint; exhaustion fails without mutation.

## Legacy acceptance and current transactions

The next two paragraphs describe shared service creation, which still uses acceptance pending its separate cutover. Standalone creation already resolves/validates source per request.

Acceptance reads the configured `refs/heads/<branch>`, validates committed content, and conditionally updates its hash/revision. It stores no snapshot. A slow validator cannot replace acceptance advanced since it started. This pilot's local branch is publication authority, without remote-push proof/synchronization. A moving ref may change after observation; acceptance names the exact validated commit. Project inspection reports the observed discrepancy.

The first run for an accepted commit reads/validates Git objects before opening a transaction. Under a project-row lock, recheck acceptance revision and insert missing document versions, catalog/index, and run together. Concurrent creators converge; failure leaves no partial snapshot. Later runs reuse storage without Git; first materialization still requires its objects. Run reads use one read-only repeatable-read transaction for coherent source/state/results.

Result writes and closure lock the same project-scoped run row with `FOR UPDATE`. Check openness, membership, and per-result revision under that lock. Record uses INSERT; overwrite uses conditional UPDATE. Reset is an overwrite to `not_run`, retaining details supplied by the UI and incrementing the revision rather than deleting the row. Absence and explicit `not_run` both count as unexecuted. Closure sets its time once. An overlapping write commits before closure or fails as closed. Different cases have independent revisions but briefly serialize on the run lock. See [result invariants](product.md#runs-and-results) and [wire errors](cli.md#results-and-closure).

Result DTOs always report execution version unknown; no tested-version column exists. Immutable run source cannot establish executed wording. Tested-version claims are rejected. Lost mutation responses remain ambiguous: clients disable automatic retries; listing helps inspect state, while automated reconciliation/idempotency remain undesigned.

Only commits used by runs get snapshots. No deletion/GC is implemented. Future cleanup must retain catalogs referenced by runs/patch bases and document versions referenced by catalogs, overrides, tested versions, or deleted rows.

## Creation-time acquisition design

Shared creation uses service `projects.published_branch`. Standalone selection reads the checkout's `qar.toml`, with optional `[local]` / `default_branch`. These are separate authorities; service selection ignores the local default, even when it appears in the selected commit. Explicit local `--branch` / `--revision` are mutually exclusive and do not persist changes to either default. No machine-level branch override is introduced.

Local selection has two configuration phases: use the checkout config only to obtain a missing explicit selector, resolve once, then read configuration/managed source from that exact commit for validation. The selected commit need not contain `[local]`; do not recursively select a different source from its config. Explicit selectors bypass the need for a checkout default, but not selected-commit configuration validation. Existing validation commands retain their configuration/error rules. Missing defaults fail with instructions to configure one or supply a selector; legacy `qar-local.json` and HEAD are not fallbacks.

Inspect relevant staged/unstaged/untracked changes in root `qar.toml` and the selected managed directory (also the checkout managed directory when different). Report paths, not file contents; explain that source edits are excluded. An uncommitted checkout default is used for selection, while uncommitted managed-path/content changes are not used for source validation. This warning is informational, not a clean-tree requirement. A failed inspection must be reported rather than claiming the checkout is clean; it must never cause use of working source.

Agreed direction: no background Git fetch/poller or separate acceptance step. Default shared creation must fetch the configured published branch successfully, resolve its observed head once to a full commit ID, validate the complete committed managed catalog, and create the run. Standalone creation resolves its configured local branch or explicit revision without network access. Explicit remote mutable refs require fresh targeted acquisition; an immutable ID already readable in the configured repository need not fetch unrelated refs. Required acquisition/resolution failure is fatal even if older snapshots exist. Committed configuration and Markdown come from the selected commit, never working-file substitutes.

Once observed, pin the commit through validation/materialization; later ref movement does not redirect or invalidate this request. Concurrent requests may legitimately use different observed heads, including rewrites/rewinds. Serialize service-owned fetch/ref updates per repository or isolate request refs so another fetch cannot change the chosen observation. There is no global acceptance ordering or branch-rewrite approval. Existing run reads/resume/export use saved data without source Git access; audit standalone open/list discovery for incidental Git calls too.

Acquisition/validation happens before the DB transaction. Retain the project-row lock for isolation, settings recheck, catalog deduplication, and atomic run creation, not for acceptance-revision checks or long network operations. Recheck captured repository/branch settings before inserting. `runs.starting_catalog_id -> catalogs.commit_id` already records the exact starting commit. Acquisition/validation failures create no run/partial catalog, although downloaded cache objects may remain. Lost responses after commit remain ambiguous; no automatic creation retries.

Cache reuse requires the same project, exact commit, managed configuration, and applicable parser/index/validation policy; it never excuses fresh default-branch acquisition. `index_version` alone cannot certify every future validation rule. For the first increment, revalidate complete cached bytes and check their index instead of adding validation-certificate storage. Stored `managed_directory` is not the root `qar.toml` source: reacquire/check committed configuration (or its absence) at that same commit until a reviewed stored-config/certification contract exists. Version changed interpretations rather than rewriting old indexes. Existing runs remain readable independently of new creation eligibility.

### Proposed selectors and acquisition limits

The separate remote acquisition proof implements the remote selector rules below; ordinary local readers remain network-free. Shared creation is not connected to the proof yet.

| Context | Explicit revision support |
| --- | --- |
| Standalone/local adapter | Single-commit Git revisions already resolvable locally: `HEAD`, refs, full/unambiguous abbreviated IDs, ancestry expressions. Reject ambiguous names, ranges, non-commit objects, and option-like/control-containing input. Never fetch. |
| Remote acquisition proof | Full 40/64-character IDs and named branches/tags (`refs/heads/...`, `refs/tags/...`, or uniquely matching short names), peeling annotated tags to commits. Initially reject ambiguous names, abbreviated IDs, ambient bare-cache `HEAD`, reflogs, ancestry/history-search expressions, and arbitrary refspecs. A client can resolve expressions locally and submit the full ID. |

Unavailable history or a server refusing an object ID is an explicit failure, not automatic deepening/history search or substitution. Preserve existing validation/import syntax unless separately changed. References: [Git revisions](https://git-scm.com/docs/gitrevisions), [fetch](https://git-scm.com/docs/git-fetch).

Remote acquisition is a separate adapter in `remote_git`: service-owned bare partial clones, verified filtering support, explicit acquisition of selected commit/tree metadata plus root `qar.toml` and managed Markdown blobs, and no unintended lazy network access during parsing. Its fetch scope is one selected tip at depth 1, without wildcard/all-refs mirroring, automatic deepening, unrelated blobs, or full-clone fallback. Metadata may extend beyond the managed path. The current reader deliberately rejects promisor repositories; do not simply remove that guard. See [partial clone](https://git-scm.com/docs/partial-clone).

Proof defaults: 120 seconds per acquisition, 10 MiB per source blob, 100 MiB source including configuration, 10,000 Markdown files, 100,000 inspected tree entries, 8 MiB per tree command, and bounded ref/diagnostic output. Object sizes are checked before reading source into memory. A requested blob must first be downloaded to discover its size. The 256 MiB cache-growth budget is sampled during commands and checked at completion; it may overshoot and is not a hard network-byte/disk quota. Git owns transport/indexing, so memory during Git decompression is not bounded by source-read limits. Approved localhost pilot policy: proceed with these safeguards for trusted configured repositories. Strict network/disk/memory quotas are deferred and are not an activation prerequisite for this pilot. Do not describe the safeguards as production resource isolation or expand the public trust boundary. These limits do not constrain retained-run reads.

### Private access and acquisition proof

The service account supplies Git credential helpers for HTTPS or an OpenSSH agent/configuration for SSH. qar stores no credential, accepts no passwords/tokens/query strings in remote URLs, and never returns raw Git output in errors. HTTPS userinfo is rejected; SSH usernames are allowed. Git terminal/askpass/GCM interaction is disabled. OpenSSH uses BatchMode and strict existing known_hosts; custom SSH command wrappers are not supported in this increment. Establish credentials and host trust separately as that OS account. Repository access credentials are independent of run executor attribution. See [Git credential helpers](https://git-scm.com/docs/gitcredentials) and [lazy-fetch control](https://git-scm.com/docs/git/2.48.0).

The adapter requires Git's --no-lazy-fetch support (2.45+ recommended). It verifies protocol-v2 filter capability before initializing/fetching a bare repository; unsupported filtering fails without an unfiltered attempt. A selected advertised ref is pinned to its object ID before fetching, including named annotated tags; no re-resolution to a later tip, history deepening or old-catalog fallback. Explicit object IDs must name commits. Cache acquisitions serialize under a native lock and bind the cache marker to one credential-free remote URL. Cache paths do not identify projects. The server advertisement chooses the cache object format; a mismatched explicit ID fails before initialization. Checkouts/unrelated directories are rejected before lock creation. Only managed Markdown and root configuration blobs are fetched explicitly; normal local/promisor rejection is unchanged.

Child processes have a common deadline, bounded stdout/stderr, and process-tree cancellation (Unix process group; Windows taskkill /T). The localhost pilot uses trusted credential helpers that cooperate with noninteractive operation. Stronger isolation for detached helpers and strict transport quotas are deferred; exposing the service publicly remains outside scope. Failed acquisition may retain downloaded cache objects, but creates no run/catalog row. Cache retention/GC remains deferred. No database migration, service route, remote registration, or acceptance removal is part of this proof.

### Migration contracts

| Current implementation | Required migration |
| --- | --- |
| `service/catalogs.rs::{accept,create_run}`, `service.rs::{get_project,create_run}` | Replace acceptance/CAS and discrepancy fallback with a source request, pinned resolution, complete validation, and phase-specific diagnostics; retain project isolation and deduplication. |
| `service/catalogs.rs::register`, `projects.repository_key/repository_path/published_branch` | Local registration currently requires a checkout/common-directory identity. Remote source association and a service-owned bare cache need explicit settings migration, preserving project UUIDs/namespace and existing runs. A cache path must not become repository identity; do not equate forks or silently merge projects. |
| `config.rs::RepositoryConfig` | Implemented optional table/field extends version 1, preserving old files and strict unknown-field rejection. Older executables reject the extension. Missing defaults do not break validation, service selection, explicit selectors, or old committed configs. |
| `git.rs`, `directory.rs::{LocalAcceptance,acceptance,create}`, `local_workflow.rs`, `cli/local_lifecycle.rs`, `cli/local.rs` | Replace saved accepted hashes/confirmation with two-phase config selection; add mutually exclusive creation selectors to start and run-create, remove `--accept`. Strict branch lookup, one resolution, source diagnostics, and Git-free resume are required. Legacy metadata cannot supply a default. |
| `cli/service_client.rs` | Remove pre-create accepted/published-state inspection and acceptance commands. Use optional `revision` with fresh configured-branch selection as the default; breaking API changes are allowed without a compatibility discriminator. |
| `service/allocation.rs`, `allocation.rs` | Both seed from accepted commits today. Preserve high-water marks and migrate that dependency before deleting metadata. Proposed replacement: retained validated catalogs/legacy known IDs, then advancement on catalog materialization. Missing legacy seeds require diagnostics, never reset/recycling. Online checkout/common-directory matching also assumes a shared filesystem; preserve/review association checks when introducing a bare cache, rather than trusting a supplied project UUID. |
| `runs.rs`, `portable.rs`, stored run/catalog rows | Clarify/rename the validated-catalog boundary without an API compatibility alias. Keep IDs, sources, indexes, results, attribution, closure, and v1/v2/v3 archive reading. Per-run branch provenance is implemented below; never overload `origin_commit_id` or change catalog identity. |
| `service/imports.rs` | Keep fresh upload UUIDs and exact valid-commit/source agreement. Moving project storage to a promisor cache needs explicit acquisition/reader compatibility; do not weaken verification, silently change import revision syntax, or allow run-specific edits as a side effect. |

Keep old fields only while data migration/allocation consumers still need them, never as creation authority. Preserve allocation seeds before removal; do not silently copy a legacy saved branch into tracked configuration. API fields/endpoints can be removed directly; no staged API compatibility layer is required. Apply new migrations, never edit applied SQL or rebase retained runs. The bounded sequence and data-preservation gates are in [roadmap](roadmap.md#creation-migration-proposal).

### Configuration and provenance storage

Implemented: keep `version = 1` and add optional `[local]` / `default_branch`, following the existing optional `allocation_mode` extension. Reject wrong types, unknown keys, and invalid relative branch names; absence remains valid configuration but requires an explicit selector for local creation. The service ignores the local branch for selection and does not check whether it exists. Normal config syntax/type validation still applies. Branch switches may change this tracked local default intentionally; machine overrides remain deferred.

Approved and implemented: nullable `source_branch` on each run and portable manifest, plus portable format 4 when present. Use a relative branch name for default/`--branch` selection and explicit revisions that directly identify an unambiguous branch tip; otherwise leave it unknown. Do not infer a branch from ancestry or `branch --contains`. Keep the exact commit authoritative. Store this on runs, not shared catalogs: several branches can select the same commit. Existing DB rows and v1–3 archives have unknown provenance; do not backfill from today's settings. No source lookup is needed to resume a run after a branch is removed.

Manifest validation/fingerprint version selection, migration 10, create/read/list/export DTOs, and directory writes preserve this together so result updates/closure/transfer cannot discard provenance. Uploads remain create-only and verify exact content/commit; an archive branch is descriptive input, not verified branch ownership or current-tip proof. Retargeting rule for upload `--revision`: clear `source_branch` if the verified commit differs, keeping `origin_commit_id` under its existing meaning. Do not repurpose that field as a branch or patch base. This storage/version change does not include editor or merge schemas.

## Remote project settings

Migration 11 adds repository_url with C collation and a unique index; local key/path become nullable as a pair, and every project must have a local pair or URL. URLs are validated using the acquisition adapter but stored exactly as supplied: no canonicalization, HTTPS/SSH equivalence, redirect/fork matching, credential storage, or network access during registration. Repeated concurrent registration of an exact URL converges on one UUID; different branch settings conflict. URL replacement and branch updates are deferred rather than silently overwriting settings.

QAR_GIT_CACHE_DIR is an optional absolute service setting. Remote registration requires it; the cache location is root/project-UUID, derived rather than persisted or used as repository identity. No directory or Git clone is created by settings registration. Changing the service root does not change project identity or move caches automatically.

An explicit project_id associates a legacy project, preserving its UUID, local key/path, accepted metadata, runs and catalog references. Before the row update, load any accepted catalog not already materialized to seed its maximum ID. Under the project-row lock, recheck acceptance, preserve the live counter and all known catalog IDs, then set the URL/branch and advance the legacy revision to invalidate in-flight acceptance/creation. Missing unmaterialized source prevents association; never seed from zero by guessing. A URL already assigned elsewhere causes a conflict, never a project merge. Legacy metadata remains migration input, not remote creation authority.

Remote-configured projects report remote_configured. Remote creation uses the acquisition adapter outside the database transaction, then rechecks URL/branch/revision under the project lock. Cached catalog bytes/index/managed directory are compared with the freshly validated snapshot; mismatch fails. Catalog/run insertion, branch provenance and counter advancement commit together. Legacy acceptance, remote imports and online allocation remain blocked until their own migration. Import rechecks source state under the project lock; allocation uses that same lock; acceptance/creation use the bumped revision guard. Saved run reads/results/closure/list/export stay available. Unassociated legacy projects retain their existing workflow. This increment configures metadata only. Shared remote creation uses the approved localhost resource policy; imports and checkout association remain separate increments.

## Working documents and patch bases

Future increments requiring bounded approval: retain immutable starting and patch-base catalogs, initially identical. Run-specific immutable document-version overrides form the editable working copy without copying every starting document. Saves require expected document revisions and the existing run-row closure lock; annotation writes retain their own revision checks. The result membership FK currently targets starting cases and must evolve before adding/removing working cases. Retain deleted/ambiguous annotations and last-known text. Draft persistence, invalid-save/execution boundaries, new IDs, and orphan display remain unresolved; never infer attachment by location/wording.

Review/patch generation uses retained base/working bytes, preserving line endings/unrelated text and identifying the base commit. Initially the base is the starting commit. File additions/deletions/renames, path quoting, no-final-newline/NUL handling, and patch-engine choice need a bounded contract with Git-apply round-trip tests. Closure freezes documents and annotations together; patches remain downloadable. Until tested-version tracking exists, execution version remains unknown. Later manual freshness uses opening-row instruction text, excluding ID/path/offsets and surrounding prose/nested steps; commit publication alone is not its key.

Explicit upstream integration completely validates an incoming snapshot, plans a three-way merge of patch base / working / incoming, and rechecks working state and openness before atomic application. Preserve newer annotations rather than copying stale result state from a merge plan. Conflicts/cancellation/concurrent edits leave old state/base unchanged. Only successful integration advances the patch base, never the starting commit. Identical published edits then disappear from pending diffs without making unchanged wording stale. Version portable formats when multiple bases/working documents arrive; never reinterpret legacy `commit_id` as a moving base. Create-only uploads still reject run-specific edits until separately revised.

## Standalone directories and portable data

`local_identity.rs` owns validated user configuration and self-declared writer snapshots. CLI/HTTP adapters resolve it per write, keeping ambient configuration out of pure run models. Native locks and atomic replacement protect configuration updates. Browser and API bodies cannot supply writer metadata; service-side configuration is authoritative only for this single-user localhost mode, not shared authentication. Import stores validated original metadata separately from result details and never upgrades trust.

Portable v1/v2 remain readable; v2 carries self-declared attribution and v3 permits optional run names. Named runs retain v3 when results change. Older binaries reject unsupported versions. Logical fingerprints normalize the version to the fields present, preserving transfer idempotence for equivalent representations. It is a validated manifest plus exact UTF-8 sources, without database row IDs or machine paths. Disk layout is `run.json`, immutable `documents/<sha256>.md`, an ignored `.qar.lock`, and `.gitignore`. Paths live in the manifest; blobs deduplicate within a bundle and Git can reuse identical blobs across run directories. Full replacement switches the manifest to the incoming run; unused old blobs may remain and are not part of its logical contents. No merging or automatic GC occurs.

One manifest contains both state and results so closure/result writes need one publication point. Native `File::try_lock` serializes cooperating processes; a busy lock fails explicitly. A scoped guard explicitly unlocks before closing its handle, preventing duplicated Unix descriptors from extending a completed operation’s lock lifetime. Handle closure remains the fallback on unlock failure. Write/sync a unique temporary file beside the target, then rename; immutable blobs are published first. Failed staging leaves the prior manifest authoritative. Leftover temporary/unreferenced files can survive a crash; this is not a PostgreSQL-level power-loss durability guarantee. Reject symlinks/reparse points, parent traversal, unexpected entry types, and unrelated destination content; trusted-local metadata race limits still apply.

Legacy local acceptance stores a full hash/branch in Git common-directory qar-local.json under a native lock. Standalone creation no longer reads it; legacy readers/writers remain for allocation seeds and migration tests. The checkout default or explicit selector chooses each source. Never use legacy hashes/branches as fallback source/default configuration. Saved run reads/execution need neither Git nor a service. Chrono formats/parses portable UTC timestamps; native locks coordinate local writers.

`local_workflow.rs` owns default storage, targeted Git-ignore append, listing, and current acceptance-based startup preconditions. Migrate those prompts/checks to creation-time resolution while retaining containment/native locking. Existing ancestors are inspected/canonicalized, including Windows short-path aliases. Configuration, ignore edits, and run creation are not one filesystem transaction.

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

- **Remaining standalone integration:** the shared UI now runs over local directories as well as PostgreSQL; offline CLI commands still need no server. Import currently requires Git objects even for a previously stored catalog; offline verification against retained catalogs is deferred.

Brokers, microservices, Kubernetes, and custom Git hosting are outside the implemented stack. Native Windows does not require Docker/WSL.
