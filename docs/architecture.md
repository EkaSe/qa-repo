# Architecture and engineering decisions

Rust modular monolith, explicit types/data flow, and shared domain operations across interfaces. Separate responsibilities do not require separate crates or provider traits. [Product](product.md) owns behavior; [roadmap](roadmap.md) status; [CLI](cli.md) command/wire contracts.

## Code structure and stack

The Rust crate contains Markdown parsing and catalog validation, Git CLI reads, and SQLite execution storage. The qar binary adapts those rules to the CLI. The legacy directory viewer uses Axum and Tokio on loopback with embedded assets. Browser control tests use Node.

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

## Standalone run design

The execution model separates the working catalog, mutable execution state, and planned portable closed-run records. The [product workflow](product.md#local-run-workflow) defines what users retain.

### Creation and workspace matching

Use the filesystem loader and complete publish validation on the working tree. Capture ID, opening-line label and original relative path from the same parsed input. Persist the run and its complete membership atomically. New runs carry no Git reference, source blobs, hashes, or byte ranges. Existing immutable Git reads remain useful for explicit revision validation.

The extension should reuse Rust parsing and identity rules. Build a workspace-wide ID index covering unopened files and overlay unsaved editor buffers for live navigation. Reconcile moves, deletions and branch switches before reporting absence. An incomplete or ambiguous scan must preserve annotations and mark affected matches unresolved. Decide how to handle unsaved buffers at creation before implementing the extension.

Join workspace locations to fixed run membership by ID. Keep ranges transient. Editing Markdown invalidates the workspace index without writing run data. Result writes depend on stored membership and run state. Agents and VS Code use qar operations so clients share revision and attribution rules.

### Local storage

Use one Git-ignored SQLite database per checkout at `.qar/runs.db`. Linked worktrees keep independent runs. Offline allocation still shares its counter and lock in the Git common directory.

| Record | Contents |
| --- | --- |
| Run | UUID, optional name, creation and closure timestamps |
| Member | Run UUID and case ID as key, stored label and original path |
| Result | Reference to a member, status, JSON details, revision, execution source, writer snapshot with update time |

Reuse the domain checks in `result_policy.rs`. Serialize closure and writes through short immediate transactions, check openness, membership and expected revision, and update one result row. Concurrent first writes yield one winner. A stale write or failed transaction leaves saved state intact. Keep Markdown reads and parsing outside this path.

The native executable bundles SQLite through `rusqlite`. The first increment uses rollback journaling, full synchronization and a two-second busy timeout. Case reads return progress and filtered annotations from one read transaction. Measure contention, query latency and WAL behavior on Windows and Linux before introducing change cursors or switching journal mode.

### Export, history and migration

Serialize closed state deterministically into one versioned JSON file with stable case ordering. Include all members, even those without results, plus run metadata and every retained result field. A static HTML renderer can use the same data without a checkout or running helper. Evaluate a single self-contained HTML file.

For future history, deduplicate identical records by run UUID and content. Surface conflicting copies of a UUID for review. Decide how discovery and indexing handle changed or missing archives. Keep repository archives outside the managed catalog.

The repository's retired, result-free directory run can be recreated from the working tree. A directory-run importer is outside scope. Keep offline counter and pending legacy seed reconciliation independent of execution storage. The remaining directory CLI and browser code can be retired after the closed JSON and report workflow is available.

## Standalone directories and portable data

The legacy `qar local` workflow creates directory runs from validated commits. These storage and locking rules apply to that workflow until it is retired.

`local_identity.rs` owns validated user configuration and self-declared writer snapshots. CLI/HTTP adapters resolve it per write, keeping ambient configuration out of pure run models. Native locks and atomic replacement protect configuration updates. The viewer attaches writer metadata from its local configuration. Export preserves validated legacy attribution.

Older portable manifests remain readable. See the [versioned archive contract](cli.md#standalone-runs-and-export). Older binaries reject unsupported versions. Logical fingerprints normalize the version to the fields present, preserving transfer idempotence for equivalent representations. It is a validated manifest plus exact UTF-8 sources, without machine-specific paths. Disk layout is `run.json`, immutable `documents/<sha256>.md`, an ignored `.qar.lock`, and `.gitignore`. Paths live in the manifest; blobs deduplicate within a bundle and Git can reuse identical blobs across run directories. Full replacement switches the manifest to the incoming run; unused old blobs may remain and are not part of its logical contents. No merging or automatic GC occurs.

One manifest contains both state and results so closure/result writes need one publication point. Native `File::try_lock` serializes cooperating processes; a busy lock fails explicitly. A scoped guard explicitly unlocks before closing its handle, preventing duplicated Unix descriptors from extending a completed operation’s lock lifetime. Handle closure remains the fallback on unlock failure. Write/sync a unique temporary file beside the target, then rename; immutable blobs are published first. Failed staging leaves the prior manifest authoritative. Leftover temporary/unreferenced files can survive a crash; recovery uses the last published manifest. Reject symlinks/reparse points, parent traversal, unexpected entry types, and unrelated destination content; trusted-local metadata race limits still apply.

A read-only legacy qar-local.json reader remains solely for offline allocation migration; no acceptance writer remains. Offline counter v2 records that the seed was reconciled, so future allocations no longer need its Git objects. Version-1 counters are still read and upgraded under the allocation lock. Saved run reads/execution need no access to the original Git repository. Chrono formats/parses portable UTC timestamps; native locks coordinate local writers.

`local_workflow.rs` owns default storage, targeted Git-ignore append, listing, and creation-time source resolution. Existing ancestors are inspected/canonicalized, including Windows short-path aliases. Configuration, ignore edits, and run creation are not one filesystem transaction.

`cli/local_lifecycle.rs` owns terminal selection/confirmation. Start/open reuse the foreground localhost viewer and print a URL before launching the system browser (`rundll32` on Windows, `open` on macOS, `xdg-open` on Linux), using argument arrays without a shell. Launch is best-effort and optional; no daemon or new runtime dependency is introduced. The extension helper protocol remains undesigned.

`result_policy.rs` supplies pure writable/revision checks to memory and directory models; backends own locking/atomicity. Portable validation verifies hashes, reparses source in publish mode, and checks the complete case index, membership, positive signed-bigint-compatible revisions, timestamps, and unknown execution-version labels. It validates contents, not membership in a project's published history. Exports use the same bundle conversion and artifact confirmation helper. A reviewed fingerprint is rechecked under the file lock; no broad force flag bypasses stale confirmation. Identical exports are no-ops. Existing unrelated/corrupt destinations are refused rather than deleted.

## Viewer and live delivery

The following describes the existing browser implementation. Future interactive work prioritizes the native VS Code editor.

Offline exports generate an entry page and separate document pages. The interactive loopback viewer shares the Markdown renderer and reads only the selected source. State and live refresh use a locked manifest for counts and active-document annotations. A bounded WebSocket feed sends refresh hints when it observes a changed manifest. Save and close operations validate the run and use the same directory lock. The helper validates origin, numeric host and the per-process request token.

## Standalone execution provenance

The current `attribution.writer` is the latest submitting identity and `attribution.source` describes its trust. A separate optional `execution_source` stores the method that produced the current outcome. Its known values are `manual`, `agent` and `automation`. Missing means unknown, including legacy results. A coding agent that runs an existing deterministic test submits with writer kind `agent` and execution source `automation`. A tool-driven check interpreted by the agent uses execution source `agent`. These declarations are informational.

Use the current identity file and a process-scoped `QAR_CONFIG_FILE` for separate agent profiles. Retain the identity snapshot for the latest update. An executor registry, per-update history and verified identity would add separate concepts beyond the standalone workflow.

| Update | Behavior |
| --- | --- |
| CLI record or overwrite of an outcome | Require an explicit execution source and save it with the outcome, including on a same-status rerun. Reject an omitted or invalid source before writing. |
| Viewer records or changes an outcome | Save `manual`. Compare the requested status with the saved status under the run lock and require the expected revision. |
| Viewer comment or details edit | Preserve the execution source. The submitting actor and update timestamp still change. |
| Reset to `not_run` | Clear the source, retain the result row and its next revision, and retain details according to the existing reset rules. Retained notes describe previous attempts until reviewed or replaced. |
| Conflict, stale revision, wrong run or closure | Preserve the whole saved record. |

The CLI and viewer use the same locked update. Interactive and offline viewers display known execution sources in the status tooltip. When a reviewer reapplies a comment-only draft after a conflict, the draft uses the reviewed revision's status and preserves its source.

Portable v6 stores the field and includes it in canonical fingerprints. V1–5 remain readable with unknown source. A source-bearing write upgrades the manifest to v6. The separate `execution_version` remains `unknown`.
