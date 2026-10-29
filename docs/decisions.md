# Decision register

This register distinguishes agreements from proposals. Documentation bootstrap does not approve application implementation.

## Approved first implementation increment

The developer authorized implementation of the ready subset: a checklist-extraction Rust library with tests. It accepts one Markdown string and returns checkbox items with source byte ranges and nearest-checkbox parent indices. It does not interpret IDs, validate publication, edit files, or traverse directories. The broader validator remains proposed.

CommonMark structure with only the task-list extension is used for this increment. Original input remains caller-owned. Nested relationships are retained rather than flattened into a final step-execution model; navigation and richer content semantics remain open.

## Approved identity increment

Document-level identity parsing and diagnostics are approved and implemented through `parse_document`. IDs are positive ASCII decimal identifiers without leading zeros. Identity comments appear only after the checkbox on a case's opening line. `<!-- test id=104 -->` assigns identity; `<!-- test -->` and absent metadata are unassigned. The former TC prefix and `id=new` proposals are superseded. Metadata is case-sensitive. Multiple comments are errors even when identical.

Malformed, misplaced, multiple, and duplicate metadata produce blocking diagnostics with byte ranges; invalid identity is never treated as unassigned. Duplicate checking is document-local. Publication and allocation are not implemented; minimal source editing is a separate approved increment below. IDs are retained as strings without imposing an arbitrary integer-size limit.

## Confirmed direction and behavior

- A read-only `validate` CLI with human and versioned JSON output is approved and implemented. Defaults: repository root `.`, managed directory `cases`, human output. Exit codes: 0 local checks passed, 1 semantic diagnostics, 2 usage/load/output failure. JSON uses serde_json serialization, stable diagnostic codes, byte ranges, and human-oriented line/column locations. Reporting does not claim publication validity. See cli.md.

- Managed-directory loading and catalog validation are approved and implemented: recursive exact-lowercase `.md` discovery, sorted relative paths, no link following (reject symlinks/reparse points and special files), and cross-file ID diagnostics. Read errors fail the load; semantic errors retain candidates with diagnostics. Test-only tempfile and a Windows/Linux GitHub Actions workflow are approved.
- Selected-file validation is a future requirement. Keep discovery separate from parsing/global checks; selected-file syntax validation must not claim full-catalog validity without unchanged-file identity context and reservation history.

- Minimal source editing with caller-supplied numeric IDs is approved and implemented. Insert absent comments before trailing spaces/tabs (and terminal backslash hard breaks); insert the ID inside an existing placeholder without normalizing its whitespace. Existing IDs cannot be overwritten. Reject source diagnostics, invalid requests, and duplicate IDs in the result; reparse and verify structure/identities before returning a new string. ID generation and filesystem writes remain out of scope.

- This source repository uses `cases/` as its own managed test catalog, loadable through the library API. Configuration-file loading is not implemented. Catalog cases cover current behavior and initially omit identity comments pending publication-time ID allocation.

- Ordinary Markdown in user-owned Git repositories; validation limited to a configurable managed directory.
- Git authoritative for published cases; server authoritative for runs and results.
- Rust backend and modular monolith; PostgreSQL preferred for server state; REST with OpenAPI preferred.
- Separate branch HEAD and last valid published commit. Accept catalogs as units; retain the last valid catalog on failure.
- Stable project-unique IDs, permanent reservation after deletion, source preservation, and historical snapshots.
- New runs include all cases from one accepted catalog. Multiple open runs are allowed.
- Four statuses; absence of a record represents no result. Freshness is independent metadata.
- Explicit complete-result overwrite; atomic concurrent updates; immutable closed runs.
- Explicit case-version switches in open runs preserve but stale existing results.
- Optimistic editing concurrency; report conflicts and require resolution. Automatic merge is unnecessary for the MVP.
- Imports may create a run when runId is omitted; otherwise target an existing run. Atomicity is required under the selected policy.
- Native Windows and PowerShell without WSL; Docker optional later.
- Trusted local MVP without application authentication. Public unauthenticated write APIs are prohibited.
- English exclusively for communication, documentation, source, comments, commits, tests, and diagnostics. This replaces the handoff document's section 19 language instructions.
- Initial documentation, agent instructions, and local Git initialization are authorized.
- Outermost checkboxes automatically become cases inside the managed directory; nested checkboxes become steps. Checked and unchecked boxes have the same discovery meaning, independent of results.
- Identity metadata uses HTML comments. New cases may omit metadata or use placeholders; permanent IDs are assigned by the system during publication.
- Parsing continues through recoverable errors with location-based diagnostics. Malformed test metadata and invalid/duplicate permanent IDs prohibit publication of the complete catalog. Missing metadata on a new case or a deliberate placeholder is not an error.
- Use pulldown-cmark as the Markdown parsing library. Consume its event stream and source ranges; QARepo remains responsible for case interpretation, identity metadata, diagnostics, and minimal source edits.
- The first parser supports checklist cases only. Explicit long-case blocks are deferred to a later increment.

## Accepted limitation

MVP imports need not include the executed Git commit or case version. Matching the executed version to the run snapshot cannot be guaranteed.

## Hypotheses and assumptions

- Initial audience and workflow are product hypotheses, not validated demand.
- main is the initial assumed published branch, not a hard-coded requirement.
- One service, polling, and possible Docker Compose deployment are initial directions.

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
- Permanent deleted-ID reservation and its authoritative recovery source.
- Unknown/out-of-run import IDs and exact conflict/atomicity semantics.
- Run lifecycle transitions and concurrency mechanics for results, version switches, and closure.
- Web/Git editing conflict presentation and persistence of drafts/previews.
- Rust web framework, database library, schema, and first end-to-end MVP boundary.

Discuss alternatives and obtain approval before resolving these in implementation.
