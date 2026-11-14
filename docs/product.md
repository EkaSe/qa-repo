# Product and workflows

qar is a lightweight execution layer for Git-based test documentation. Teams keep ordinary Markdown and their existing Git workflow; qar adds shared runs with combined results from humans, automation, and AI agents. The initial audience is a technically proficient QA engineer or SDET in a small or medium team; this is a product hypothesis, not validated demand.

These rules are agreed direction. See the [roadmap](roadmap.md) for implementation status. Prioritize useful shared runs before allocation and Git-provider automation.

## Repository and cases

Git is authoritative for published cases; the future server owns runs/results. Only the configured managed directory is case-validated. A connected repository can also contain scripts, data, documentation, and unrelated application code. `cases/` is this project's catalog, not a hard-coded product requirement.

One Git repository is one qar project. One qar service handles multiple repositories/projects; multiple checkouts of the same repository connect to the same project. Managed directory and published branch are project settings, not separate project identities. Each project has its own case-ID namespace, allocation counter, accepted state, and runs. Every run belongs to one project; cross-repository runs are excluded. Project registration and persistent isolation are not implemented yet.

Outermost checkboxes become cases, nested checkboxes become steps, and checkbox state does not represent a result. Opening-line numeric IDs survive moves and renames. Drafts may omit IDs/use placeholders; published catalogs require assigned, unique IDs. See the [Markdown reference](markdown-format.md) for grammar and recovery. Preserve source and unrelated content when interpreting or editing documents.

Retired-ID reuse is configurable and allowed by default, without restoration workflows or semantic inference. Historical snapshots survive deletion/reuse. Links keyed only by an ID may follow an unrelated reused case; qar cannot distinguish that from restoration.

## Repository onboarding — init implemented, connect planned

`qar init` configures a repository offline, from anywhere inside its checkout. Find the Git root, use the managed directory (default `cases/`, selectable through `--managed-dir`), preserve existing checklists in place, and create root `qar.toml` with version 1 and the managed path. Create missing directories. Never put project UUIDs, credentials, service addresses, or machine-specific settings in this tracked file. Existing config is validated and preserved; a conflicting init override is an error. Run draft validation and show publication-blocking issues. Users commit/publish configuration through their normal Git workflow. Validation resolves explicit managed options before configuration before defaults; malformed config remains an error. Setup is not publication or connection.

`qar connect` associates an existing checkout with a service-owned shared project. Discover projects through the chosen Git remote and known service. A new machine needs a default service or an explicit project URL such as `qar connect <project-url>`; the remote alone does not identify a qar service. Verify repository/configuration compatibility before saving a local association. Show service, repository, published branch, and project URL. Repeated connection confirms the same association. If no project matches, show detected settings and offer creation; concurrent teammates must converge on one shared project.

When remotes are ambiguous (for example, fork `origin` versus team `upstream`), ask which repository to connect rather than guessing or equating forks. Without a remote the service can read, initialization/draft validation still work, but shared connection is unavailable. Teammates normally use `git clone`, then `qar connect`; browser-only users need no checkout.

Local configuration, service connection, and run readiness are distinct states. Successful connection never implies an accepted catalog: report its accepted hash or why acceptance is pending. The service owns shared registration and its bare partial clone; a repository UUID in tracked configuration is not the selected discovery model. Repository matching/alias rules, local association storage, and service-selection precedence remain open; uniqueness is one project per repository per service.

## Publication workflow

The selected integration style fits existing commits, reviews, and protected branches:

1. Edit checklists, preserving existing IDs and allowing placeholders for new cases.
2. A future explicit formatter-like `fix` assigns missing IDs with minimal source edits.
3. Commit/push normally. Required read-only publish checks validate the exact proposed state, complete IDs, uniqueness, and configured identity policy.
4. Existing repository controls govern merge to the configured published branch (`main`/`master`, for example). No intake branch or extra manual publication ceremony is required.
5. qar validates that published commit and advances accepted catalog/hash together. Invalid content retains the previous accepted catalog and exposes the discrepancy.

