# Status, roadmap, and open decisions

This is the single source for implementation/approval status. [Product](product.md) defines agreed behavior; [architecture](architecture.md) distinguishes implemented mechanisms from proposals. Future steps are not blanket implementation authorization. Historical milestones/superseded proposals remain in Git history.

## Approved and implemented

- Checklist/step extraction, numeric identity grammar/placeholders, recoverable diagnostics, source ranges, minimal in-memory ID insertion.
- Managed-directory loading, cross-file checks, selected-file validation with full working context, draft/publish rules.
- Read-only human/JSON validation CLI (report schema 2).
- Local immutable Git reads through installed Git, exact commit provenance, no checkout/network/writes.
- In-memory runs: all cases from trusted accepted state, immutable documents/case snapshots, four statuses, JSON details, explicit per-result revision-checked overwrite, latest result only, closure with unexecuted cases.
- Windows/Linux CI configuration, extensible parser fixtures, and self-test catalog. Local checks passed; hosted verification applies to specific commits/workflow runs.

Product/crate/CLI naming is `qar` (QA repo); checkout/GitHub names remain unchanged. Documentation consolidation is approved. Service/persistence/schema/UI, allocation, safe file writes, synchronization/acceptance storage, and providers still require bounded scope and remaining decisions.

## Try it now

See the [README quick start](../README.md#try-it-now). Validation is usable today. `cargo run --locked --example run_model` demonstrates the library with a synthetic accepted-source fixture, not a real published baseline or persistent/shared execution.

## Proposed next milestones

| Step | Deliverable | Decisions and verification |
| --- | --- | --- |
| 1 | Durable accepted-catalog/run service, minimal REST/OpenAPI and CLI | Libraries/schema, bootstrap/pilot IDs; restart persistence and transactional results/closure |
| 2 | WebSocket live delivery | Subscriptions, event revisions, bounded notifications, reconnect/resync; two clients and conflicts |
| 3 | Minimal shared checklist UI | Grouped rows, quick pass, statuses/details; UI and CLI/API contribute to one run |
| 4 | Atomic batch imports/execution integrations | Unknown/out-of-run IDs, overwrite policy, retries, optional run creation; retain lack of executed-version proof |
| 5 | Ongoing published synchronization and adoption | Fetch/poll proposal, invalid-head fallback, atomic acceptance, differences/freshness, recovery |
| 6 | Online allocation and formatter-like fix | Online default/explicit offline backup; reservations/retries/reuse, source version checks, safe minimal writes |
| 7 | Publication checks/automation | Exact merge state, identity policy, existing branch protections, provider checks; no intake branch |
| 8 | Source edits/additions/deletions from runs | Git submission, base conflicts, pending state, retry-safe origin adoption, stale results, visible deleted rows |
| 9 | Optional integrations/hardening | VS Code, providers/webhooks, dedicated-QA automation, housekeeping, cached subsets, limits/portability, deployment security |

The usable shared-run MVP is steps 1–3: load accepted published content, create a durable run, contribute through UI/CLI/API, receive live updates, and close it. Allocation/provider automation need not precede it. No framework, persistence library, full schema, or infrastructure is approved by this sequence.

## Decisions needed next

1. **Accepted-state bootstrap and pilot IDs.** Runs use the stored accepted published commit, not arbitrary revisions. Decide how to establish/update that record and provision IDs; the library currently trusts its caller. A small preassigned pilot catalog is proposed, not a new allocation policy. Missing IDs still fail publish checks.
2. **Service implementation.** PostgreSQL and REST/OpenAPI are preferred. Choose Rust web/database libraries, native Windows setup, and a small schema. Define transactions, run identity, timestamps, recovery, and result-versus-closure races.
3. **Live protocol.** Per-result revisions are agreed; event ordering, subscriptions, resync, and notification durability are separate choices.

## Deferred questions

- File/directory/ID run filters: union/intersection and unknown selectors. Separately versioned suites are deferred.
- Longer cases, richer continuation/nesting semantics, and heading/file/folder navigation. Current Markdown is CommonMark with task lists.
- Historic ID policy, reservations, payload-bound retries, gaps/recycling/cleanup, offline conflicts. No smart restoration.
- Acceptance atomicity/recovery, invalid initial repositories, branch rewrites, out-of-order synchronization. No automatic history rewriting.
- Case-version fingerprints, formatting/move semantics, adoption/freshness, and races with results/closure.
- Import unknown/out-of-run IDs, atomic conflict policy, retries. MVP imports need not prove executed versions.
- Draft/preview persistence, safe multi-file writes, auto-add membership, deletion freshness, ID reuse in runs, source deletion versus row removal.
- Result clearing, reopening, attempts/history/audit logs; outside the current model.
- Filename portability, size/depth/time limits, hostile/concurrent filesystem access, Git subsets, revision-bound cached identity context.

Choose one consequential question at a time. Record approved behavior in product.md, technical rationale in architecture.md, and status/open choices here. Avoid repeating decisions across documents.
