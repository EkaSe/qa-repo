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

Use the filesystem loader and complete publish validation on the working tree. Capture ID, opening-line label and original relative path from the same parsed input. Persist the run and its complete membership atomically. Runs retain one optional `commit_id`, but no source blobs, hashes of working text, or byte ranges. Existing immutable Git reads remain useful for explicit revision validation.

Creation observes local HEAD outside the database transaction and initializes `commit_id` when available. An unborn repository or failed Git inspection leaves it null. `git status --porcelain=v1 -z` supplies advisory staged, unstaged and untracked change warnings. Explicit binding checks clean current HEAD outside a write transaction, then replaces this reference after rechecking openness and the expected binding revision inside it. Closure can guard that revision. The extension rechecks Git observations after confirmation; this is advisory tracking, not an atomic Git/database snapshot or tested-wording provenance. Reads, results, export and unguarded closure remain independent of Git availability.

The desktop extension keeps one active run per workspace folder and invokes qar directly. The catalog index covers unopened files and supplies UTF-16 marker/comment ranges, case indexes, labels and text fingerprints. For dirty documents, qar substitutes editor buffers for matching managed Markdown paths before parsing and checking duplicate IDs. Managed-file and configuration events schedule re-indexing. Database changes refresh compact run status and progress, with full annotations for visible checklist rows. A periodic database read backs up file events. Each workspace owns a `refresh.js` queue with a 140 ms debounce, serial reads and cancellation. Source invalidation survives result-only events; failed acquisition retries on the next request without a retry loop. Selection changes cancel old reads, and folder/extension disposal clears pending work. Catalog loading and rendering remain in `extension.js`.

Activation remains tied to the QAR view or an explicit command. VS Code language activation cannot match the managed path read from `qar.toml`; opening arbitrary Markdown must not activate QAR. With no selected run, the extension uses each folder's catalog index for browsing and highlights case markers without publishing native result states. Navigation rechecks the indexed file fingerprint and selects the case marker by its file and case index, which works for missing and duplicate IDs.

While a new index is pending, retain tracked decorations and native test ranges. Rebase cached CodeLens positions through editor changes and invalidate them when their marker is replaced. Refresh lenses only when their inputs change. These caches preserve presentation while writes still recheck saved and overlaid identities. Metadata-comment ranges anchor case menus and the sole QAR hover. Gutter decorations carry only ranges and icons to avoid duplicated hover content. Filtering is a view operation over the current catalog and run metadata. A standard VS Code LogOutputChannel records command failures and write outcomes, with read timings at Debug level.

Editor result commands pin the run and case under the cursor. They re-index the saved catalog and any overlays, and require a unique saved ID in the same file before writing. Metadata errors that could hide IDs block editor writes. SQLite checks openness and the expected result revision in the same transaction as the write. An edit submits the revision observed when its prompt opened. Pending preflight reads use a change counter scoped to that workspace’s managed catalog and root configuration. A changed target or run cancels submission with an explicit not-saved message. Outcome changes preserve details inside the transaction. After conflicts or uncertain delivery, the extension refreshes the saved result and retains the draft in memory for explicit review.

#### Native Testing and case details

The Testing controller groups included members by their current checklist file and retains separate Orphaned and Unresolved groups. It uses QAR IDs for matching. Moving a row within a file updates the range. Moving to a different file re-parents the case, which changes VS Code's tree identity while preserving the database result. Dirty buffers use the same overlay, unique saved ID and revision checks as other editor actions. Cases added after creation stay outside the run until explicitly included and have a supplementary gutter marker. Test Explorer supplies the case tree.

The Run profile opens the same result editor for an untouched or recorded case. A file action, rerun or Run All with multiple eligible QAR cases prompts for one case. Dismissing a prompt or cancelling before submission preserves the saved result. A write already submitted may finish, and QAR supplies the refreshed result. VS Code owns global Run All, gutter behavior and save-before-test settings. With `run` as the gutter action, the tested VS Code version's click handler dispatches the Run profile independently of the displayed status. Other extensions can participate in global actions, and multiple controllers on one line can share a gutter control. [VS Code testing guide](https://code.visualstudio.com/docs/debugtest/testing)

