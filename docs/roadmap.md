# Roadmap

[Product](product.md) owns behavior, [architecture](architecture.md) technical choices, and this file implementation status and open approvals. Proposals are not implementation authorization.

## Implemented

- Markdown checklist parsing, source-preserving ID insertion, offline allocation, and draft/publish validation of working files or Git commits.
- Working-tree run creation and fixed membership in SQLite. The standalone CLI lists runs, queries cases, records revision-checked outcomes and comments, resets results, and closes runs.
- Legacy directory runs and interactive local viewer with on-demand documents, live CLI/browser updates, result revisions, attribution, and execution source.
- Windows/Linux CI, managed self-test catalog, and standalone release build.

The shared-execution implementation and its documentation are preserved on [codex/shared-execution](https://github.com/EkaSe/qa-repo/tree/codex/shared-execution).

## Current priority

Finish standalone execution before building the extension. The [standalone test plan](local-testing.md) tracks release checks, recovery and performance baselines.

## Remaining increments and approvals

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Closed-run JSON and static report | Versioned metadata-only JSON, deterministic output, and a read-only report |
| Retire directory execution | Remove legacy commands, interactive browser helper and snapshot writers after the replacement export path is available. Preserve allocation reconciliation. |
| Native VS Code execution | Workspace indexing, unsaved buffers, diagnostics, status controls and concurrent updates |
| Case history | Archive discovery, conflicting UUIDs, and history lookup |
| Batch results and housekeeping | Atomic conflicts, unknown IDs, idempotency/retries, retention/GC and admin recovery |
| Integrations and hardening | Providers, resource measurements and browser compatibility |
| Run selection — lowest priority | Files/directories/IDs, combination rules, unknown selectors and membership |

The [target standalone workflow](product.md#local-run-workflow) supersedes the earlier patch and merge plan. The SQLite CLI is implemented. Archives, legacy browser retirement and the extension remain separate increments.

## Deferred details

- Richer Markdown/long-case boundaries and navigation.
- Historical ID reuse policy, coordination across independent clones, and reservation administration; no smart restoration.
- Manual label editing and workspace handling of reused IDs.
- Artifact replacement generation guards and recent case history across runs. Overwrite history is not required.
- Reopening, attempts/audit logs, timeout reconciliation, retention/deletion/GC, hostile filesystem races and validation-cache versioning.
- Separately versioned suites and cross-repository runs remain outside scope.

## Standalone agent execution

The [draft qar-execute skill](../skills/qar-execute/SKILL.md) uses the metadata-only CLI and reads current instructions from the workspace. Try it in a disposable checkout with separate agent and human identities. Verify independent writes, first-write conflicts, reset handling, evidence references, closure and lost-response reconciliation. Repeat through VS Code once the editor path is implemented. Claims, batch writes and evidence packaging depend on trial results.
