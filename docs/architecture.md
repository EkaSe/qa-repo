# Architecture and engineering decisions

Rust modular monolith, explicit types/data flow, and shared domain operations across interfaces. Separate responsibilities do not require separate crates or provider traits. [Product](product.md) owns behavior; [roadmap](roadmap.md) status; [CLI](cli.md) command/wire contracts.

## Code structure and stack

The Rust crate contains Markdown parsing and catalog validation, Git CLI reads, and portable run storage. The qar binary adapts those rules to the CLI. The interactive viewer uses Axum and Tokio on loopback with embedded assets. Browser control tests use Node.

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

## Working documents and patch bases

Future increments requiring bounded approval: retain immutable starting and patch-base catalogs, initially identical. Run-specific immutable document-version overrides form the editable working copy without copying every starting document. Saves require expected document revisions and the run directory lock; annotation writes retain their own revision checks. Result membership currently comes from the starting catalog and must account for added and deleted working cases. Retain deleted/ambiguous annotations and last-known text. Draft persistence, invalid-save/execution boundaries, new IDs, and orphan display remain unresolved; never infer attachment by location/wording.

Review/patch generation uses retained base/working bytes, preserving line endings/unrelated text and identifying the base commit. Initially the base is the starting commit. File additions/deletions/renames, path quoting, no-final-newline/NUL handling, and patch-engine choice need a bounded contract with Git-apply round-trip tests. Closure freezes documents and annotations together; patches remain downloadable. Until tested-version tracking exists, execution version remains unknown. Later manual freshness uses opening-row instruction text, excluding ID/path/offsets and surrounding prose/nested steps; commit publication alone is not its key.

Explicit upstream integration completely validates an incoming snapshot, plans a three-way merge of patch base / working / incoming, and rechecks working state and openness before atomic application. Preserve newer annotations rather than copying stale result state from a merge plan. Conflicts/cancellation/concurrent edits leave old state/base unchanged. Only successful integration advances the patch base, never the starting commit. Identical published edits then disappear from pending diffs without making unchanged wording stale. Version portable formats when multiple bases/working documents arrive; never reinterpret legacy `commit_id` as a moving base.

## Standalone directories and portable data

`local_identity.rs` owns validated user configuration and self-declared writer snapshots. CLI/HTTP adapters resolve it per write, keeping ambient configuration out of pure run models. Native locks and atomic replacement protect configuration updates. The viewer attaches writer metadata from its local configuration. Export preserves validated legacy attribution.

Older portable manifests remain readable. See the [versioned archive contract](cli.md#standalone-runs-and-export). Older binaries reject unsupported versions. Logical fingerprints normalize the version to the fields present, preserving transfer idempotence for equivalent representations. It is a validated manifest plus exact UTF-8 sources, without machine-specific paths. Disk layout is `run.json`, immutable `documents/<sha256>.md`, an ignored `.qar.lock`, and `.gitignore`. Paths live in the manifest; blobs deduplicate within a bundle and Git can reuse identical blobs across run directories. Full replacement switches the manifest to the incoming run; unused old blobs may remain and are not part of its logical contents. No merging or automatic GC occurs.

One manifest contains both state and results so closure/result writes need one publication point. Native `File::try_lock` serializes cooperating processes; a busy lock fails explicitly. A scoped guard explicitly unlocks before closing its handle, preventing duplicated Unix descriptors from extending a completed operation’s lock lifetime. Handle closure remains the fallback on unlock failure. Write/sync a unique temporary file beside the target, then rename; immutable blobs are published first. Failed staging leaves the prior manifest authoritative. Leftover temporary/unreferenced files can survive a crash; recovery uses the last published manifest. Reject symlinks/reparse points, parent traversal, unexpected entry types, and unrelated destination content; trusted-local metadata race limits still apply.

A read-only legacy qar-local.json reader remains solely for offline allocation migration; no acceptance writer remains. Offline counter v2 records that the seed was reconciled, so future allocations no longer need its Git objects. Version-1 counters are still read and upgraded under the allocation lock. Saved run reads/execution need no access to the original Git repository. Chrono formats/parses portable UTC timestamps; native locks coordinate local writers.

`local_workflow.rs` owns default storage, targeted Git-ignore append, listing, and creation-time source resolution. Existing ancestors are inspected/canonicalized, including Windows short-path aliases. Configuration, ignore edits, and run creation are not one filesystem transaction.

`cli/local_lifecycle.rs` owns terminal selection/confirmation. Start/open reuse the foreground localhost viewer and print a URL before launching the system browser (`rundll32` on Windows, `open` on macOS, `xdg-open` on Linux), using argument arrays without a shell. Launch is best-effort and optional; no daemon or new runtime dependency is introduced. The extension helper protocol remains undesigned.

`result_policy.rs` supplies pure writable/revision checks to memory and directory models; backends own locking/atomicity. Portable validation verifies hashes, reparses source in publish mode, and checks the complete case index, membership, positive signed-bigint-compatible revisions, timestamps, and unknown execution-version labels. It validates contents, not membership in a project's published history. Exports use the same bundle conversion and artifact confirmation helper. A reviewed fingerprint is rechecked under the file lock; no broad force flag bypasses stale confirmation. Identical exports are no-ops. Existing unrelated/corrupt destinations are refused rather than deleted.

## Viewer and live delivery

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