Passed, Failed and Skipped map directly. Blocked uses the native Errored state with a Blocked message. After a reset, the tree and QAR hover report Not Run on refresh. VS Code can still display an older glyph because invalidation marks it outdated and the API has no terminal state for Not Run. QAR marks the identity comment with a dotted underline and attaches its own hover there for execution source, last writer, update time, result comment and case actions. Missing identity comments use the checkbox marker for ID assignment. VS Code owns the native gutter tooltip. [VS Code TestController API](https://code.visualstudio.com/api/references/vscode-api#TestController)

The controller publishes status changes in batches as extension-created, nonpersistent native runs. They still enter the current session's Test Results history. Polls skip publishing when only comments change or the result stays the same. An explicit **qar: Refresh Run** republishes the selected run's saved outcomes after reading the current snapshot. Native actions can create their own Test Results entries, even if the user dismisses the picker. The stable API requires a TestRun to publish terminal states, and VS Code owns history retention. [VS Code Testing API guide](https://code.visualstudio.com/api/extension-guides/testing#publish-only-controllers)

Pass and Fail CodeLens actions submit a first outcome through the editor's existing revision checks. The **qar** and **qar case** tree views share the same per-folder state and refresh notifications. **qar case** shows the current case's authoritative status and annotations using the visible-document details from the regular refresh. Its edit actions pass the displayed run and case IDs to the same editor commands, so stale positions cannot redirect a write. Result revisions are concurrency tokens, and SQLite keeps a single current result per run and case.

The history action is available without an active run. The selected case must have a unique ID in the current index. The extension requests history from the CLI when the user loads or refreshes it, and retains the response until another case loads history or the active run changes.

#### Automated test discovery

The base qar extension owns the sidebar action and supplies targets to VS Code’s Markdown definition provider on unique case ID comments. Installed providers advertise `qarTestDiscovery: { version: 1, command }` in their extension manifest and declare the command under `contributes.commands`. qar invokes each provider on demand with `{ repositoryRoot, caseId }` and combines their returned arrays of `{ path, label, line }`. Paths are repository-relative with slash separators. The case ID is a decimal string, and the line is zero-based. qar checks that each target resolves inside the checkout and matches a line in saved source.

Providers can also declare an `indexCommand` and a list of repository-relative `watch` globs in the same manifest field. The index command receives `{ repositoryRoot }` and returns locations with an additional `case_id` string. qar caches the linked case IDs for each checkout to show the sidebar action and inline arrow. Provider and watched file changes invalidate this index. The index runs separately from result and catalog refresh, and navigation still confirms current targets through the per-case command.

The **qar rust** extension ships its own `qar-rust-discover` helper. It lists tracked and non-ignored untracked Rust files with local Git and parses saved source with the `syn` parser used by the annotation crate. Discovery matches the fully qualified attribute on functions. Files that cannot be read or parsed yield no matches. The helper does not compile, expand macros, or run tests.

### Local storage

Use one Git-ignored SQLite database per checkout at `.qar/runs.db`. Linked worktrees keep independent runs. Offline allocation still shares its counter and lock in the Git common directory.

| Record | Contents |
| --- | --- |
| Run | UUID, optional name, creation and closure timestamps, nullable commit ID and binding revision |
| Member | Run UUID and case ID as key, stored label, original path and inclusion flag |
| Result | Reference to a member, status, JSON details, revision, execution source, writer snapshot with update time |
| Case attribute | Case ID and execution source as key, enabled flag |

Reuse the domain checks in `result_policy.rs`. Serialize closure and writes through short immediate transactions, check openness, membership and expected revision, and update one result row. Concurrent first writes yield one winner. A stale write or failed transaction leaves saved state intact. Keep Markdown reads and parsing outside this path.

Schema version 5 keeps one nullable commit ID and a binding revision. The migration to version 4 retains the previous bound commit, falling back to the starting commit when needed, and removes both old columns. Version 5 initializes case attributes from retained automation and agent results. Earlier schemas migrate on open. Migrations preserve membership, results and allocation state. Explicit membership changes use the same immediate transactions as result writes and closure. Adding a new member reads the complete saved catalog for target uniqueness and identity-hiding errors without requiring unrelated drafts to pass publish validation. Re-inclusion preserves the stored label, path and result and needs no source read. Excluded members remain queryable while open and are omitted from progress, execution-source counts and writable membership. Closure deletes their results and membership atomically, so closed history and exports contain included cases only.

Result writes insert an enabled attribute for automation or agent in the same transaction. An existing row takes precedence, including an explicit manual disable. Attributes are keyed separately from run results, so resetting or discarding a result leaves the attribute intact.

Parse JUnit XML before opening the write transaction. The importer uses the same membership and first-write checks in one transaction covering all explicitly mapped results. A dry run performs those checks against a consistent read snapshot.

The native executable bundles SQLite through `rusqlite`. The first increment uses rollback journaling, full synchronization and a two-second busy timeout. Case reads return progress and filtered annotations from one read transaction. Measure contention, query latency and WAL behavior on Windows and Linux before introducing change cursors or switching journal mode.

### Export and history

Export versioned JSON with every member and its final annotation. Read under one SQLite transaction, verify closure, then write and sync a temporary sibling file and publish it without replacing the destination. Archives contain labels and paths. They need no Git content, source blobs, or runtime helper. A static HTML report from the same data is a future increment.

Case history reads format-3 JSON files directly inside the configured archive directory. It rejects links and reparse points, limits each file to 32 MiB, and keeps only each run's summary, matching case, and content fingerprint after reading. Compare the JSON content of copies with the same UUID, including a corresponding local export when present. The comparison ignores JSON whitespace and object key order. Omit conflicts and keep readable history when individual archives fail. Sort the merged set by the same creation-time and UUID order as the local run list, then examine up to ten runs after excluding the selected run.

## Local identity and execution source

`local_identity.rs` validates the user configuration and snapshots the submitting writer and update time on each successful result change. Configuration writes use a native lock and atomic file replacement. A process-scoped `QAR_CONFIG_FILE` allows an agent to use a separate profile.

Execution source records the method that produced the current outcome. A coding agent that runs a deterministic test is the writer and records `automation`. A tool-driven check interpreted by the agent uses `agent`. Comment edits preserve the source, while resets clear it. Attribution and execution source carry no information about the wording tested.

`allocation.rs` keeps the counter and lock in the Git common directory. It reads `qar-local.json` only when reconciling a pending seed. The counter records that reconciliation so later allocations can proceed without the old Git object. This state is independent of SQLite and archives. Offline reservation consumes the `FixSession` into a non-cloneable `ReservedFix`, retaining the lock and persisted range. Only that reservation can apply its range once; caller-supplied allocation reports cannot authorize edits.
