# Product and workflows

qar is a lightweight execution layer for Git-based test documentation. Teams keep ordinary Markdown and their existing Git workflow; qar adds shared runs with combined results from humans, automation, and AI agents. The initial audience is a technically proficient QA engineer or SDET in a small or medium team; this is a product hypothesis, not validated demand.

These rules are agreed direction. See the [roadmap](roadmap.md) for implementation status and priorities.

## Repository and cases

Git is authoritative for published cases; a run's database or standalone directory owns its execution state. Only the configured managed directory is case-validated. A connected repository can contain unrelated application content. `cases/` is this project's catalog, not a hard-coded product requirement.

One Git repository is one qar project. One service handles multiple projects; multiple checkouts share a project. Managed directory and published branch are settings, not identities. Each project owns its case-ID namespace, allocation counter, accepted state, and runs. Cross-repository runs are excluded. Registration limitations are recorded in the roadmap.

Outermost checkboxes become cases, nested checkboxes become steps, and checkbox state does not represent a result. Opening-line numeric IDs survive moves and renames. Drafts may omit IDs/use placeholders; published catalogs require assigned, unique IDs. See the [Markdown reference](markdown-format.md) for grammar and recovery. Preserve source and unrelated content when interpreting or editing documents.

Retired-ID reuse is configurable and allowed by default, without restoration workflows or semantic inference. Historical snapshots survive deletion/reuse. Links keyed only by an ID may follow an unrelated reused case; qar cannot distinguish that from restoration.

## Repository onboarding

