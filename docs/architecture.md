# Architecture and engineering decisions

Rust modular monolith, explicit types/data flow, and shared domain operations across interfaces. Separate responsibilities do not require separate crates or provider traits. [Product](product.md) owns behavior; [roadmap](roadmap.md) status; [CLI](cli.md) command/wire contracts.

## Code structure and stack

The Rust crate contains Markdown parsing and catalog validation, Git CLI reads, and SQLite execution storage. The qar binary adapts those rules to the CLI.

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

The execution model separates the working catalog, mutable execution state, and portable closed-run records. The [product workflow](product.md#local-run-workflow) defines what users retain.

### Creation and workspace matching

Use the filesystem loader and complete publish validation on the working tree. Capture ID, opening-line label and original relative path from the same parsed input. Persist the run and its complete membership atomically. New runs carry no Git reference, source blobs, hashes, or byte ranges. Existing immutable Git reads remain useful for explicit revision validation.

The desktop extension keeps one active run per workspace folder and invokes qar directly. The catalog index covers unopened files and supplies UTF-16 ranges and text fingerprints. For dirty documents, qar substitutes editor buffers for matching managed Markdown paths before parsing and checking duplicate IDs. The extension only paints ranges against matching editor text. Managed-file and configuration events schedule re-indexing. Database changes refresh compact run status and progress, with full annotations for visible checklist rows. A periodic database read backs up file events.

Editor result commands pin the run and case under the cursor. They re-index the saved catalog and any overlays, and require a unique saved ID in the same file before writing. Metadata errors that could hide IDs block editor writes. SQLite checks openness and the expected result revision in the same transaction as the write. An edit submits the revision observed when its prompt opened. Outcome changes preserve details inside the transaction. After conflicts or uncertain delivery, the extension refreshes the saved result and retains the draft in memory for explicit review.

### Local storage

Use one Git-ignored SQLite database per checkout at `.qar/runs.db`. Linked worktrees keep independent runs. Offline allocation still shares its counter and lock in the Git common directory.

| Record | Contents |
| --- | --- |
| Run | UUID, optional name, creation and closure timestamps |
| Member | Run UUID and case ID as key, stored label and original path |
| Result | Reference to a member, status, JSON details, revision, execution source, writer snapshot with update time |

Reuse the domain checks in `result_policy.rs`. Serialize closure and writes through short immediate transactions, check openness, membership and expected revision, and update one result row. Concurrent first writes yield one winner. A stale write or failed transaction leaves saved state intact. Keep Markdown reads and parsing outside this path.

The native executable bundles SQLite through `rusqlite`. The first increment uses rollback journaling, full synchronization and a two-second busy timeout. Case reads return progress and filtered annotations from one read transaction. Measure contention, query latency and WAL behavior on Windows and Linux before introducing change cursors or switching journal mode.

### Export and history

Export versioned JSON with every member and its final annotation. Read under one SQLite transaction, verify closure, then write and sync a temporary sibling file and publish it without replacing the destination. Archives contain labels and paths. They need no Git content, source blobs, or runtime helper. A static HTML report from the same data is a future increment.

For future history, deduplicate identical records by run UUID and content. Surface conflicting copies of a UUID for review. Keep repository archives outside the managed catalog.

## Local identity and execution source

`local_identity.rs` validates the user configuration and snapshots the submitting writer and update time on each successful result change. Configuration writes use a native lock and atomic file replacement. A process-scoped `QAR_CONFIG_FILE` allows an agent to use a separate profile.

Execution source records the method that produced the current outcome. A coding agent that runs a deterministic test is the writer and records `automation`. A tool-driven check interpreted by the agent uses `agent`. Comment edits preserve the source, while resets clear it. Attribution and execution source carry no information about the wording tested.

`allocation.rs` keeps the counter and lock in the Git common directory. It reads `qar-local.json` only when reconciling a pending seed. The counter records that reconciliation so later allocations can proceed without the old Git object. This state is independent of SQLite and archives.
