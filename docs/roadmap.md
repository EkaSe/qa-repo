# Roadmap

[Product](product.md) owns behavior, [architecture](architecture.md) technical choices, and this file implementation status and open approvals. Proposals are not implementation authorization.

## Implemented and approved

- Checklist/step parsing, numeric IDs/placeholders, diagnostics, byte ranges and minimal ID insertion.
- Managed catalog discovery, complete/selected validation with identity context, draft/publish modes and human/JSON CLI reports.
- Offline initialization and strict version-1 qar.toml, with optional local branch/allocation defaults.
- Immutable catalog/document snapshots, PostgreSQL service, embedded migrations, health checks and bounded shutdown.
- Standalone Git-friendly runs, local start/list/open, branch/revision selection, and portable v1–6 reading/export.
- ID-only results, last-writer attribution, revision-checked replacement, reset and closed-run immutability.
- Shared local/browser rendering, selected-document loading, interactive statuses/comments, offline HTML exports and bounded WebSocket invalidations for CLI/browser writes.
- Project-scoped database run listing with pagination and status aggregates.
- Explicit token-mode CLI/API authentication with stable actors, project-scoped revocable tokens, private client credentials, automatic attribution and separate authenticated uploader metadata; local browser use remains login-free.
- Exact remote URL registration/explicit association, private Git credentials through installed Git, bare partial caches and bounded acquisition without full fallback.
- Remote and local-service creation validate source at creation; no acceptance step or older-valid fallback. Saved runs resume without Git.
- Create-only uploads from open or closed standalone archives, verified against an available publish-valid project commit. Results, attribution and provenance survive; run-specific source edits cannot be uploaded.
- Online/offline ID allocation, explicit mode overrides, monotonic counters, draft-valid remote/local branch seeds, minimal guarded edits and failure gaps. Independent clone/mode counters do not synchronize.
- Extensible fixtures and self-test catalog, one-time initial IDs 1–46, native Windows/Linux CI configuration. Hosted success applies to individual commits.

## Creation migration proposal

The approved creation migration is implemented. Shared defaults belong to service project settings; standalone defaults come from checkout [local].default_branch. Local --branch/--revision are mutually exclusive. Resolve once, use the selected commit's configuration, validate the complete catalog and retain the exact hash plus branch provenance where known. Remote selectors and acquisition limits are documented in [CLI](cli.md) and [architecture](architecture.md#creation-time-acquisition-design).

Migration 12 preserves saved runs and allocation high-water marks while removing acceptance commands, writers, discrepancy/fallback behavior and accepted-head API fields. Unmaterialized legacy hashes survive only as pending allocation migration seeds; source_revision guards settings changes. Offline counter v2 similarly records legacy seed reconciliation. Missing legacy Git objects block seed reconciliation rather than silently permitting ID reuse. There is no background Git polling, branch-rewrite approval or old-API compatibility bridge.

The localhost pilot accepts current timeouts/processing limits and monitored cache growth for trusted repositories. Strict quotas and stronger helper isolation remain deferred. No public unauthenticated write access is authorized.

## Current priority

Stabilize standalone use before expanding shared mode. The local-only build and its automated checks are available. The [standalone test plan](local-testing.md) tracks real-browser coverage, manual release checks, crash recovery and performance baselines.

## Remaining increments and approvals

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Service onboarding and browser access | Browser sign-in, service discovery, remote aliases and local associations; preserve project isolation |
| Working-document edits and Markdown patches | Optimistic saves, invalid draft execution, annotation attachment for missing/duplicate IDs, file lifecycle and closure races |
| Tested-version tracking | Manual row-text normalization, stale-result detection and deleted-row retention; ID-only automation stays unknown |
| Explicit upstream integration | Three-way merge, explicit conflicts, concurrent edits/closure guards and patch-base advancement |
| Batch results and housekeeping | Atomic conflicts, unknown IDs, idempotency/retries, retention/GC and admin recovery |
| Integrations and hardening | VS Code helper integration, providers, resource measurements/quotas and browser closure/export controls |
| Run selection — lowest priority | Files/directories/IDs, combination rules, unknown selectors and membership |

Source editing, tested-version tracking, upstream merging and automatic onboarding require separate bounded approval. Existing runs start with identical starting/base/working source until editing is implemented. A future archive must represent those versions explicitly. Publish alone must not make an unchanged instruction stale.

## Deferred details

- Richer Markdown/long-case boundaries and navigation.
- Historical ID reuse policy, coordination across independent allocation modes/clones, and reservation administration; no smart restoration.
- Browser authentication, provider login, token expiry/finer roles and credential-vault integration; local authorship remains self-declared.
- Source deletion versus run membership removal, run-specific drafts and deleted-case freshness.
- Git-free import verification, artifact replacement generation guards and recent case history across runs. Overwrite history is not required.
- Reopening, attempts/audit logs, timeout reconciliation, retention/deletion/GC, hostile filesystem races and validation-cache versioning.
- Separately versioned suites and cross-repository runs remain outside scope.

## Proposed standalone agent execution

A user starts their preferred agent against an existing local run. The agent uses qar's CLI and tools appropriate to the application, and the human can record other cases in the current viewer. The [draft qar-execute skill](../skills/qar-execute/SKILL.md) describes the trial with the current CLI. See the [remaining CLI proposals](cli.md#proposed-standalone-execution-commands) and the [implemented execution provenance](architecture.md#standalone-execution-provenance).

1. **Try the skill with today's CLI.** Use a disposable staging-like fixture with separate agent and human identity files. Check run selection, saved context, first-write conflicts, an explicit reset, closure, evidence notes and viewer updates. Measure how much source must be loaded. A Windows CLI smoke check already verified separate writers, a rejected duplicate, explicit reset, evidence references in an open-run export, and rejection after closure. The browser and concurrent execution trial are still pending.
2. **Add focused reads.** Reuse the manifest and selected-document readers for case listing and contextual show. Verify component-aware filters, absent versus reset results, no mutation and operation from a moved run directory.
3. **Make write handling scriptable.** Return structured JSON errors and check the optional expected run UUID under lock. Verify competing first writes, stale overwrites, closure, lock contention, and a changed run UUID. A reconciliation trial should handle a lost success response without a second write.
4. **Implemented: standalone execution source.** CLI outcome writes require a source. The viewer defaults to manual on outcome changes and preserves the source during comment edits. Automated coverage exercises write rejection, resets, legacy reads, and v6 export/reopen.
5. **Repeat the mixed execution trial.** Compare stored results and viewer behavior with the baseline. Revisit claims, batch writes and evidence packaging only if trial evidence justifies them.

Keep execution agent-initiated and standalone. The plan relies on qar's existing CLI process model.

### Mixed execution example

In a disposable run named Staging smoke, case 41 asks for an interactive sign-in, case 42 asks for the existing deterministic lockout integration test, case 43 requires a human to judge the clarity of recovery instructions, and case 44 requires a test mailbox. The agent selects the latest open run once, reads the saved auth checklist and sees that case 40 already passed. It skips 40, observes the correct sign-in banner for 41, and submits a pass with a screenshot reference. Case 42's test fails its lockout assertion, so the agent reports the expected lockout, the observed extra allowed attempt, the test command and a log reference. Its submitting identity is an agent for both records. The execution sources are agent for 41 and automation for 42. A missing test mailbox blocks 44. If the human records 44 while the agent is checking prerequisites, the agent rereads and leaves their result intact. It hands off 43 without a write. The human can complete 43 in the open viewer and add a comment to 42. That comment updates the last writer while 42 retains automation as its execution source. The existing viewer shows the combined annotations and progress.