An existing ID on an edited case is expected, not a duplicate against its own predecessor. Current-catalog duplicates are always invalid. Numeric allocation is online by default, with explicit offline backup and no silent fallback. Offline allocation cannot guarantee conflict avoidance across branches. Allocation/reservations, safe file writes, historical/reuse checks, and publication automation are not implemented.

Keep metadata small: settings, branch naming, accepted commit, published IDs, and reserved/retired records only as required. Housekeeping can follow later. Dedicated-QA-repository automation may simplify formatting/merge further; it is not the first workflow.

## Runs and results

A future local-only mode should allow creating, executing, and retaining runs on one machine without a shared service. The current local pilot still uses a localhost service and PostgreSQL. Standalone storage, commands, and any exchange with shared projects require a separate design; this direction does not change accepted-source or snapshot invariants.

A new run uses the stored accepted commit of the configured published branch, never an arbitrary revision or working files. If branch HEAD differs, use accepted state without waiting and show the discrepancy. No accepted catalog means no eligible source. Initially include all cases; later support selection by managed-relative files, directories, and/or test IDs.

Runs starting from the same accepted source share an immutable catalog and its case index. Exact document versions can also be shared across catalogs, independently of paths. Acceptance records the validated commit; its catalog is retained when the first run needs it. Later edits belong to that run's working documents and never mutate the shared starting catalog. Stored run snapshots remain readable without the Git repository. The local pilot creates/reads these snapshots; editing/results and retention/deletion remain separate increments.

- Retain full source snapshots, paths, surrounding instructions, and case/step ranges. Edits/moves/deletions must not destroy historical readability.
- Each run retains its starting catalog and owns its working Markdown and annotations independently.
- Each case has at most one current result: passed, failed, skipped, or blocked. No result means no record, not a fifth status.
- Optional details are arbitrary JSON and do not determine status. Explicit overwrite replaces status and all details; omitted details clear old details.
- First write creates revision 1. Overwrite requires the current per-result revision and increments it on success. Conflicts leave state unchanged. Keep only the latest result/number; attempts, history, and audit logs are deferred.
- Runs start open and can close with unexecuted cases. Closed snapshots/results are immutable. Reopening/clearing results are outside the current increment.

Future scope includes a case's history across recent runs, without requiring general cross-run reporting. This uses each run's retained current result and snapshot, not a history of overwritten results within a run. ID-reuse and case-version context must remain visible rather than implying semantic continuity.

The annotated checklist displays each Markdown file in source order, including prose and nested steps. A gutter beside each identified case row shows its status and editable comment. Passing takes one click. An unexecuted row displays “Not run”. UI, CLI, automation, and agents share the run API, with live updates over WebSockets.

## Imports

An import targets an existing run when `runId` is provided, otherwise creates a run from accepted state. Imports must be atomic under their eventual conflict policy. Unknown/out-of-run IDs and retries remain undecided.

Accepted limitation: MVP imports need not identify the executed commit/case version, so qar cannot prove execution matched the run snapshot.

JSON run export/import is agreed future scope for portable run exchange/archive, separate from importing execution results into a run. Format versioning, snapshot/provenance contents, identity mapping, duplicate/retry handling, and importing open versus closed runs remain to be designed. An imported archive must not silently become the current accepted published catalog or overwrite a closed run. Export/import does not replace database backups.

## Source editing from runs — future

Executors edit the Markdown directly in the annotated checklist. Saved edits are immediately visible and executable in that open run. Validation shows problems inline. An incomplete edit preserves existing annotations. Git publication governs the starting catalog for future runs.

Status and comment follow the case ID across edits and moves. For manual results, compare the instruction text on the identified opening checkbox row with the version tested. A wording change preserves the result and shows “Changed since tested”. Moving the row or editing prose or nested steps leaves freshness unchanged. Rechecking records the version now tested.

Deleting a case leaves its last text and annotations visible under Deleted cases. Closing freezes the working documents and annotations together.

Review edits shows a file diff including prose. Offer Download patch at closure when edits exist and keep it available afterward. The patch contains only Markdown changes and identifies its base commit for local application. Later, executors can explicitly bring a newer accepted published revision into an open run.
