# Status, roadmap, and open decisions

This is the single source for implementation/approval status. [Product](product.md) defines agreed behavior; [architecture](architecture.md) distinguishes implemented mechanisms from proposals. Future steps are not blanket implementation authorization. Historical milestones/superseded proposals remain in Git history.

## Approved and implemented

- Checklist/step extraction, numeric identity grammar/placeholders, recoverable diagnostics, source ranges, minimal in-memory ID insertion.
- Managed-directory loading, cross-file checks, selected-file validation with full working context, draft/publish rules.
- Read-only human/JSON validation CLI (report schema 2).
- Offline `qar init`, strict version-1 root `qar.toml`, missing-directory creation, non-overwriting repeat behavior, and config-aware validation (explicit managed path > config > defaults). Git revision validation uses committed config; ordinary validation works without installed Git.
- Local immutable Git reads through installed Git, exact commit provenance, no checkout/network/writes.
- In-memory runs: all cases from trusted accepted state, immutable documents/case snapshots, four statuses, JSON details, explicit per-result revision-checked overwrite, latest result only, closure with unexecuted cases.
- Localhost PostgreSQL service foundation: `qar serve`, env settings, connection pool, embedded baseline migrations, liveness/readiness, bounded graceful shutdown, isolated opt-in DB tests.
- Local create/read pilot: one-time initial case IDs; physical local Git registration; explicit accepted-branch validation; lazy shared immutable catalogs and deduplicated document bytes; persistent run creation/read through HTTP/CLI. No result writes, closure, viewer, remote connection, automatic synchronization, deletion, or garbage collection.
- Windows/Linux CI configuration, extensible parser fixtures, and self-test catalog. Local checks passed; hosted verification applies to specific commits/workflow runs.

Product/crate/CLI naming is `qar` (QA repo); checkout/GitHub names remain unchanged. Documentation consolidation is approved. Service/persistence/schema/UI, allocation, safe file writes, synchronization/acceptance storage, and providers still require bounded scope and remaining decisions.

PostgreSQL, Axum, Tokio, SQLx, and Serde are integrated for the service foundation; runtime-checked parameterized SQL remains the policy. REST-style HTTP/JSON with OpenAPI is agreed; application endpoints, OpenAPI generation, and WebSocket notifications remain future increments. Project/run schema and further scope still require agreement. Future remote Git must use bare partial clones without silently downloading full repositories; local reads stay network-free.

## Try it now

