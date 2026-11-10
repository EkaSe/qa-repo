# Architecture and engineering decisions

Implemented choices are marked below; future mechanisms remain proposals. [Product](product.md) defines behavior; [roadmap](roadmap.md) records scope/approval and open choices. Rust modular monolith, explicit types, and shared domain operations across interfaces are agreed. Separate responsibilities do not require separate crates or provider traits.

## Implemented modules

| Module | Responsibility |
| --- | --- |
| `src/lib.rs`, `identity.rs` | Checklist/step discovery, identity grammar, source ranges, diagnostics |
| `src/editing.rs` | Minimal in-memory insertion of caller-supplied IDs; no allocation/file writes |
| `src/catalog.rs` | Source-independent construction, global ID checks, scope, draft/publish policy |
| `src/filesystem.rs` | Managed-path discovery, link/type checks, UTF-8, selected-file context |
| `src/git.rs` | Installed Git CLI, immutable local commits, raw tree/blob reads |
| `src/runs.rs` | Accepted snapshots, current results, per-result revisions, closure |
| `src/main.rs` | Read-only validation CLI and human/JSON reporting |

pulldown-cmark's events/byte ranges preserve source with a small dependency footprint. qar handles nesting and case semantics without a Markdown AST round trip. serde_json supplies CLI serialization and arbitrary result details; tempfile is test-only. See [Markdown](markdown-format.md) and [CLI](cli.md) for contracts; Rust API comments/tests cover operation-level behavior.

## Catalog loading and validation

Filesystem/Git loaders supply owned source and unique managed-relative paths to the same construction pipeline. Load failures return no partial catalog; semantic errors return candidates with blocking diagnostics. Empty catalogs are allowed. Global diagnostics, not individual Assigned identities, determine uniqueness. Native `PathBuf` sorting is deterministic per platform; identical cross-platform Unicode ordering is not promised.

`read_catalog(root, managed)` trusts the caller-selected root. Managed paths must be nonempty, relative, normal components without parent traversal. Discovery includes hidden entries, parses exact lowercase `.md`, and ignores other regular files. Reject symlinks, Windows reparse points (including junctions/cloud placeholders), and special files throughout the managed path/tree, even non-Markdown. Content must be UTF-8; displayed filesystem paths may be lossy.

`read_selected_catalog` requires existing exact managed-relative Markdown paths without duplicates/absolute paths/parent traversal. It still reads/parses everything: selected errors/conflicts and identity-hiding unselected metadata errors block; unrelated duplicates are suppressed. All documents remain available for locations. This is not incremental-performance or full-catalog validation. Deleted paths are not change operations. A future cached subset must combine changes/deletions/renames with unchanged identity context from one revision.

Loads default to draft. `Catalog::validate(Publish)` adds missing-case-ID errors within scope; steps need no IDs. Reapplying policy does not accumulate errors; returning to draft removes completeness errors without hiding syntax/duplicates. Local checks do not enforce reservations, historical reuse policy, or server acceptance.

Filesystem metadata checks/reads are not atomic or a hostile-filesystem boundary. Hard links, mounts, linked root anchors, path aliases/case/Unicode differences, and concurrent changes are not fully contained. No size/depth limits exist. Loads fail on the first discovery/read error and aggregate semantic errors only after successful acquisition.

## Immutable Git reads

`read_git_catalog(repository, managed, revision)` returns `GitCatalog { commit_id, catalog }`. Git on PATH is required only for these reads; missing Git is a specific error with no working-file fallback.

1. Verify the local repository; reject configured partial/promisor clones to prevent implicit fetching, including with older Git.
2. Resolve once to a full commit ID (`rev-parse --verify` with commit peeling).
3. Locate/traverse the managed tree via `ls-tree --full-tree -z`; read `.md` blobs with `cat-file blob` by object ID.

Use argument arrays without a shell. NUL-delimited records preserve spaces/tabs/newlines. Branches, annotated tags, commit expressions, bare repositories, and repository subdirectory anchors work; option-like revisions are rejected. Replacement objects are disabled and common repository/object environment overrides removed. Other local Git configuration is trusted.

No checkout, index/ref mutation, fetch/push, filters, or line-ending conversion occurs. Ranges refer to committed bytes and can differ from working-file CRLF offsets. The managed tree must exist; an existing tree without Markdown is valid. Reject links/submodules, including non-Markdown. Regular/executable blobs are supported. Managed names/content must be UTF-8; backslash, colon, and ambiguous components are rejected without claiming complete filename portability.

Git reads currently require the full directory (`--revision` cannot combine with `--file`). Complete repositories and locally available shallow history work. Concurrent pruning causes failure, not partial success. One subprocess per tree/blob favors simplicity; batching, caching, timeouts, cancellation, and resource limits are deferred. This is trusted-local functionality.

## In-memory runs

`AcceptedCatalog::from_published` consumes a Git catalog, checks full scope/hash/path shape, reparses source, and reruns publish content validation. It does not trust public mutable parser fields. The trusted caller identifies the actual stored accepted published commit and matching content; this model does not verify branch eligibility or store acceptance.

`Run::new(&accepted)` shares immutable full documents/case ranges through `Arc`; runs own independent current results. Private fields/read-only accessors protect snapshots. Writes use exclusive `&mut self`; record requires absence, overwrite compares the revision before replacing all fields, closure prevents writes. Revision overflow fails without mutation. No result history, generated run IDs, clearing/reopening, version adoption, or freshness transitions are implemented.

A future service must transactionally coordinate writes and closure. Rust borrowing protects this object in one process; it is not shared-client/database concurrency control.

## Future service — proposals

PostgreSQL and REST/OpenAPI are preferred directions, not selected libraries/schema. One service should own durable runs/results, snapshots, and acceptance metadata; JSONB is a possible details representation. Native Windows must work without WSL or mandatory Docker. Defer brokers, microservices, Kubernetes, custom Git hosting, and speculative infrastructure.

Proposed synchronization: fetch/poll the published branch, later add webhooks triggering the same operation. Validate an exact commit and atomically advance catalog/hash/derived metadata; retain accepted state on failure. Duplicate/delayed triggers must be harmless; older operations must not replace newer accepted state. Git merge and database update are separate transactions. Git indexes must be rebuildable; reservations/acceptance metadata need recovery beyond Git content. Never automatically rewrite history.

Proposed live delivery: REST writes plus WebSocket notifications, run revisions, reconnect/gap resync, and bounded delivery. Event ordering is separate from per-result overwrite revisions. Transactional coordination with closure remains to be designed.

Proposed allocation: atomic project reservations and payload-bound idempotency keys; mismatched retries conflict. Reservation gaps, expiry/recycling, offline numbering, and housekeeping are undecided. Retired-ID reuse does not imply allocator recycling.

Proposed source submission: retain source base and originating run/case, show minimal diffs, validate, then branch/commit/push and open a PR/MR through a provider API. Recheck conflicts around publication. Track pending/failed/accepted operations and make completion retry-safe. Acceptance and originating-run adoption are separate coordinated actions; respect closure and intervening results/version switches. Content fingerprints are proposed for detecting newer cases; scope/formatting semantics remain undecided. Store paths/commits separately from identity.

The initial trust model is localhost development. Authentication is deferred; never expose an unauthenticated write API publicly. Git permissions do not secure HTTP. Broader deployment needs a separate security decision; eventual repository credentials remain server-side with minimal permissions.