`qar init` configures a checkout offline, preserving existing content and creating missing managed directories/root `qar.toml`. Track the managed path, never UUIDs, credentials, service addresses, or machine settings. Run draft validation and commit configuration through the normal Git workflow. Setup is distinct from connection and publication; configuration/error rules are in the [CLI reference](cli.md#initialization-and-configuration).

`qar connect` associates an existing checkout with a service-owned shared project. Discover projects through the chosen Git remote and known service. A new machine needs a default service or an explicit project URL such as `qar connect <project-url>`; the remote alone does not identify a qar service. Verify repository/configuration compatibility before saving a local association. Show service, repository, published branch, and project URL. Repeated connection confirms the same association. If no project matches, show detected settings and offer creation; concurrent teammates must converge on one shared project.

When remotes are ambiguous (for example, fork `origin` versus team `upstream`), ask which repository to connect rather than guessing or equating forks. Without a remote the service can read, initialization/draft validation still work, but shared connection is unavailable. Teammates normally use `git clone`, then `qar connect`; browser-only users need no checkout.

Local configuration, service connection, and run readiness are distinct states. Successful connection never implies an accepted catalog: report its accepted hash or why acceptance is pending. The service owns shared registration and its bare partial clone; a repository UUID in tracked configuration is not the selected discovery model. Repository matching/alias rules, local association storage, and service-selection precedence remain open; uniqueness is one project per repository per service.

## Publication workflow

The selected integration style fits existing commits, reviews, and protected branches:

1. Edit checklists, preserving existing IDs and allowing placeholders for new cases.
2. Explicit formatter-like `fix` assigns missing IDs with minimal source edits.
3. Commit/push normally. Required read-only publish checks validate the exact proposed state, complete IDs, uniqueness, and configured identity policy.
4. Existing repository controls govern merge to the configured published branch (`main`/`master`, for example). No intake branch or extra manual publication ceremony is required.
5. qar validates that published commit and advances accepted catalog/hash together. Invalid content retains the previous accepted catalog and exposes the discrepancy.

An existing ID on an edited case is expected, not a duplicate against its own predecessor. Current-catalog duplicates are always invalid. Numeric allocation defaults to online; a repository can declare offline as its default in tracked `qar.toml`. Explicit `--offline` or `--online` overrides that setting. There is no silent fallback on service failure. Offline allocation cannot guarantee conflict avoidance across independent clones or with concurrent online allocation. Historical/reuse-policy enforcement and publication automation are not implemented.

Allocated numbers remain consumed even if the response is lost or writing Markdown fails. Gaps are allowed; automatic allocation never recycles them. This does not prohibit explicitly reusing a retired ID under the configured reuse policy.

Allocation advances above the persisted counter, working-catalog IDs, and current accepted-catalog IDs when available. It does not scan Git history: deleted historical IDs predating counter use are not retroactively protected. Offline and online counters are separate; switching modes does not synchronize them. Fix validates the full managed catalog and preserves existing IDs; it does not commit, push, or advance acceptance.

Dedicated-QA-repository automation may simplify formatting/merge later; formatter-like integration is the first workflow.

## Local run workflow

- Start always creates a new run, optionally named; the UUID remains its identity and names need not be unique. Discover the checkout/configuration and use its stored accepted commit. If acceptance is missing, ask which published branch to validate, show its exact validated commit, and require confirmation. Scripts provide an explicit branch and acceptance flag. Ref/acceptance races stop for review; never silently use working files or the current branch.
- Keep default runs in Git-ignored local storage, with an explicit directory override. List local runs with name, creation date, progress, and open/closed state; no global registry is needed initially. Open offers Resume or New; an explicit run directory works without its original repository.
- Start/open launch the browser and manage a temporary helper. Stopping it preserves saved results; retain unsaved-draft warnings. Resume preserves source and results. Branch switches, file watchers, and repository edits never silently replace a run's content.
- Browser closure/export controls remain the next increment; existing CLI closure/export work without automatic Git commits. Run-document editing and reviewed upstream merges remain future work under the existing editing model.
- VS Code offers New local run, Resume run, and Open run directory against the same storage and rules, with no manually started service. Bundled helper integration remains a technical proposal.

## Runs and results

Local-only execution creates and retains runs without HTTP/PostgreSQL. Git-friendly directories and local/service transfer share portable data and domain rules; the future frontend should reuse them too. Transfer never commits/pushes; closure and unknown execution-version invariants still apply.

A new run uses the stored accepted commit of the configured published branch, never an arbitrary revision or working files. If branch HEAD differs, use accepted state without waiting and show the discrepancy. No accepted catalog means no eligible source. Initially include all cases; later support selection by managed-relative files, directories, and/or test IDs.

Runs share an immutable starting catalog and retain independent results and working documents. Saved source remains readable without Git; later edits never mutate the shared starting point. Storage/deduplication details belong in [architecture](architecture.md#persistent-schema).

- Retain full source snapshots, paths, surrounding instructions, and case/step ranges. Edits/moves/deletions must not destroy historical readability.
- Each run retains its starting catalog and owns its working Markdown and annotations independently.
- Each case has at most one current annotation: passed, failed, skipped, blocked, or not run. Untouched cases have no record; resetting to not run retains a record and its revision.
- Optional details are arbitrary JSON and do not determine status. Explicit overwrite replaces status and all details; omitted details clear old details.
- First write creates revision 1. Overwrite requires the current per-result revision and increments it on success. Conflicts leave state unchanged. Keep only the latest result/number; attempts, history, and audit logs are deferred.
- Runs start open and can close with unexecuted cases. Closed snapshots/results are immutable. Resetting to not run is allowed only while open; reopening remains deferred.

The initial persistent CLI/API records results by case ID only. Every result reports its execution version as unknown: storing the run's commit does not prove which wording was tested. Callers cannot supply a tested-version claim in this increment. Explicit manual tested-version references and freshness calculations follow with editing. Closing an already closed run is rejected without changing its original closure time.

Local attribution (implemented for CLI/browser writes):

- Keep the current annotation's last writer and write timestamp, including comment edits and resets. Separate execution credit and author history are deferred. Attribution must distinguish humans, automation, and agents.
- Configure local qar identity once; new result writes require it and attach it automatically, without a per-run executor selector. Reads/exports remain available without identity. Setup may offer to copy Git name/email; preserve explicit qar settings. Personal settings and credentials stay outside repository configuration.
- Snapshot identity at write time; later configuration changes must not rename existing annotations. Local attribution is self-declared. Git name/email are hints, never proof of identity, permission, or grounds to merge actors automatically.
- Local-only browser/extension use needs no additional login and uses the qar process's local configuration, including when a service is used solely by its local user. A future VS Code extension must manage its runtime without requiring a separately started service. Shared-service writes instead need authenticated attribution; credential mechanisms remain under review.
- Transfers must preserve original attribution without upgrading self-declared claims to verified authorship. Legacy results have unknown authorship, never inferred from today's settings. Authenticated importer tracking and shared actors remain future work; local imports preserve self-declared authorship. See CLI for configuration and archive contracts.

Future scope includes a case's history across recent runs, without requiring general cross-run reporting. This uses each run's retained current result and snapshot, not a history of overwritten results within a run. ID-reuse and case-version context must remain visible rather than implying semantic continuity.

The annotated checklist displays each Markdown file in source order, including prose and nested steps. A gutter beside each identified case row shows its status and editable comment. Passing takes one click. An unexecuted row displays “Not run”. UI, CLI, automation, and agents share the run API, with live updates over WebSockets.

The viewer is a workspace with a file chooser and one active document. Markdown remains continuous, with case ID/status on the left and one-line comments on the right. Document bodies load on selection; a compact result bar provides the overview. Column borders resize, IDs default to hidden, and metadata hover/focus highlights matching cells without altering Markdown. Offline exports remain read-only snapshots. The localhost UI records results/comments against PostgreSQL or a run directory, with live updates and manual refresh as a fallback; source editing remains future scope.

Live-update scope includes standalone runs updated concurrently through the CLI, as well as service runs. Agents use CLI result commands, not direct archive edits. Browser refreshes fetch only the active document's results and aggregate run-wide status counts; they never fetch other documents' result details. Result changes do not reload Markdown. Reconnect recovery follows the same scope. Clean rows update automatically. A changed row with an unsaved draft keeps its original baseline and requires Review before replacement. Closure disables writes without discarding drafts. Reconnects resynchronize current state rather than replaying an event history. Replacing a local run directory during execution remains unsupported; reload the workspace after deliberate artifact replacement.

Unexecuted rows show pass/fail shortcuts and an icon-only dropdown for skipped and blocked. Selecting an executed status replaces those controls with a colored status label and dropdown containing all statuses, including Not run. Resetting restores the shortcuts, keeps the comment/details, and increments the revision. Status changes save immediately. Comments save on losing focus, using the selected status; a comment without a status remains a draft. Status changes and comment saves replace existing results using their observed revision. A small ✕ discards the unsaved draft. Conflicts or uncertain delivery preserve drafts and require reviewing the latest result before another replacement. Unsaved drafts block file switching/refresh until saved or discarded. Comment edits preserve other object fields; opaque non-string/non-object details remain unchanged and cannot be edited through the comment input. Closed runs are read-only. These submissions still report execution version unknown.

## Imports

Future result-batch imports target an existing run when `runId` is provided, otherwise create one from accepted state. They must be atomic; unknown/out-of-run IDs and retries remain undecided.

Accepted limitation: MVP imports need not identify the executed commit/case version, so qar cannot prove execution matched the run snapshot.

Portable archives retain open or closed runs, snapshots, and results, separate from importing execution results into a run. Database upload requires an explicit target project and exact agreement with a valid commit in its repository, including context documents and committed configuration. The commit need not be accepted or on the published branch. Run-specific source changes are rejected. An optional import revision verifies against a later commit while preserving the original source hash as provenance; it does not modify the local archive or establish which wording was executed. Export/import does not replace database backups.

Each database upload creates an independent run with a fresh UUID, preserving the archive's name, timestamps, results/revisions, attribution, and open/closed state. Its original UUID never targets an existing database run. Repeated uploads create additional copies; no merging, replacement, or identical-upload no-op is supported. Imported source never advances project acceptance. Local export artifacts retain their separate warning/confirmation rules for whole-directory replacement, without merging; replacing an export artifact does not modify its source run.

## Source editing from runs — future

Executors edit the Markdown directly in the annotated checklist. Saved edits are immediately visible and executable in that open run. Validation shows problems inline. An incomplete edit preserves existing annotations. Git publication governs the starting catalog for future runs.

Status and comment follow the case ID across edits and moves. For manual results, compare the instruction text on the identified opening checkbox row with the version tested. A wording change preserves the result and shows “Changed since tested”. Moving the row or editing prose or nested steps leaves freshness unchanged. Rechecking records the version now tested.

Deleting a case leaves its last text and annotations visible under Deleted cases. Closing freezes the working documents and annotations together.

Review edits shows a file diff including prose. Offer Download patch at closure when edits exist and keep it available afterward. The patch contains only Markdown changes and identifies its base commit for local application. Later, executors can explicitly bring a newer accepted published revision into an open run.
