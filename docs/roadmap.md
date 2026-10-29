# Roadmap

This is the current proposed sequence, not blanket authorization to implement it. Each increment needs a bounded scope and remaining decisions resolved. Preserve native Windows development, small tests, and a modular monolith. Do not scaffold distant layers in early milestones.

## Completed foundation

- Source-preserving checklist/step extraction with pulldown-cmark.
- Opening-line numeric identity parsing, placeholders, recoverable diagnostics, and document-local duplicate checks.
- Minimal in-memory ID insertion with caller-supplied IDs; source revalidation and whitespace preservation.
- Managed-directory loading, path/link policy, cross-file duplicate diagnostics, and filesystem tests.
- Read-only validation CLI with human and versioned JSON reports.
- Self-test catalog in cases/ and automated tests/fixtures.
- Initial Git commit and GitHub remote. Initial hosted workflow succeeded for commit 426133b on Windows/Linux; subsequent changes still need CI verification.

## Next increments

| Step | Deliverable | Decisions/dependencies | Verification |
| --- | --- | --- | --- |
| 1 — implemented | Selected-file validation in library and CLI | Full current-context scan; conservative errors for malformed unchanged metadata. Existing exact managed-relative file selection; schema version 2. Cached baseline/deletion operations remain future work. | Selected-to-unchanged duplicates in either path order; missing/outside paths; multiple selections; no false full-catalog claim |
| 2 — implemented | Explicit draft and publish validation modes | Draft accepts unassigned cases; publish requires IDs within scope. Local rules only; server-backed identity history and exact Git validation remain later steps. | Placeholder/missing-ID differences; same syntax rules; both CLI formats and exit codes |
| 3 | Validation of immutable Git commits | Choose Git CLI versus Rust integration and commit-reading API; no working-tree checkout or history rewriting. | Temporary repositories, changing working trees, exact commit identity, managed scope, renames/deletions |
| 4 | Small project configuration and publication metadata model | Configured managed path and published branch; reuse allowed by default. Define published/retired/reserved states and initialization/recovery; avoid rich restoration entities. | Settings validation, reuse on/off, duplicate rejection, migrations/recovery as applicable |
| 5 | Online allocation service with minimal durable storage | Atomic numeric reservation, retry identity, concurrent requests, abandoned reservations, and allocation authority. Choose web/database libraries before implementation. PostgreSQL may enter here, not only after runs. | Parallel allocation, retry replay, mismatched retries, restart, manually/offline supplied IDs |
| 6 | Formatter-like fix command | Online default and explicit offline backup, safe version-checked file writes, preview/diff and failure behavior. Decide offline strategy and multi-file write guarantees. Reuse existing in-memory editor. | Minimal exact-byte edits, collisions, concurrent local changes, failures without misleading success |
| 7 | Required repository publish check | Exact proposed Git state, all IDs filled, uniqueness and configured reuse/reservation rules; fit existing branch/PR policy. No intake branch requirement. | Parallel branches/merge result, offline conflicts, invalid-check bypass fallback |
| 8 | Accepted catalog synchronization | Fetch/poll initial proposal; webhook later. Transactional index/ID-state/accepted-commit update, observed HEAD, idempotent triggers, lag/errors, invalid-head fallback. | Invalid commits never replace valid catalogs; delayed triggers; corrective commits; restart/rebuild |
| 9 | Run and result domain | Initially all cases from one accepted catalog; snapshots, four statuses, explicit overwrite, details, imports, closure. Define concurrent result/version/close transitions and unknown import IDs. | Historical readability, conflict-safe writes/imports, stale results, immutable closed runs |
| 10 | Durable shared-run API and CLI | PostgreSQL for runs/results, REST/OpenAPI, run/result revisions. Reuse the service/runtime introduced for allocation rather than build another service. | Concurrent callers, transaction boundaries, CLI/API round trips, database recovery |
| 11 | Live shared-run protocol | Required WebSocket updates, subscriptions, revisions, reconnect/resync, bounded delivery. Proposed REST writes plus notifications. | Two clients, simultaneous writes, missed events, reconnects, closure; no silent overwrites |
| 12 | Checklist-style run UI | Collapsible file/directory groups, quick pass, other statuses, details/defect links, all current run cases accessible. | Multi-user run completion with UI/CLI, clear absence/staleness, accessible controls |
| 13 | Source edit/add/delete submission from runs | Per-case source boundaries, diff and optimistic base checks, branch/commit/PR adapter, pending operation state. Decide draft persistence and addition-to-run membership. | Unrelated Markdown preserved, moves/conflicts/deletions, pending submission and failed checks |
| 14 | Automatic originating-run update after acceptance | Link source operation to run/case; automatic accepted edit adoption, stale-result preservation, visible deleted rows. Other runs offer explicit updates. Closed runs never mutate. | Delayed merges, retries, concurrent row switches/results, closed origin, reuse/deletion behavior |
| 15 | Optional integrations and operations | Additional Git providers, webhook acceleration, dedicated-QA automation, VS Code shared-run view, reserved/retired housekeeping, deployment hardening. Prioritize separately. | Provider compatibility, cleanup safety, extension reconnects, appropriate deployment security |

Some steps should split into smaller learning-sized increments. Ordering within steps 4–8 must follow allocation and acceptance dependencies; a service/database is justified when online allocation needs durability. Authentication remains deferred for trusted local work, but multi-user deployment beyond localhost requires a separate access-control/network decision before exposure.

## Constraints to preserve now

- Keep parsing, source editing, discovery, validation policy, and publication separate enough to reuse across CLI, server, and future editor integrations; no speculative trait/crate hierarchy.
- Keep original text and exact-version source ranges. Indexes are temporary implementation references, never persistent case or run identities.
- A subset needs unchanged identity context; cached context must be bound to a known revision and account for deletions/renames.
- Keep ID allocation separate from read-only validation. Reuse of retired IDs and reservation allocation/recycling are separate policies.
- Record the exact accepted Git state and retain run snapshots. Keep source location separate from identity/content-version comparison.
- Publication operations initiated from runs need origin tracking and idempotent completion. Never mutate a closed run or silently replace a concurrent result.
- Repository synchronization and live WebSocket delivery serve different purposes. A single server with transactional persistence is sufficient initially; no broker or distributed architecture is implied.

See [product workflows](product-workflows.md) for agreed behavior and [decision register](decisions.md) for open choices.
