# Product and workflows

qar is a lightweight execution layer for Git-based test documentation. Teams keep ordinary Markdown and their existing Git workflow; qar adds shared runs with combined results from humans, automation, and AI agents. The initial audience is a technically proficient QA engineer or SDET in a small or medium team; this is a product hypothesis, not validated demand.

These rules are agreed direction. See the [roadmap](roadmap.md) for implementation status and priorities.

## Repository and cases

Git is authoritative for published cases; a run's database or standalone directory owns its execution state. Only the configured managed directory is case-validated. A connected repository can contain unrelated application content. `cases/` is this project's catalog, not a hard-coded product requirement.

One Git repository is one qar project. One service handles multiple projects; multiple checkouts share a project. Managed directory and published branch are settings, not identities. Each project owns its case-ID namespace, allocation counter, immutable catalog snapshots, and runs. There is no project-wide accepted commit in the target design. Cross-repository runs are excluded. Registration limitations and migration status are recorded in the roadmap.

Shared projects keep their default source branch in service settings. Standalone creation reads its default from the checkout's `qar.toml` (`[local].default_branch`). Local and service defaults may intentionally differ; the service ignores this local setting for source selection. Local per-command `--branch` or `--revision` overrides the checkout default; supplying both is an error. Missing defaults require an actionable error, never fallback to HEAD, another branch, or legacy acceptance metadata. Persistent machine-level branch overrides are deferred.

Local branch selection resolves strictly under `refs/heads/`. Read checkout configuration to choose the default, then resolve the selected source once and use that commit's configuration for its managed directory and complete catalog validation. A checkout configuration change may intentionally change the local default; it cannot change the service default. Only committed source enters the run. Report relevant staged, unstaged, and untracked changes and their exclusion, distinguishing any checkout configuration used for selection. Display the selected source and exact commit at creation, retaining the selected branch as descriptive provenance where applicable. Service revisions resolve in the service repository; an unpublished checkout branch is available only locally.

Outermost checkboxes become cases, nested checkboxes become steps, and checkbox state does not represent a result. Opening-line numeric IDs survive moves and renames. Drafts may omit IDs/use placeholders; published catalogs require assigned, unique IDs. See the [Markdown reference](markdown-format.md) for grammar and recovery. Preserve source and unrelated content when interpreting or editing documents.

Retired-ID reuse is configurable and allowed by default, without restoration workflows or semantic inference. Historical snapshots survive deletion/reuse. Links keyed only by an ID may follow an unrelated reused case; qar cannot distinguish that from restoration.

## Repository onboarding

