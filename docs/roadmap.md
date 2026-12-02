# Status, roadmap, and open decisions

This file owns scope and approval status. [Product](product.md) owns behavior; [architecture](architecture.md) owns technical choices. Future milestones are not implementation authorization.

## Implemented and approved

These bullets describe the current executable. Standalone creation implements the source-selection design below; remote-configured shared creation uses fresh acquisition, while unassociated legacy local projects retain acceptance.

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
- Standalone Git-friendly run directories, creation-time local source validation, branch provenance, shared result rules, lifecycle CLI, and portable exports/imports (v1–4). Database uploads require exact source agreement with any valid project commit and explicit project selection; each creates a fresh run UUID, never replacing or merging into an existing run. Acceptance is unchanged.
- Online/offline `qar fix`: monotonic counters seeded from working/accepted IDs, repository mode default, minimal guarded replacements, failure gaps, and no automatic publication.
- The one-time 46-case ID bootstrap, extensible fixtures/catalog, and Windows/Linux CI configuration. Hosted success applies to individual commits, not later changes.

Legacy local projects use physical Git common-directory identity and acceptance. Remote projects use exact URL identity, fresh run creation and online allocation; automatic discovery and remote imports remain future work. Standalone directories work without a service. See [development](development.md) to try it.

## Remaining milestones

| Deliverable | Decisions and verification still needed |
| --- | --- |
| Batch result imports | Atomic conflicts, unknown IDs, retries; no inferred execution-version proof |
| Remote onboarding and creation-time acquisition | Repository matching, bare partial clones, credentials, on-demand fetch limits, unavailable revisions, recovery; no background Git poller or invalid-head fallback |
| Allocation integration and identity policy | Remote associations, counter coordination across modes/clones, historical reuse enforcement, future subsets |
| Creation-time Git source migration | Remove acceptance/polling model; source selection, mandatory validation, remote acquisition limits, data preservation |
| Working-document edits and Markdown patches | Optimistic saves, tested versions, working membership/deleted cases, closure races; three-way upstream merge later |
| Optional integrations/hardening | VS Code, providers, housekeeping, resource limits, security, cached subsets |
| Run selection — lowest priority | Files/directories/IDs, combination rules, unknown selectors, and explicit run membership; after the other remaining increments |

The shared-run MVP still needs remote access/onboarding and authenticated shared attribution. Allocation/provider automation need not precede it. Stack selection does not approve these remaining increments.

## Next decisions

Current priority: migrate to the agreed creation-time source design, replacing the earlier publication-poller/accepted-commit proposal. Default shared creation fetches the configured published branch; explicit revisions and network-free standalone creation require complete validation. Failures stop creation, with no older-valid fallback or branch-rewrite approval. Implementation scope still requires review. Run selection remains last/lowest priority; browser closure/export and VS Code integration remain deferred.

Database uploads are create-only; local export artifacts retain confirmed whole-directory replacement with no merging. Run-specific source changes remain excluded from database upload. Local/service UI now share rendering, transport handlers, and client scripts; each backend owns persistence/concurrency.

Local attribution is implemented: user configuration, required identity for new CLI/browser writes, last-writer/timestamp snapshots, nullable PostgreSQL metadata, and portable v2 with v1 reads. Shared-service actors, authenticated importer tracking, Git-provider login, and tokens remain proposals. VS Code must not require users to start a separate service; helper-process versus embedded-library integration remains a proposal.

