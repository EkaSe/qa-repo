# Roadmap

This is the current proposed sequence, not blanket authorization to implement it. Each increment needs a bounded scope and remaining decisions resolved. Preserve native Windows development, small tests, and a modular monolith. Do not scaffold distant layers in early milestones.

## Execution-first priority

qar is a lightweight execution layer for existing Git-based test documentation. The next usable outcome is a shared run containing immutable case snapshots, filled through UI/CLI/API by humans and tools, with live updates and conflict-safe results. Online allocation, formatter automation, and Git-provider write integration must not delay this first execution loop.

The first slice can use a small catalog with assigned IDs and one explicitly validated Git revision. This is a proposed pilot setup, not a new allocation policy or automatic acceptance mechanism. Decide initial accepted-catalog creation and how pilot IDs are supplied before implementing that slice. Missing IDs must not silently pass publish validation; online-by-default allocation with explicit offline backup remains the intended later product behavior.

## Completed foundation

- Source-preserving checklist/step extraction with pulldown-cmark.
- Opening-line numeric identity parsing, placeholders, recoverable diagnostics, and document-local duplicate checks.
- Minimal in-memory ID insertion with caller-supplied IDs; source revalidation and whitespace preservation.
- Managed-directory loading, path/link policy, cross-file duplicate diagnostics, and filesystem tests.
- Read-only validation CLI with human and versioned JSON reports.
- Selected-file validation with current working-tree identity context and explicit partial scope.
- Draft/publish local content rules; JSON report schema version 2.
- Local immutable Git catalog reads through the installed CLI; `validate --revision` reports the resolved commit without checkout. See [Git reading](git-reading.md).
- Self-test catalog in cases/ and automated tests/fixtures.
- Initial Git commit and GitHub remote. Initial hosted workflow succeeded for commit 426133b on Windows/Linux; subsequent changes still need CI verification.

## Next increments

| Step | Deliverable | Decisions/dependencies | Verification |
| --- | --- | --- | --- |
| 1 (implemented) | Minimal immutable Git catalog reading | Installed Git CLI; exact local commit and configured directory without checkout. No allocation ledger, server acceptance, remote synchronization, or provider write integration. | Temporary repositories, exact revision, dirty working trees, scope, renames/deletions |
| 2 | Small run/result domain | All cases from one validated accepted catalog; immutable snapshots, four statuses, optional details, explicit overwrite, closure. Decide basic result revisions and initial catalog acceptance. Start with focused domain tests. | Historical readability, no-result absence, overwrite conflicts, immutable closed runs |
| 3 | Durable run service, REST/OpenAPI, and CLI | Choose web/database libraries deliberately; introduce PostgreSQL for actual shared run state. Create/read runs and submit results through the same API for humans, automation, and agents. No allocation service prerequisite. | Concurrent callers, transactions, persistence/restart, one run receiving manual-style and tool-submitted results |
| 4 | Live shared-run delivery | Required WebSockets; define run revisions, subscriptions, notifications, reconnect/resync, bounded delivery. Proposed REST writes plus notifications. Keep one service. | Two clients, simultaneous writes, missed events, reconnects, closure; no silent overwrites |
| 5 | Minimal checklist-style UI | Quick pass, other statuses, details/defect links, collapsible file/directory groups. Use the same API as CLI; defer source editing initially. | Complete a shared run from two clients, including CLI/API submissions, then close it and retain history |
| 6 | Practical result imports and execution integrations | Add atomic batch import and conveniences for CI/agents beyond individual submission. Decide unknown/out-of-run IDs and retry behavior; keep the accepted lack of executed-version proof explicit. | Mixed-source run, conflicts/overwrite policy, atomic failure, optional run creation |
| 7 | Ongoing accepted-catalog synchronization and version adoption | Fetch/poll proposal, webhook later; transactional accepted-commit/index updates, invalid-head fallback, per-case change detection and explicit adoption/staleness in open runs. Initial explicit catalog loading must already preserve a consistent accepted source. | Invalid commits never replace valid catalogs; lag, retries, restart, diff/adoption, closed runs |
| 8 | Online allocation and formatter-like fix command | Online default/explicit offline backup; decide reservation/retry/reuse settings and metadata recovery. Reuse the run service/database, rather than creating a separate service. Add safe minimal file writes and reviewable diffs. | Parallel allocation, repeated requests, offline conflicts, byte preservation, concurrent file changes |
| 9 | Repository publish checks and automation | Exact proposed Git state, complete IDs, configured reuse/reservation policies; fit normal Git/PR controls. No mandatory intake branch. This strengthens existing local publish validation. | Parallel branches/merge results, offline conflicts, provider checks and bypass fallback |
| 10 | Source edit/add/delete submission from runs | Per-case source boundaries, diff, optimistic base checks, branch/commit/PR adapter, pending operation state. Decide draft persistence and addition-to-run membership. | Unrelated Markdown preserved, moves/conflicts/deletions, pending submission and failed checks |
| 11 | Automatic originating-run update after acceptance | Link source operation to run/case; automatic accepted edit adoption, stale-result preservation, visible deleted rows. Other runs offer explicit updates; closed runs never mutate. | Delayed merges, retries, concurrent row switches/results, closed origin, reuse/deletion behavior |
| 12 | Optional integrations and operations | VS Code shared-run view, more Git providers, webhook acceleration, dedicated-QA automation, reserved/retired housekeeping, cached subset context, and deployment hardening. Prioritize separately. | Extension reconnects, provider compatibility, cleanup safety, index invalidation, deployment security |

Some steps should split into smaller learning-sized increments. The first end-to-end target is steps 1–5: load a known valid Git catalog, create a durable run, record shared results through UI/CLI/API, deliver updates, and close the run. Batch imports and routine Git synchronization then make that loop convenient for daily use. A server/database is justified by shared results before ID allocation is implemented. Authentication remains deferred for trusted local work, but multi-user deployment beyond localhost requires a separate access-control/network decision before exposure.

## Constraints to preserve now

- Keep parsing, source editing, discovery, validation policy, and publication separate enough to reuse across CLI, server, and future editor integrations; no speculative trait/crate hierarchy.
- Keep original text and exact-version source ranges. Indexes are temporary implementation references, never persistent case or run identities.
- A subset needs unchanged identity context; cached context must be bound to a known revision and account for deletions/renames.
- Keep ID allocation separate from read-only validation. Reuse of retired IDs and reservation allocation/recycling are separate policies.
- Record the exact accepted Git state and retain run snapshots. Keep source location separate from identity/content-version comparison.
- Publication operations initiated from runs need origin tracking and idempotent completion. Never mutate a closed run or silently replace a concurrent result.
- Repository synchronization and live WebSocket delivery serve different purposes. A single server with transactional persistence is sufficient initially; no broker or distributed architecture is implied.

See [product workflows](product-workflows.md) for agreed behavior and [decision register](decisions.md) for open choices.
