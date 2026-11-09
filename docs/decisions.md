# Decision register

This register distinguishes agreements from proposals. Documentation bootstrap does not approve application implementation.

## Latest product decisions — supersede earlier assumptions

- Local immutable catalog reads through the installed Git CLI are approved and implemented. Resolve one commit, read the configured managed tree and raw Markdown blobs without checkout, return commit provenance, and reuse existing validation. Missing Git is an operational error, not a fallback to working files. No new dependency, network synchronization, publication acceptance, or Git writes are introduced. See [local Git reads](git-reading.md).

- Rename the product, Rust package/library, and CLI executable to `qar` (short for QA repo). The existing checkout directory and GitHub repository URL remain unchanged; repository relocation is separate from the product rename.

- Position qar as a lightweight execution layer for Git-based test documentation. Prioritize a thin shared-run UI/CLI/API workflow with live combined results before online allocation, formatter automation, or provider write integration. Those features remain planned; execution-first changes sequencing, not identity, source-preservation, or accepted-catalog invariants. Updated ordering and pilot setup proposals are in roadmap.md.

- Implement the formatter-like workflow first: fit normal repository commits and PR/MR checks; no mandatory intake branch. Validation is read-only, while a future fix operation assigns IDs and edits files.
- Online numeric allocation is the default; offline allocation is an explicit backup, not a silent fallback. Allocation algorithm, reservation storage, and retry semantics are not yet selected.
- Reuse/reappearance of retired IDs is allowed by default and configurable. No explicit restoration or inferred semantic identity is required. Current-catalog duplicates remain forbidden. This supersedes the original permanent non-reuse rule.
- Keep project metadata simple: settings, branch naming, published IDs and accepted commit, with reserved/retired records only as required. Housekeeping commands are deferred and cleanup/recycling policies are undecided.
- Shared runs use a checklist-style UI with quick pass, other statuses, optional details, and collapsible file/directory groups. Initial all-cases run creation remains the current scope; custom selection is not implicitly approved.
- Live shared-run updates require WebSockets. Polling-only UI delivery is superseded; polling Git for branch changes remains a separate possible synchronization mechanism.
- Edit/add/delete original source from a run through the repository's Git workflow. After an originating edit is published and accepted, automatically update its row in the originating open run and stale any existing result. Other runs retain explicit adoption.
- Deleted originals leave visible run rows with a deleted indicator, retaining snapshots/results. Closed-run immutability still applies. Auto-add membership, deletion freshness, and race handling need decisions.

See [product workflows](product-workflows.md) and the [roadmap](roadmap.md). These are future behavior/design decisions, not authorization to implement all remaining features.

## Approved first implementation increment

The developer authorized implementation of the ready subset: a checklist-extraction Rust library with tests. It accepts one Markdown string and returns checkbox items with source byte ranges and nearest-checkbox parent indices. It does not interpret IDs, validate publication, edit files, or traverse directories. The broader validator remains proposed.

CommonMark structure with only the task-list extension is used for this increment. Original input remains caller-owned. Nested relationships are retained rather than flattened into a final step-execution model; navigation and richer content semantics remain open.

## Approved identity increment

Document-level identity parsing and diagnostics are approved and implemented through `parse_document`. IDs are positive ASCII decimal identifiers without leading zeros. Identity comments appear only after the checkbox on a case's opening line. `<!-- test id=104 -->` assigns identity; `<!-- test -->` and absent metadata are unassigned. The former TC prefix and `id=new` proposals are superseded. Metadata is case-sensitive. Multiple comments are errors even when identical.

Malformed, misplaced, multiple, and duplicate metadata produce blocking diagnostics with byte ranges; invalid identity is never treated as unassigned. Duplicate checking is document-local. Publication and allocation are not implemented; minimal source editing is a separate approved increment below. IDs are retained as strings without imposing an arbitrary integer-size limit.

## Confirmed direction and behavior

- Draft/publish local modes are implemented in the library and CLI. Draft remains the default. Publish requires assigned IDs for cases in scope, not steps; malformed/duplicate errors are unchanged. Partial publish checks do not require IDs in unselected context cases and never establish full-catalog readiness. Server-backed reservations/reuse-history and exact Git-state checks remain later increments.

- Selected-file validation is implemented with full working-tree context scanning. Report selected errors and conflicts involving selected files; block on unreadable context or unselected metadata errors that can hide identities. Suppress unrelated duplicates. No incremental-performance or full-catalog-validity claim. Selection requires existing exact managed-relative Markdown paths. JSON reports use schema version 2 for new scope/context semantics.

- A read-only `validate` CLI with human and versioned JSON output is approved and implemented. Defaults: repository root `.`, managed directory `cases`, human output. Exit codes: 0 local checks passed, 1 semantic diagnostics, 2 usage/load/output failure. JSON uses serde_json serialization, stable diagnostic codes, byte ranges, and human-oriented line/column locations. Reporting does not claim publication validity. See cli.md.

