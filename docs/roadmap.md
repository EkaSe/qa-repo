# Roadmap

[Product](product.md) owns behavior, [architecture](architecture.md) technical choices, and this file implementation status and open approvals. Proposals are not implementation authorization.

## Implemented

- Markdown checklist parsing, source-preserving ID insertion, offline allocation, and draft/publish validation of working files or Git commits.
- Local run creation from a pinned, publish-validated commit. Named runs can be listed, reopened, closed, and exported as portable directories or read-only HTML.
- Interactive local viewer with on-demand documents, live CLI/browser updates, result revisions, attribution, and execution source.
- Windows/Linux CI, managed self-test catalog, and standalone release build.

The shared-execution implementation and its documentation are preserved on [codex/shared-execution](https://github.com/EkaSe/qa-repo/tree/codex/shared-execution).

## Current priority

Stabilize standalone use. The [standalone test plan](local-testing.md) tracks real-browser coverage, manual release checks, crash recovery and performance baselines.

## Remaining increments and approvals

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Working-document edits and Markdown patches | Optimistic saves, invalid draft execution, annotation attachment for missing/duplicate IDs, file lifecycle and closure races |
| Tested-version tracking | Manual row-text normalization, stale-result detection and deleted-row retention; ID-only automation stays unknown |
| Explicit upstream integration | Three-way merge, explicit conflicts, concurrent edits/closure guards and patch-base advancement |
| Batch results and housekeeping | Atomic conflicts, unknown IDs, idempotency/retries, retention/GC and admin recovery |
| Integrations and hardening | VS Code helper integration, providers, resource measurements and browser closure/export controls |
| Run selection — lowest priority | Files/directories/IDs, combination rules, unknown selectors and membership |

Source editing, tested-version tracking, upstream merging require separate bounded approval. Existing runs start with identical starting/base/working source until editing is implemented. A future archive must represent those versions explicitly. Publish alone must not make an unchanged instruction stale.

## Deferred details

- Richer Markdown/long-case boundaries and navigation.
- Historical ID reuse policy, coordination across independent clones, and reservation administration; no smart restoration.
- Source deletion versus run membership removal, run-specific drafts and deleted-case freshness.
- Artifact replacement generation guards and recent case history across runs. Overwrite history is not required.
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