See the [README quick start](../README.md#try-it-now). Validation is usable today. `cargo run --locked --example run_model` demonstrates the library with a synthetic accepted-source fixture, not a real published baseline or persistent/shared execution.

## Proposed next milestones

| Step | Deliverable | Decisions and verification |
| --- | --- | --- |
| 1 | Durable multi-project local-repository/run service, minimal REST/OpenAPI and CLI | Storage/libraries/schema, repository registration, bootstrap/pilot IDs; project isolation, restart persistence, transactional results/closure |
| 2 | WebSocket live delivery | Subscriptions, event revisions, bounded notifications, reconnect/resync; two clients and conflicts |
| 3 | Minimal shared annotated checklist | Source-order Markdown, status and comment gutter, live results across clients |
| 4 | Atomic batch imports/execution integrations and JSON run exchange | Unknown/out-of-run IDs, overwrite policy, retries, optional run creation; versioned run export/import; retain lack of executed-version proof |
| 5 | Ongoing published synchronization and adoption | Fetch/poll proposal, invalid-head fallback, atomic acceptance, differences/freshness, recovery |
| 6 | Online allocation and formatter-like fix | Atomic project counter; online default/explicit offline backup; seeding/retries/reuse, source version checks, safe minimal writes |
| 7 | Publication checks/automation | Exact merge state, identity policy, existing branch protections, provider checks; no intake branch |
| 8 | Edit annotated checklists and download Markdown patches | Shared working documents and export against starting commit first. Explicit upstream merge and conflict resolution later |
| 9 | Optional integrations/hardening | VS Code, providers/webhooks, dedicated-QA automation, housekeeping, cached subsets, limits/portability, deployment security |

The usable shared-run MVP is steps 1–3: load accepted published content, create a durable run, contribute through UI/CLI/API, receive live updates, and close it. Allocation/provider automation need not precede it. The selected stack does not make this sequence blanket approval of a full schema, service, or new infrastructure.

## Decisions needed next

The local pilot schema is approved: six tables for projects, immutable document versions, catalogs, catalog documents/cases, and runs. Acceptance stores only a commit hash; the first run materializes its snapshot transactionally, and subsequent runs share it. See architecture.md for columns, isolation, byte preservation, retention, and failure behavior. The viewer is postponed. Remote discovery/partial clones, automatic synchronization, result writes/closure, and the general allocator are outside this increment.

Several local checkouts are required; cross-repository runs are excluded. Agreed onboarding uses offline `qar init` with tracked versioned root `qar.toml` (managed path, no UUID/service credentials), then repeatable `qar connect` using a chosen remote and a configured service or explicit project URL. The service owns shared identity/registration and its bare partial clone. No matching project offers creation; concurrent creation must converge. Ambiguous remotes require selection, and no service-readable remote prevents shared connection without preventing local init/validation. See product.md for the flow. Full shared connection now depends on remote access/partial-clone support; supporting it is not implied by the already implemented local reader. Organisation authentication remains a separate milestone.

Agreed registration scope: one Git repository is one qar project; one service handles multiple projects. Different checkouts share identity, while managed directory/published branch are settings. Remaining contract: canonical repository matching/aliases, local connection storage/service discovery, published-branch selection, and configuration compatibility. Persistence can first be verified with controlled local Git fixtures while remote onboarding is implemented in a separately bounded slice.

1. **Results and closure.** Define persistent transactional result writes, tested-version references, and result-versus-closure races. Preserve explicit overwrite/revisions and latest-result-only behavior. Local create/read now establishes accepted state; remote publication proof and recovery remain separate.
2. **Registration beyond the pilot.** Physical Git common-directory keys recognize linked worktrees, not separate clones. Agree remote repository matching/aliases, relocation, and local associations before full connect.
3. **Live protocol.** Per-result revisions are agreed; event ordering, subscriptions, resync, and notification durability are separate choices.

## Deferred questions

- File/directory/ID run filters: union/intersection and unknown selectors. Separately versioned suites are deferred.
- Local-only creation/execution/storage without a shared service is desired later. Storage choice, standalone CLI lifecycle, project identity, and compatibility with shared runs remain open; the localhost PostgreSQL pilot is not this mode.
- Longer cases, richer continuation/nesting semantics, and heading/file/folder navigation. Current Markdown is CommonMark with task lists.
- Initial allocator uses an atomic persistent project counter (agreed, not implemented). Counter seeding/advancement, historic policy, payload-bound retries, gaps/cleanup, offline conflicts, and any later reservation ledger remain unresolved. No smart restoration.
- Acceptance atomicity/recovery, invalid initial repositories, branch rewrites, out-of-order synchronization. No automatic history rewriting.
- Exact row-text normalization, document edit conflicts, and races with results or closure. Explicit opening/closing tags for multi-line case fingerprints remain a possible extension.
- Import unknown/out-of-run IDs, atomic conflict policy, retries. MVP imports need not prove executed versions.
- JSON run archive/exchange: format, snapshots/provenance, identities, duplicate handling, open/closed import policy. Case history across recent runs is future scope; broad cross-run reporting is outside the initial scope. Neither requires keeping overwritten result revisions.
- Draft/preview persistence, safe multi-file writes, auto-add membership, deletion freshness, ID reuse in runs, source deletion versus row removal.
- Result clearing, reopening, attempts/history/audit logs; outside the current model.
- Filename portability, size/depth/time limits, hostile/concurrent filesystem access, Git subsets, revision-bound cached identity context.

Choose one consequential question at a time. Record approved behavior in product.md, technical rationale in architecture.md, and status/open choices here. Avoid repeating decisions across documents.
