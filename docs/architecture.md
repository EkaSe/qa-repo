# Architecture and invariants

## Direction

Rust modular monolith, with PostgreSQL preferred for server-managed state. Keep domain behavior explicit and avoid speculative interfaces or one crate per responsibility. No framework or database library is selected.

| Boundary | Responsibility |
| --- | --- |
| Parsing and validation | Discover cases in the managed directory; preserve source and ranges; diagnose invalid content and duplicate IDs |
| Repository integration | Read immutable Git states and integrate with existing repositories using standard Git where practical |
| Publication and catalog | Validate and accept a complete catalog; track branch HEAD separately from the last valid published commit |
| Identity and versions | Project-scoped IDs, allocation and configurable retired-ID reuse, and versions linked to authoritative content |
| Runs and snapshots | Pin consistent case content, explicitly switch versions, and enforce lifecycle invariants |
| Results and imports | Atomic writes/imports, explicit replacement, arbitrary details, and freshness tracking |
| API and CLI | Expose shared operations without bypassing domain rules |

These are conceptual responsibilities, not an approved package layout.

## Publication and availability

The published branch is initially assumed to be main. A changed Git state is validated as a complete catalog. Success advances the accepted catalog and last-valid reference together. Failure retains the previous catalog and exposes the rejected commit and diagnostics. New runs may still use that previous catalog; existing runs are unaffected. The UI must make lag behind branch HEAD visible.

Recovery is a corrective commit or revert, never automatic history rewriting. Branch protection, restricted direct writes, required checks, and restricted bypass permissions are intended controls; exact provider integration remains unresolved. Prefer Git-native operations for core repository work and provider APIs where checks, permissions, PRs/MRs, or webhooks require them. Do not build custom Git hosting.

Validation must bind to the exact state accepted. Storage and atomic advancement of the catalog/reference are not designed yet. Git-derived indexes must be rebuildable, but allocation/reservation and acceptance metadata require an explicit recovery design; do not assume a checkout alone contains them. Prefer the repository's existing formatter/check/merge workflow; no intake branch is required.

## Editing concurrency

Track the base version of an edit and compare it with the current published version before publication. If it changed, report a conflict and relevant differences and require explicit resolution. Automatic merging is not required. Validation and publication must also protect against races after the comparison.

The implemented parser retains raw source, parsed structures, and source ranges separately. Avoid whole-file AST round trips that normalize unrelated Markdown. Filesystem acquisition is isolated from source-independent catalog construction so the Git reader reuses the same parsing/validation pipeline without introducing a provider trait hierarchy.

The local Git reader now reuses that pipeline: `read_git_catalog` returns a resolved commit ID plus a catalog from raw blobs. The CLI exposes it through `--revision`. This establishes source consistency for the read, not server acceptance or publication eligibility. See [Git reading](git-reading.md).

## Persistence and deployment

PostgreSQL is preferred for transactions, uniqueness constraints, relational consistency, and concurrent updates. Potential entities include stable case identity, case versions, runs, pinned run cases, current results, and synchronization metadata. These are provisional concepts, not an approved schema. JSONB is a possible representation of result details. Git remains authoritative for published content.

Initially favor one service and simple deployment. Polling Git is a possible synchronization trigger; WebSockets are required for live shared-run updates. REST writes plus revisioned notifications and reconnect/resync are proposed, not finalized. Docker Compose and filesystem artifact storage are possibilities when needed. Native Windows development must work without Docker or WSL. Defer Kubernetes, microservices, brokers, dedicated search, and external object storage.

The MVP assumes trusted localhost development. Application authentication and authorization are deferred. Git permissions do not protect an HTTP API; deployment beyond localhost needs appropriate network/security controls. Store eventual repository credentials server-side with minimal permissions.

## Invariants

1. Published content comes from an accepted Git state.
2. Invalid Git content never replaces the last valid catalog.
3. Each new run uses one consistent accepted catalog revision.
4. Snapshots remain readable after source changes or deletion.
5. IDs remain stable across moves and renames.
6. Current catalog IDs are unique; retired-ID reappearance follows project policy, allowing reuse by default without explicit restoration.
7. Unrelated repository content is outside case-specific validation.
8. Editing one case does not silently rewrite unrelated Markdown.
9. Concurrent edits do not silently overwrite each other.
10. Existing results require explicit overwrite authorization.
11. Execution status and freshness are separate.
12. Closed runs are immutable.
13. Git-derived indexes are recoverable from authoritative data.
14. Imports do not claim version guarantees they cannot establish.

## Priority risks

- Malformed markers may silently remove cases from discovery.
- The checked Git state may differ from the accepted state because of a race.
- Failed synchronization may partially replace a valid catalog unless acceptance is atomic.
- Rebuilding an index may lose allocation/reservation state or historical policy context without an authoritative recovery strategy.
- Concurrent result writes, version switches, and run closure may violate invariants unless coordinated atomically.

## Early design constraints for run-originated editing

Retain original source/ranges and exact editing bases for minimal Git changes. Persist an originating operation/run/case relationship when publication is implemented, rather than using source offsets as persistent identity. Accepted edits automatically update their originating open run; other runs remain pinned. Deleted rows stay visible with retained snapshots/results. Publication completion and run update must be retryable and must respect closure and intervening row/result changes. See [workflow design](product-workflows.md) for agreed behavior and unresolved mechanisms.
