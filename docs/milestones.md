# Milestones

The [current roadmap](roadmap.md) is the authoritative proposed sequence for future work. It prioritizes shared execution before formatter automation and source editing, while preserving the formatter-like publication design. This file retains implementation history; older candidate ordering below is superseded by the roadmap. See [product workflows](product-workflows.md) for agreed behavior versus open mechanisms.

## Bootstrap — authorized

Scope: product and architecture context, explicit decision status, agent instructions, native Windows development notes, and local Git initialization. No application code, Cargo scaffold, remote repository, or infrastructure.

## Minimal ID source editing — approved and implemented

In-memory assignment of caller-supplied IDs to unassigned cases, with placeholder handling, hard-break preservation, atomic failure, and post-edit validation. Extensible byte-for-byte fixtures and error-path tests cover Unicode, LF/CRLF, multiple edits, duplicate IDs, existing IDs, and malformed input. This does not allocate IDs, write files, or implement publication.

## Managed-directory catalog validation — approved and implemented

Read-only directory discovery and cross-file diagnostics, tested with temporary trees and this repository's catalog. Initial Windows/Linux hosted CI succeeded for commit 426133b; local Windows symlink assertions remain privilege-dependent. Selected-file validation is a future requirement; discovery and validation remain separated internally. See [catalog validation](catalog-validation.md) for scope and risks.

## Validation CLI — approved and implemented

Read-only full-directory validation with human-readable and JSON output, file/case counts, path and source locations, and exit codes for valid, invalid, or failed loads. Executable integration tests and both-format self-catalog CI checks are included. No selected-file mode, ID allocation, or publication behavior is added. See [CLI documentation](cli.md).

## Selected files and validation modes — approved and implemented

Repeatable managed-relative file selection validates against full current working-tree identity context, with explicit partial scope and context-error labeling. Draft/publish local policy separates editable placeholders from ID-complete content. JSON schema version 2 reports scope, mode, selected paths, and context. Tests cover cross-file order, malformed/unreadable context, invalid paths, repeated policy application, and both output formats. Publish mode does not check ID history/reservations or accepted Git state.

## Local immutable Git reads — approved and implemented

Installed Git CLI, local commit resolution, managed-tree discovery, raw blob loading, and `validate --revision` with commit provenance. Existing content rules apply without accepting/publishing a catalog. Tests cover exact revision/source preservation, dirty working state, bare repositories, invalid input and unsupported entries, and missing Git. Remote operations, Git subset selection, and service acceptance remain deferred. See [Git reading](git-reading.md).

## Earlier first-milestone proposal — historical scope

Document-level identity parsing is implemented: numeric IDs, an empty test-comment placeholder, opening-line ownership, source ranges, recoverable diagnostics, and document-local duplicate checks. Minimal in-memory source editing is also implemented. ID allocation, filesystem writes, and publication remain deferred.

The original extraction subset is implemented as a Rust library: checkbox discovery, nearest-checkbox parent relationships, and source byte ranges. Tests include extensible paired Markdown/expected fixtures plus complete-range and empty-input checks. The proposal below provided context for the now-implemented local library increments; it does not authorize additional product scope.

A local Rust validator that reads a configured directory and reports case-format and ID diagnostics without changing input files. No server, database, frontend, hosting integration, Docker, or authentication.

The selected parsing library is pulldown-cmark. The first parser is checklist-only; explicit long-case blocks are deferred. Library and scope selection do not finalize the grammar or approve the full implementation milestone.

Checklist discovery, HTML identity comments, publication-time ID assignment, and tolerant extraction with publication-blocking diagnostics are agreed. Before implementation, finalize the minimal grammar, recovery, and directory boundary rules. Check native tooling before choosing a small library/CLI structure or dependencies. See [Markdown format direction](markdown-format.md).

Proposed acceptance criteria:

- Discover eligible files predictably within the configured boundary.
- Extract cases using the approved format and preserve original source text.
- Continue extraction with location-based diagnostics for malformed metadata and invalid/duplicate permanent IDs; distinguish unassigned new cases from errors.
- Keep extracted candidates separate from publication eligibility: errors must prevent accepting a partial catalog.
- Ignore unrelated content outside the managed directory.
- Verify source preservation, malformed input, duplicates, traversal boundaries, and stable identity after file moves using unit and filesystem integration tests.
- Run locally through native Cargo and PowerShell.

Identity history/allocation policy is not enforced by this stateless milestone. The original permanent non-reuse proposal is superseded by configurable retired-ID reuse, allowed by default. Local validation alone does not establish publication validity or enforce branch protection.

This milestone comes first because publication, snapshots, and interfaces all depend on knowing what constitutes a valid catalog. It provides a small Rust learning increment without infrastructure.

## Later candidate increments — sequencing not approved

Historical proposal only; use the current roadmap linked above. Online allocation can justify durable metadata/API work before runs, and WebSockets are required for shared-run delivery.

1. Immutable local Git-state validation and consistent catalog acceptance, including invalid-head fallback.
2. Identity reservation/versioning and in-process run/result invariants, with explicitly defined lifecycle and concurrency semantics.
3. PostgreSQL persistence and transactional integration tests.
4. A minimal REST API and thin client for one agreed end-to-end workflow.
5. Hosting integration and web workflows as justified by that workflow.

Revisit ordering as earlier decisions clarify dependencies. Each increment needs its own bounded scope and approval.
