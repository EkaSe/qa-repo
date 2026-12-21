# Roadmap

[Product](product.md) owns behavior, [architecture](architecture.md) technical choices, and this file implementation status and open approvals. Proposals are not implementation authorization.

## Implemented

- Markdown checklist parsing, source-preserving ID insertion, offline allocation, and draft/publish validation of working files or Git commits.
- Working-tree run creation and fixed membership in SQLite. The standalone CLI lists runs, queries cases, records revision-checked outcomes and comments, resets results, and closes runs.
- Deterministic closed-run JSON export. SQLite is the sole execution backend.
- Native VS Code read-only preview with a catalog index, run picker, sidebar progress, and saved-file gutter statuses.
- Windows/Linux CI, managed self-test catalog, and standalone release build.

The shared-execution implementation and its documentation are preserved on [codex/shared-execution](https://github.com/EkaSe/qa-repo/tree/codex/shared-execution).

## Current priority

Dogfood the read-only editor preview before adding result writes. The [standalone test plan](local-testing.md) tracks release checks, recovery and performance baselines.

## Remaining increments and approvals

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Static archive report | Read-only view generated from closed JSON |
| Native VS Code execution | Revision-checked status controls, unsaved buffers and automatic refresh after concurrent CLI writes |
| Case history | Archive discovery, conflicting UUIDs, and history lookup |
| Batch results and housekeeping | Atomic conflicts, unknown IDs, idempotency/retries, retention/GC and admin recovery |
| Integrations and hardening | Providers, resource measurements |
| Run selection — lowest priority | Files/directories/IDs, combination rules, unknown selectors and membership |

The [target standalone workflow](product.md#local-run-workflow) supersedes the earlier patch and merge plan. The SQLite CLI, closed JSON and read-only editor preview are implemented. Editor writes, static reports and case history are separate increments.

## Deferred details

- Richer Markdown/long-case boundaries and navigation.
- Historical ID reuse policy, coordination across independent clones, and reservation administration; no smart restoration.
- Manual label editing and workspace handling of reused IDs.
- Artifact replacement generation guards and recent case history across runs. Overwrite history is not required.
- Reopening, attempts/audit logs, timeout reconciliation, retention/deletion/GC, hostile filesystem races and validation-cache versioning.
- Separately versioned suites and cross-repository runs remain outside scope.

## Standalone agent execution

The [draft qar-execute skill](../skills/qar-execute/SKILL.md) uses the metadata-only CLI and reads current instructions from the workspace. Try it in a disposable checkout with separate agent and human identities. Verify independent writes, first-write conflicts, reset handling, evidence references, closure and lost-response reconciliation. Repeat through VS Code once the editor path is implemented. Claims, batch writes and evidence packaging depend on trial results.