Implemented [local workflow](product.md#local-run-workflow): start always creates a new run; names, ignored default storage, listing, open/resume, browser launch/fallback, and creation-time local source validation are available. Browser closure/export controls, VS Code integration, and source editing/merging remain future scope. See [command contracts](cli.md#local-convenience-commands).

1. **Creation migration:** review standalone settings schema/first-use configuration, review the new source/API contract and acquisition limits, then implement the bounded stages below.
2. **Registration beyond the pilot:** define remote matching/aliases, relocation, service discovery/local associations, and configuration compatibility. Separate clones must converge without equating forks.
3. **Editing/manual tested versions:** define row-text normalization, document revisions, working membership, and references to wording tested. Preserve result/closure locking.
4. **Live delivery follow-up:** measure metadata/aggregate costs before adding deltas or cached counts; local artifact replacement generation guards remain deferred.

## Creation migration proposal

Agreed behavior is owned by [product](product.md#runs-and-results); [architecture](architecture.md#creation-time-acquisition-design) records reviewed code dependencies and the proposed selectors/limits. The standalone cutover and minimal provenance storage below are approved; the remote acquisition proof is approved, while shared cutover, editor, and merge implementation remain separately bounded. Background Git polling and separate acceptance are removed from the target; live-result manifest observation remains unchanged.

API backward compatibility is not required for this migration. Preserve existing run/catalog data, result revisions, closure, archives, and allocation high-water marks; this is a data-integrity requirement, not an old-API compatibility promise.

Decided: shared defaults live in service project settings; standalone defaults come from checkout `qar.toml`. The service ignores the local default. Local explicit `--branch` / `--revision` are mutually exclusive, override the checkout default, and never persist it. Resolve branches strictly under `refs/heads/`, pin once, then use committed configuration for source validation. No implicit HEAD/legacy default, background Git polling, or separate acceptance. Report excluded working changes and retain branch provenance. Config spelling and run-storage changes are implemented below; remote revision syntax and numeric acquisition budgets remain proposals.

1. **Creation core and standalone cutover:** use checkout defaults or an explicit selector, resolve once, fully validate that exact catalog, and save an immutable run with branch provenance where applicable. Replace first-acceptance prompts/flags; preserve allocation seeds before ignoring legacy accepted hashes. Retain portable v1/v2/v3 reading and Git-free resume. This first increment is network-free; it must not claim to implement fresh shared remote acquisition. The shared pilot remains explicitly legacy until its cutover. The standalone cutover below is implemented.
2. **Remote acquisition proof (implemented; pilot resource policy approved):** separate bare-partial acquisition module and example using Git credential helpers/OpenSSH agents, without background polling or public inbound access. Verify supported selectors, filtering rejection, targeted blobs, shallow/unavailable commits, transfer/time budgets, credentials/redaction, per-repository fetch concurrency, and native Windows/Linux behavior. No credential storage is added. The localhost pilot accepts the current timeout/processing limits and monitored cache growth for trusted configured repositories; strict quotas and stronger helper isolation are deferred. Remote project settings are implemented below. Do not disguise a local branch read or an ordinary full clone as a successful remote fetch.
3. **Shared creation cutover (remote creation implemented; remaining consumers pending):** add optional explicit revision, fresh default-branch fetch, pinned-commit validation, applicable cache reuse, and atomic catalog/run materialization. Keep project UUIDs and existing snapshot/run references. Remove acceptance endpoints/commands, accepted-head fields, and fallback/discrepancy behavior directly. Revalidate cached bytes initially instead of introducing certificate infrastructure. Breaking API changes are allowed; no compatibility discriminator, old-client aliases, or staged wire-version bridge is required.
4. **Persisted-data cleanup:** once creation/allocation consumers are migrated, remove obsolete fields using a new SQL migration and preserve legacy allocation seeds. Never rewrite stored runs, infer new defaults from legacy metadata, or reset counters. This may be combined with the relevant cutover; it is not an API compatibility phase. Source resolution alone needs no archive change, but retaining branch provenance requires the proposed format extension.

Verification gates: invalid/unavailable new heads fail despite a valid cache; explicit commits validate completely; HEAD movement after observation does not redirect a run; concurrent observations remain isolated; rewritten valid heads need no approval; acquisition/validation failure creates no run; unsupported filtering/limits fail without full fallback; stale cache policy triggers revalidation; old runs resume after Git/remotes disappear; legacy metadata/counter migration preserves identities; the revised creation source contract is exercised. Retain existing result-revision, closure, project-isolation, byte-preservation, and create-only-upload tests. Lost post-commit responses remain ambiguous; creation idempotency is a separate decision.

### Remote project settings — approved and implemented

Exact URL registration, optional explicit legacy-project association, service cache-root configuration and UUID-derived cache locations are implemented. Migration 11 preserves existing projects/runs/counters; association seeds unmaterialized accepted IDs and invalidates stale source operations under a row lock. Remote projects use fetch-on-creation; remote online allocation is implemented below; remote uploads are implemented below. Source replacement, branch updates, aliases and automatic checkout discovery are deferred. Contracts live in [CLI](cli.md#remote-project-settings) and [architecture](architecture.md#remote-project-settings).

Implemented remote shared creation from the configured branch or explicit revision, using complete validation, immutable snapshots, branch provenance, atomic catalog/run insertion and monotonic counter advancement. Keep fetch/validation outside the transaction and recheck source settings under the project lock. Failure creates no run and never falls back to an older catalog. Remote checkout association and online allocation are implemented below; remote uploads are implemented below; retire legacy acceptance only after its consumers are migrated. Existing saved runs remain Git-independent.

### Remote online allocation (implemented)

Explicit project selection and exact configured checkout remote matching replace server-visible checkout paths for remote projects. The service freshly acquires its configured branch with draft validation, allowing placeholders while rejecting malformed/duplicate IDs, and reserves above its persisted counter, assigned remote IDs and the checkout floor. No catalog/run is materialized; publish validation for run creation stays mandatory. Tests cover draft/publish separation, exact URL matching, serialized counters and source-setting conflicts. No schema change, automatic discovery, imports, publication commits or authentication is included.

### Standalone source cutover — approved and implemented

1. Optional `[local].default_branch` extends config version 1. Local start/run-create share typed source selection, flag exclusion, strict branch names, missing-default errors, and pinning before committed-config validation. No automatic config edits or persistent command overrides.
2. Local creation replaces acceptance and reports source/hash and excluded edits. Legacy metadata remains for allocation seeds only. Default storage, result/closure rules, and Git-free explicit-directory resume are preserved.
3. Implemented nullable per-run `source_branch` plus portable v4, including DB upload/export preservation. This narrowly scoped DB/format change prevents new local archives losing provenance when uploaded; remote-configured shared creation now retains provenance too; unassociated legacy local projects retain acceptance. Existing rows/archives remain unknown; no backfill or migration to a different starting commit.
4. Verification covers precedence/mutual exclusion; same-name tag versus branch; missing/invalid branch; explicit HEAD without default; differing checkout/committed config; dirty source exclusion; ref movement after pinning; invalid catalogs despite valid caches; v1–3 reading/v4 round trips; provenance after writes/close/upload and retargeting; preserved counters; and Git-free resume after branch/repository removal. Default builds/tests must still need no DB; opt-in DB tests cover the new column/transfer.

The local creation and minimal provenance storage increment is approved. It includes clearing branch provenance on upload retargeting. Unassociated legacy projects still use acceptance; remote-configured projects use fresh acquisition. Automatic onboarding, source editing, patch generation, upstream merging, and machine-level settings remain deferred. Service branch selection remains independent of the local config table.

**Separate future approvals:** working-document storage/editor and Markdown patch review/download; manual tested-version references/freshness; then explicit upstream three-way integration with conflict review and base advancement. Before editing, discuss invalid draft/save/execution boundaries and missing/duplicate-ID annotation handling. Before merging, define document/generation checks, file lifecycle, cancellation, and closure coordination. Existing runs map to starting = base = working until edits; a future versioned archive must distinguish these, without reinterpreting legacy commit/provenance fields.

## Deferred details

- Richer Markdown/long-case boundaries and navigation semantics.
- Historical reuse enforcement, cross-mode/clone allocation coordination, and any later reservation ledger; no smart restoration.
- Draft persistence, deletion freshness, ID reuse in runs, and source deletion versus membership removal.
- Import verification without Git objects, local artifact replacement-generation guards, and history across runs; overwritten-result history is not required.
- Reopening, attempts/audit logs, automated timeout reconciliation/idempotency, retention/deletion/GC.
- Portability, hostile/concurrent filesystem access, resource limits, Git batching/cancellation, and revision-bound identity caches.
- Lowest priority: run filters by file/directory/ID (combination rules, unknown selectors, and membership); separately versioned suites remain deferred.

Remote run uploads are implemented: preview pins a publish-valid remote commit, exact source/index comparison rejects run-specific edits, and each upload creates a fresh run under the project lock. Open/closed state, results, attribution and provenance are preserved. Legacy acceptance cleanup follows separately.