`qar init` configures a checkout offline, preserving existing content and creating missing managed directories/root `qar.toml`. Track the managed path, never UUIDs, credentials, service addresses, or machine settings. Run draft validation and commit configuration through the normal Git workflow. Setup is distinct from connection and publication; configuration/error rules are in the [CLI reference](cli.md#initialization-and-configuration).

`qar connect` associates an existing checkout with a service-owned shared project. Discover projects through the chosen Git remote and known service. A new machine needs a default service or an explicit project URL such as `qar connect <project-url>`; the remote alone does not identify a qar service. Verify repository/configuration compatibility before saving a local association. Show service, repository, published branch, and project URL. Repeated connection confirms the same association. If no project matches, show detected settings and offer creation; concurrent teammates must converge on one shared project.

When remotes are ambiguous (for example, fork `origin` versus team `upstream`), ask which repository to connect rather than guessing or equating forks. Without a remote the service can read, initialization/draft validation still work, but shared connection is unavailable. Teammates normally use `git clone`, then `qar connect`; browser-only users need no checkout.

Local configuration and service connection are distinct from successful run creation. Connection establishes repository/settings access; each creation acquires, resolves, and validates its own source. The service owns shared registration and its bare partial clone; private Git access uses its OS account's Git credential helper or SSH agent, independently of executor identity. qar stores no repository credentials. A repository UUID in tracked configuration is not the selected discovery model. Initial service registration matches exact configured remote URLs only; HTTPS/SSH spelling, redirects and forks are not automatically equated. Explicit association preserves an existing project UUID/history; a new registration never guesses a legacy checkout association. Successful configuration does not prove access or readiness. Alias rules, local association storage, and service-selection precedence remain open; uniqueness is one project per repository per service.

For the localhost pilot, existing acquisition timeouts, source/metadata limits and monitored cache growth are sufficient for trusted configured repositories. Strict transfer/disk/memory quotas and stronger credential-helper isolation are deferred. This does not authorize public unauthenticated service access.

## Publication workflow

The selected integration style fits existing commits, reviews, and protected branches:

1. Edit checklists, preserving existing IDs and allowing placeholders for new cases.
2. Explicit formatter-like `fix` assigns missing IDs with minimal source edits.
3. Commit/push normally. Required read-only publish checks validate the exact proposed state, complete IDs, uniqueness, and configured identity policy.
4. Existing repository controls govern merge to the configured published branch (`main`/`master`, for example). No intake branch or extra manual publication ceremony is required.
5. On default shared-run creation, qar fetches the configured published branch, resolves the observed head once, validates its complete managed catalog, and snapshots that exact commit. A failed fetch, resolution, or validation prevents creation with actionable diagnostics; there is no older-valid fallback.

No background Git fetching/polling, separate acceptance step, or branch-rewrite approval is part of this design. The published branch supplies the default source; it is not the only eligible source. Explicit `--revision` creation selects a resolvable commit in the configured repository and requires the same complete validation. A valid observed head may follow a rewind or force-push. CI checks remain useful repository controls, without updating a qar acceptance pointer. Current implementation compatibility and bounded migration are in [roadmap](roadmap.md#creation-migration-proposal).

An existing ID on an edited case is expected, not a duplicate against its own predecessor. Current-catalog duplicates are always invalid. Numeric allocation defaults to online; a repository can declare offline as its default in tracked `qar.toml`. Explicit `--offline` or `--online` overrides that setting. There is no silent fallback on service failure. Offline allocation cannot guarantee conflict avoidance across independent clones or with concurrent online allocation. Historical/reuse-policy enforcement and publication automation are not implemented.

Allocated numbers remain consumed even if the response is lost or writing Markdown fails. Gaps are allowed; automatic allocation never recycles them. This does not prohibit explicitly reusing a retired ID under the configured reuse policy.

Allocation never lowers its persisted counter and incorporates working-catalog IDs. Pending legacy accepted hashes are allocation-only migration inputs: reconcile their IDs before clearing them, never use them to select run source. It does not scan Git history: deleted historical IDs predating counter use are not retroactively protected. Offline and online counters are separate; switching modes does not synchronize them. Fix validates the full managed catalog and preserves existing IDs; it does not commit or push. For remote-configured projects, online allocation instead fetches the configured service branch and incorporates assigned IDs from the complete draft-valid catalog; placeholders are allowed for bootstrap. This never relaxes publish validation for run creation.

Dedicated-QA-repository automation may simplify formatting/merge later; formatter-like integration is the first workflow.

## Local run workflow

- Start always creates a new run, optionally named; the UUID remains its identity and names need not be unique. Select a local branch/revision using the precedence above, without network access, then completely validate the pinned commit. No accepted-commit confirmation or implicit current-branch selection is required. A moving branch does not replace the exact commit already observed for this request.
- Keep default runs in Git-ignored local storage, with an explicit directory override. List local runs with name, creation date, progress, and open/closed state; no global registry is needed initially. Open offers Resume or New; an explicit run directory works without its original repository.
- Start/open launch the browser and manage a temporary helper. Stopping it preserves saved results; retain unsaved-draft warnings. Resume preserves source and results. Branch switches, file watchers, and repository edits never silently replace a run's content.
- Browser closure/export controls remain deferred; existing CLI closure/export work without automatic Git commits. Run-document editing and explicit upstream integration require separate bounded increments.
- VS Code offers New local run, Resume run, and Open run directory against the same storage and rules, with no manually started service. Bundled helper integration remains a technical proposal.

## Runs and results

Local-only execution creates and retains runs without HTTP/PostgreSQL. Git-friendly directories and local/service transfer share portable data and domain rules; the future frontend should reuse them too. Transfer never commits/pushes; closure and unknown execution-version invariants still apply.

A new shared run fetches the configured published branch by default, observes its head once, and uses that exact fully validated commit. Explicit revisions are also eligible; standalone creation resolves local objects only. Acquisition limits and revision syntax must be explicit. Failure stops creation rather than choosing another commit. Cached snapshots may supply bytes/indexes only when applicable to the selected commit and current validation rules; they do not excuse required fetching/resolution or prove execution. Each run records its exact starting commit. Initially include all cases; run selection is lowest priority.

Runs share an immutable starting catalog and retain independent annotations and an editable working copy, initially identical to that catalog. Saved run edits become immediately visible and executable in that run under the future draft/save contract. Saved source and resumed runs remain available without fetching or consulting the source repository. Repository changes never automatically modify an existing run. Current implementations have no source editor; storage/deduplication and the proposed evolution belong in [architecture](architecture.md#working-documents-and-patch-bases).

- Retain full source snapshots, paths, surrounding instructions, and case/step ranges. Edits/moves/deletions must not destroy historical readability.
- Each run retains its starting catalog and owns its working Markdown and annotations independently.
- Each case has at most one current annotation: passed, failed, skipped, blocked, or not run. Untouched cases have no record; resetting to not run retains a record and its revision.
- Optional details are arbitrary JSON and do not determine status. Explicit overwrite replaces status and all details; omitted details clear old details.
- First write creates revision 1. Overwrite requires the current per-result revision and increments it on success. Conflicts leave state unchanged. Keep only the latest result/number; attempts, history, and audit logs are deferred.
- Runs start open and can close with unexecuted cases. Closed snapshots/results are immutable. Resetting to not run is allowed only while open; reopening remains deferred.

The initial persistent CLI/API records results by case ID only. Every result reports its execution version as unknown: storing the run's commit does not prove which wording was tested. Callers cannot supply a tested-version claim in this increment. Explicit manual tested-version references and freshness calculations follow with editing. Closing an already closed run is rejected without changing its original closure time.

Local attribution (implemented for CLI/browser writes):

- Keep the current annotation's last writer and write timestamp, including comment edits and resets. Attribution distinguishes humans, automation, and agents. Author history is deferred.
- Standalone outcomes also record how the check was executed. CLI outcome writes require an explicit manual, agent, or automation source. The standalone viewer records manual on a new or changed outcome, preserves the source on comment edits, and clears it on reset.
- Configure local qar identity once; new result writes require it and attach it automatically, without a per-run executor selector. Reads/exports remain available without identity. Setup may offer to copy Git name/email; preserve explicit qar settings. Personal settings and credentials stay outside repository configuration.
- Snapshot identity at write time; later configuration changes must not rename existing annotations. Local attribution is self-declared. Git name/email are hints, never proof of identity, permission, or grounds to merge actors automatically.
- Local-only browser/extension use needs no additional login and uses the qar process's local configuration, including when a service is used solely by its local user. A future VS Code extension must manage its runtime without requiring a separately started service. Explicit token-mode service access uses administrator-issued project-scoped bearer tokens and stable actors (human, automation or agent). Local mode remains login-free; supplying credentials to it is rejected rather than silently using local identity. Browser sign-in and public deployment remain future scope.
- Transfers must preserve original attribution without upgrading self-declared claims to verified authorship. Legacy results have unknown authorship, never inferred from today's settings. Token-authenticated uploads record the uploader separately from original authorship. Imported service-authenticated metadata becomes an imported claim, never verified identity in the destination; self-declared/unknown authorship stays unverified. Local imports preserve self-declared authorship. See CLI for configuration and archive contracts.

Future scope includes a case's history across recent runs, without requiring general cross-run reporting. This uses each run's retained current result and snapshot, not a history of overwritten results within a run. ID-reuse and case-version context must remain visible rather than implying semantic continuity.

The annotated checklist displays each Markdown file in source order, including prose and nested steps. A gutter beside each identified case row shows its status and editable comment. Passing takes one click. An unexecuted row displays “Not run”. UI, CLI, automation, and agents share the run API, with live updates over WebSockets.

The viewer is a workspace with a file chooser and one active document. Markdown remains continuous, with case ID/status on the left and one-line comments on the right. Document bodies load on selection; a compact result bar provides the overview. Column borders resize, IDs default to hidden, and metadata hover/focus highlights matching cells without altering Markdown. Offline exports remain read-only snapshots. The localhost UI records results/comments against PostgreSQL or a run directory, with live updates and manual refresh as a fallback; source editing remains future scope.

Live-update scope includes standalone runs updated concurrently through the CLI, as well as service runs. Agents use CLI result commands, not direct archive edits. Browser refreshes fetch only the active document's results and aggregate run-wide status counts; they never fetch other documents' result details. Result changes do not reload Markdown. Reconnect recovery follows the same scope. Clean rows update automatically. A changed row with an unsaved draft keeps its original baseline and requires Review before replacement. Closure disables writes without discarding drafts. Reconnects resynchronize current state rather than replaying an event history. Replacing a local run directory during execution remains unsupported; reload the workspace after deliberate artifact replacement.

Unexecuted rows show pass/fail shortcuts and an icon-only dropdown for skipped and blocked. Selecting an executed status replaces those controls with a colored status label and dropdown containing all statuses, including Not run. Resetting restores the shortcuts, keeps the comment/details, and increments the revision. Status changes save immediately. Comments save on losing focus, using the selected status; a comment without a status remains a draft. Status changes and comment saves replace existing results using their observed revision. A small ✕ discards the unsaved draft. Conflicts or uncertain delivery preserve drafts and require reviewing the latest result before another replacement. Unsaved drafts block file switching/refresh until saved or discarded. Comment edits preserve other object fields; opaque non-string/non-object details remain unchanged and cannot be edited through the comment input. Closed runs are read-only. These submissions still report execution version unknown.

## Imports

Future result-batch imports target an existing run when `runId` is provided, otherwise use the same creation-time acquisition/validation contract. They must be atomic; unknown/out-of-run IDs and retries remain undecided.

Accepted limitation: MVP imports need not identify the executed commit/case version, so qar cannot prove execution matched the run snapshot.

Portable archives retain open or closed runs, snapshots, and results, separate from importing execution results into a run. Database upload requires an explicit target project and exact agreement with a valid commit in its repository, including context documents and committed configuration. The commit need not be on the published branch. Run-specific source changes remain rejected, including after source editing becomes available, unless a separate upload increment is approved. An optional import revision verifies against another valid commit while preserving the original source hash as provenance; it does not modify the local archive or establish which wording was executed. Export/import does not replace database backups.

Each database upload creates an independent run with a fresh UUID, preserving the archive's name, timestamps, results/revisions, attribution, and open/closed state. Its original UUID never targets an existing database run. Repeated uploads create additional copies; no merging, replacement, or identical-upload no-op is supported. Uploads never change the project's default source or another run. Local export artifacts retain their separate warning/confirmation rules for whole-directory replacement, without merging; replacing an export artifact does not modify its source run.

## Source editing from runs — future

Executors edit the Markdown directly in the annotated checklist. Each run retains its immutable starting snapshot and owns its working documents. Saved run edits are immediately visible and executable in that open run. Validation shows problems inline and preserves drafts. Incoming Git snapshots require complete catalog validation. Missing/duplicate IDs never discard existing annotations or cause qar to guess attachment by position or wording; whether invalid text can be saved, which parts remain executable, and how unresolved annotations are displayed require explicit draft/save design. Git publication controls default source selection for future runs, not the contents of an existing run.

Status and comment remain tied to the case ID across edits and moves. Once manual tested-version tracking exists, compare instruction text on the identified opening checkbox row with the version tested: wording changes preserve the result but flag it for recheck; moving the row or changing surrounding prose/nested steps preserves freshness. Until that increment, execution version stays unknown; commit IDs, publication, or a result's presence must not be presented as freshness proof.

Deleting a case leaves its last text and annotations visible under Deleted cases. Closing freezes the working documents and annotations together.

Show pending/unpublished run changes relative to the current patch base and provide Review changes / Download patch. Initially that base is the immutable starting commit; patches contain only managed Markdown changes, including prose. Users apply and publish through their normal Git workflow. Closing freezes working documents and annotations together; review and patch download remain available afterward. Publishing outside qar does not automatically advance a run's base or clear its pending diff.

Later, an explicit Bring in repository changes action fetches/resolves and completely validates another Git snapshot. Three-way merge the current patch base, working documents, and incoming snapshot. Conflicts require explicit resolution. Application must recheck the expected working state and openness under coordinated locking, preserving concurrent annotations. Advance the patch base only after successful integration; retain the original starting commit. Subsequent patches compare the new base with working documents, so identical changes already published disappear from the pending diff after integration. Publication alone does not make results stale when instruction wording is unchanged. Source editing, tested-version tracking, and upstream merging each require bounded approval before implementation.
