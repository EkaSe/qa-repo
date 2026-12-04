# Roadmap

[Product](product.md) owns behavior, [architecture](architecture.md) technical choices, and this file implementation status and open approvals. Proposals are not implementation authorization.

## Implemented and approved

- Checklist/step parsing, numeric IDs/placeholders, diagnostics, byte ranges and minimal ID insertion.
- Managed catalog discovery, complete/selected validation with identity context, draft/publish modes and human/JSON CLI reports.
- Offline initialization and strict version-1 qar.toml, with optional local branch/allocation defaults.
- Immutable catalog/document snapshots, PostgreSQL service, embedded migrations, health checks and bounded shutdown.
- Standalone Git-friendly runs, local start/list/open, branch/revision selection, and portable v1–5 reading/export.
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
