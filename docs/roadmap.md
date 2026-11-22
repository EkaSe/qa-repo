# Status, roadmap, and open decisions

This file owns scope and approval status. [Product](product.md) owns behavior; [architecture](architecture.md) owns technical choices. Future milestones are not implementation authorization.

## Implemented and approved

- Checklist/step extraction, numeric identities/placeholders, diagnostics, source ranges, and minimal in-memory insertion of supplied IDs.
- Managed loading, global/selected checks with identity context, draft/publish modes, and human/JSON validation CLI (report schema 2).
- Offline `qar init`, version-1 root configuration, and local Git catalogs with committed configuration.
- In-memory accepted snapshots, revision-checked results, and closure.
- Localhost PostgreSQL service, embedded migrations, health endpoints, and bounded shutdown.
- Local registration/acceptance, lazy shared catalogs, deduplicated document bytes, and persistent run creation/read.
- Persistent ID-only results and closure with coordinated transactions and restart preservation. Execution version remains unknown.
- Project-scoped run listing with bounded cursor pagination and status counts; no Markdown/details loading.
- Read-only offline viewer for local/service runs: file chooser, one active document page, continuous Markdown with resizable ID/status/comment columns, optional IDs, metadata hover highlighting, and a compact result bar. Generation reads the full run once; the browser loads documents individually. No live updates or writes.
- Interactive localhost viewer using the existing service, then the same UI against standalone directories: per-document source reads, first-pass shortcut, status/comment saves and reset to not run with retained comments, explicit revision-checked replacement, draft-preserving conflict review, manual refresh, and closed-run protection. No new tables or frontend framework.
- Bounded WebSocket invalidations for both backends, active-file-only metadata refreshes, CLI write visibility, reconnect resync, dirty-row review, closure, and coordinated shutdown. No event-history table or external broker.
- Standalone Git-friendly run directories, explicit local acceptance, shared result rules, lifecycle CLI, and portable exports/imports (v1/v2/v3 compatibility). Database uploads require exact source agreement with any valid project commit and explicit project selection; each creates a fresh run UUID, never replacing or merging into an existing run. Acceptance is unchanged.
- Online/offline `qar fix`: monotonic counters seeded from working/accepted IDs, repository mode default, minimal guarded replacements, failure gaps, and no automatic publication.
- The one-time 46-case ID bootstrap, extensible fixtures/catalog, and Windows/Linux CI configuration. Hosted success applies to individual commits, not later changes.

The pilot uses physical Git common-directory identity and local branches as publication authority. Standalone directories work without a service; remote identity/synchronization remains future work. See [development](development.md) to try it.

## Remaining milestones

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Batch result imports | Atomic conflicts, unknown IDs, retries; no inferred execution-version proof |
| Remote onboarding and synchronization | Repository matching, bare partial clones, fetch/poll triggers, branch rewrites, invalid-head fallback, recovery |
| Allocation integration and identity policy | Remote associations, counter coordination across modes/clones, historical reuse enforcement, future subsets |
| Publication automation | Exact commit checks, identity policy, providers and existing protections; no intake branch |
| Working-document edits and Markdown patches | Optimistic saves, tested versions, working membership/deleted cases, closure races; three-way upstream merge later |
| Optional integrations/hardening | VS Code, providers, housekeeping, resource limits, security, cached subsets |

The shared-run MVP still needs remote access/onboarding and authenticated shared attribution. Allocation/provider automation need not precede it. Stack selection does not approve these remaining increments.

## Next decisions

ID allocation and formatter-like `fix` are implemented for the local pilot and standalone repositories; see [command contracts](cli.md#id-allocation). Remote connection/discovery, historical identity-policy enforcement, and publication automation remain outside this increment. Run selection, browser closure/export, and VS Code integration remain deferred.

Database uploads are create-only; local export artifacts retain confirmed whole-directory replacement with no merging. Run-specific source changes remain excluded from database upload. Local/service UI now share rendering, transport handlers, and client scripts; each backend owns persistence/concurrency.

Local attribution is implemented: user configuration, required identity for new CLI/browser writes, last-writer/timestamp snapshots, nullable PostgreSQL metadata, and portable v2 with v1 reads. Shared-service actors, authenticated importer tracking, Git-provider login, and tokens remain proposals. VS Code must not require users to start a separate service; helper-process versus embedded-library integration remains a proposal.

Implemented [local workflow](product.md#local-run-workflow): start always creates a new run; names, ignored default storage, listing, open/resume, browser launch/fallback, and reviewed first acceptance are available. Browser closure/export controls, VS Code integration, and source editing/merging remain future scope. See [command contracts](cli.md#local-convenience-commands).

1. **Live delivery follow-up:** measure metadata/aggregate costs before adding deltas or cached counts; local artifact replacement generation guards remain deferred.
2. **Editing/manual tested versions:** define row-text normalization, document revisions, working membership, and references to wording tested. Preserve result/closure locking.
3. **Registration beyond the pilot:** define remote matching/aliases, relocation, service discovery/local associations, and configuration compatibility. Separate clones must converge without equating forks.

## Deferred details

- Run filters by file/directory/ID: union/intersection, unknown selectors; separately versioned suites remain deferred.
- Richer Markdown/long-case boundaries and navigation semantics.
- Historical reuse enforcement, cross-mode/clone allocation coordination, and any later reservation ledger; no smart restoration.
- Draft persistence, deletion freshness, ID reuse in runs, and source deletion versus membership removal.
- Import verification without Git objects, local artifact replacement-generation guards, and history across runs; overwritten-result history is not required.
- Reopening, attempts/audit logs, automated timeout reconciliation/idempotency, retention/deletion/GC.
- Portability, hostile/concurrent filesystem access, resource limits, Git batching/cancellation, and revision-bound identity caches.