- Managed-directory loading and catalog validation are approved and implemented: recursive exact-lowercase `.md` discovery, sorted relative paths, no link following (reject symlinks/reparse points and special files), and cross-file ID diagnostics. Read errors fail the load; semantic errors retain candidates with diagnostics. Test-only tempfile and a Windows/Linux GitHub Actions workflow are approved.
- Cached/incremental selected-file validation remains a future requirement beyond the implemented full-context scan. Keep discovery separate from parsing/global checks; partial syntax validation must not claim full-catalog validity without unchanged-file identity context and required history.

- Minimal source editing with caller-supplied numeric IDs is approved and implemented. Insert absent comments before trailing spaces/tabs (and terminal backslash hard breaks); insert the ID inside an existing placeholder without normalizing its whitespace. Existing IDs cannot be overwritten. Reject source diagnostics, invalid requests, and duplicate IDs in the result; reparse and verify structure/identities before returning a new string. ID generation and filesystem writes remain out of scope.

- This source repository uses `cases/` as its own managed test catalog, loadable through the library API. Configuration-file loading is not implemented. Catalog cases cover current behavior and initially omit identity comments pending publication-time ID allocation.

- Ordinary Markdown in user-owned Git repositories; validation limited to a configurable managed directory.
- Git authoritative for published cases; server authoritative for runs and results.
- Rust backend and modular monolith; PostgreSQL preferred for server state; REST with OpenAPI preferred.
- Separate branch HEAD and last valid published commit. Accept catalogs as units; retain the last valid catalog on failure.
- Stable project-scoped IDs, configurable retired-ID reuse allowed by default, source preservation, and historical snapshots. Current catalog IDs remain unique.
- New runs include all cases from one accepted catalog. Multiple open runs are allowed.
- Four statuses; absence of a record represents no result. Freshness is independent metadata.
- Explicit complete-result overwrite; atomic concurrent updates; immutable closed runs.
- Explicit case-version switches preserve but stale results; accepted edits initiated from that run are automatically adopted there. Other runs remain pinned until explicit adoption.
- Optimistic editing concurrency; report conflicts and require resolution. Automatic merge is unnecessary for the MVP.
- Imports may create a run when runId is omitted; otherwise target an existing run. Atomicity is required under the selected policy.
- Native Windows and PowerShell without WSL; Docker optional later.
- Trusted local MVP without application authentication. Public unauthenticated write APIs are prohibited.
- English exclusively for communication, documentation, source, comments, commits, tests, and diagnostics. This replaces the handoff document's section 19 language instructions.
- Initial documentation, agent instructions, and local Git initialization are authorized.
- Outermost checkboxes automatically become cases inside the managed directory; nested checkboxes become steps. Checked and unchecked boxes have the same discovery meaning, independent of results.
- Identity metadata uses HTML comments. Drafts may omit IDs or use placeholders; the future fix workflow supplies numeric IDs before publish checks, online by default with explicit offline backup.
- Parsing continues through recoverable errors with location-based diagnostics. Malformed test metadata and invalid/duplicate permanent IDs prohibit publication of the complete catalog. Missing metadata on a new case or a deliberate placeholder is not an error.
- Use pulldown-cmark as the Markdown parsing library. Consume its event stream and source ranges; qar remains responsible for case interpretation, identity metadata, diagnostics, and minimal source edits.
- The first parser supports checklist cases only. Explicit long-case blocks are deferred to a later increment.

## Accepted limitation

MVP imports need not include the executed Git commit or case version. Matching the executed version to the run snapshot cannot be guaranteed.

## Hypotheses and assumptions

- Initial audience and workflow are product hypotheses, not validated demand.
- main is the initial assumed published branch, not a hard-coded requirement.
- One service and possible Docker Compose deployment are initial directions. Git polling is a proposed synchronization trigger; WebSockets are required for live shared runs.

## Proposals awaiting approval

- An immutable Git publication validator beyond the implemented local library and CLI.
- Explicit start/end markers for longer cases; deferred beyond the checklist parser.
- Multiple non-nested blocks per Markdown file.
- Retaining raw text, parsed structures, and source ranges separately.

Explicit blocks remain proposed for longer cases; checklist discovery and numeric identity grammar are agreed. See [Markdown format direction](markdown-format.md). Further increments require scope approval.

## Unresolved decisions

- Long-case boundaries and required content; extensions to the documented metadata recognition/recovery rules.
- Continuation paragraphs, mixed lists, deeper nesting, and navigation groups from folders/documents/headings.
- ID allocation and source write-back coordinated with exact-state publication.
- Future filename portability rules, traversal limits, and race-resistant snapshot access; current local traversal policy is documented in catalog-validation.md.
- Repository connection/creation policy, publication workflow, provider integration, and exact-state validation.
- Last-valid-reference storage, acceptance atomicity, and recovery.
- Individual case-version identity: commit linkage, content hashes, or internal identity.
- Numeric allocation authority, reservation/retry/cleanup semantics, offline conflict handling, and metadata recovery under configurable reuse.
- Unknown/out-of-run import IDs and exact conflict/atomicity semantics.
- Run lifecycle transitions and concurrency mechanics for results, version switches, and closure.
- Web/Git editing conflict presentation and persistence of drafts/previews.
- Rust web framework, database library, schema, and first end-to-end MVP boundary.

Discuss alternatives and obtain approval before resolving these in implementation.
