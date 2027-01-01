# Roadmap

[Product](product.md) owns behavior, [architecture](architecture.md) technical choices, and this file implementation status and open approvals. Proposals are not implementation authorization.

## Implemented

- Markdown checklist parsing, source-preserving ID insertion, offline allocation, and draft/publish validation of working files or Git commits.
- Working-tree run creation and explicit open-run inclusion/exclusion in SQLite. The standalone CLI lists runs, queries cases, records revision-checked outcomes and comments, resets results, and closes runs.
- Local JUnit XML import for first results explicitly linked by QAR case ID, with a dry run.
- Deterministic closed-run JSON export through CLI and VS Code, with Close and Export and advisory commit binding. SQLite is the sole execution backend.
- Native VS Code execution with per-folder run lifecycle, live CLI refresh, saved and unsaved indexing, tested per-workspace refresh scheduling, Test Explorer, Pass and Fail CodeLens actions, revision-checked edits, selected/copied ID fixes, and a case sidebar with recent local history. Inclusion checks target uniqueness without requiring unrelated drafts to be complete.
- Windows/Linux CI, managed self-test catalog, and standalone release build.
- VS Code catalog listing and Markdown row navigation without an active run, including case highlighting, ID quick fixes and recent local history.
- Checkout-local [execution attributes](product.md#case-attributes) with automatic detection and manual overrides.
- [Shared run history](product.md#shared-run-history) from current-format JSON archives in a configurable repository directory.
- [Navigation to automated tests](product.md#navigation-to-automated-tests) through optional VS Code discovery providers, with QAR Rust for fully qualified `qar_test` annotations.

The shared-execution implementation and its documentation are preserved on [codex/shared-execution](https://github.com/EkaSe/qa-repo/tree/codex/shared-execution).

## Current priority

Dogfood editor recording and editing alongside a CLI writer. The [standalone test plan](local-testing.md) tracks release checks, recovery and performance baselines.

## Remaining increments and approvals

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Static archive report | Read-only view generated from closed JSON |
| Batch results and housekeeping | Atomic conflicts, unknown IDs, idempotency/retries, retention/GC and admin recovery |
| Integrations and hardening | Providers, resource measurements |
| Run selection — lowest priority | Files/directories/IDs, combination rules, unknown selectors and membership |

The [target standalone workflow](product.md#local-run-workflow) supersedes the earlier patch and merge plan. Static reports and archive-backed history remain separate increments.

## Deferred details

- Richer Markdown/long-case boundaries and navigation.
- Historical ID reuse policy, coordination across independent clones, and reservation administration; no smart restoration.
- Manual label editing and workspace handling of reused IDs.
- Artifact replacement generation guards. Overwrite history is not required.
- Further editor lifecycle decomposition and stronger protocol/domain types, guided by concurrency tests.
- Reopening, attempts/audit logs, timeout reconciliation, retention/deletion/GC, hostile filesystem races and validation-cache versioning.
- Separately versioned suites and cross-repository runs remain outside scope.

## Standalone agent execution

The [draft qar-execute skill](../skills/qar-execute/SKILL.md) uses the metadata-only CLI and reads current instructions from the workspace. Try it in a disposable checkout with separate agent and human identities. Verify independent writes, first-write conflicts, reset handling, evidence references, closure and lost-response reconciliation. Repeat through VS Code once the editor path is implemented. Claims, batch writes and evidence packaging depend on trial results.
