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
- The one-time 46-case ID bootstrap, extensible fixtures/catalog, and Windows/Linux CI configuration. Hosted success applies to individual commits, not later changes.

The pilot uses physical Git common-directory identity and local branches as publication authority. Remote synchronization and standalone operation without a service remain future work. See [development](development.md) to try it.

## Remaining milestones

| Deliverable | Decisions and verification still needed |
| --- | --- |
| WebSocket live delivery | Ordering, subscriptions, reconnect/resync, bounded delivery, commit/closure coordination; two-client conflicts |
| Annotated checklist viewer | Source-order Markdown and status/comment gutter; UI stack and browser origin/authentication policy. Viewer is postponed |
| Batch results and JSON run exchange | Atomic conflicts, unknown IDs, retries, archive/import identity; no inferred execution-version proof |
| Remote onboarding and synchronization | Repository matching, bare partial clones, fetch/poll triggers, branch rewrites, invalid-head fallback, recovery |
| Online counter and formatter-like fix | Seeding/advancement, retries, gaps, explicit offline conflicts, safe minimal writes |
| Publication automation | Exact commit checks, identity policy, providers and existing protections; no intake branch |
| Working-document edits and Markdown patches | Optimistic saves, tested versions, working membership/deleted cases, closure races; three-way upstream merge later |
| Optional integrations/hardening | VS Code, providers, housekeeping, resource limits, security, cached subsets |

The shared-run MVP still needs live delivery and the viewer. Allocation/provider automation need not precede it. Stack selection does not approve these remaining increments.

## Next decisions

1. **Live protocol:** event revisions differ from result revisions; define delivery/recovery before implementation.
2. **Editing/manual tested versions:** define row-text normalization, document revisions, working membership, and references to wording tested. Preserve result/closure locking.
3. **Registration beyond the pilot:** define remote matching/aliases, relocation, service discovery/local associations, and configuration compatibility. Separate clones must converge without equating forks.

## Deferred details

- Run filters by file/directory/ID: union/intersection, unknown selectors; separately versioned suites remain deferred.
- Standalone local-only runs: storage, lifecycle, identity, and exchange with shared projects.
- Richer Markdown/long-case boundaries and navigation semantics.
- Allocation around manual/existing IDs, historical reuse, offline numbering, and any later reservation ledger; no smart restoration.
- Draft persistence, deletion freshness, ID reuse in runs, and source deletion versus membership removal.
- Archive contents, open/closed import policy, duplicates, and history across runs; overwritten-result history is not required.
- Clearing/reopening, attempts/audit logs, timeout reconciliation/listing/idempotency, retention/deletion/GC.
- Portability, hostile/concurrent filesystem access, resource limits, Git batching/cancellation, and revision-bound identity caches.
