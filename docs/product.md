# Product and workflows

qar lets people, automated tests, and AI agents record outcomes against the same local checklist. Authors maintain ordinary Markdown in Git. A run captures **which cases belong to the session** and keeps their results as the checklist evolves.

This document describes the standalone workflow. Working-tree creation, SQLite execution and closed-run JSON export are available through the [CLI](cli.md#standalone-execution). The [roadmap](roadmap.md) tracks the editor, static report and history work.

## Repository and cases

Use `qar init` to configure the managed directory. Write checklists in your editor, validate drafts, and use `qar fix` explicitly to assign missing IDs. Review and commit changes through the usual Git workflow. See the [Markdown format](markdown-format.md) for case and step syntax.

## Local run workflow

1. **Start** a named or unnamed run from the current working tree, including saved uncommitted changes. Validate the entire managed catalog. Every case needs a unique assigned ID. Show actionable errors before creating a run. Creation and closure require no commit, branch selection, or network access.
2. **Capture membership once.** Include every case with its ID, one-line label from the opening checkbox line, and original managed-relative path. Exclude checkbox syntax and identity metadata from the label. The run has a UUID and creation time. Names may repeat.
3. **Execute** against the current files. Record results through VS Code or the CLI. Agents read current instructions from the workspace and submit results through qar. The saved label helps identify a case when its instructions are unavailable.
4. **Resume** by choosing a run from a list showing name, creation date, progress, and open or closed state. Resuming preserves membership and results across repository changes.
5. **Close** even with unexecuted or orphaned cases and uncommitted edits. Freeze membership, labels, paths, results, and closure time. A second close fails and preserves the original timestamp.

## VS Code execution

VS Code is the primary interactive interface. Activate one run per workspace folder. Switching or deactivating a run changes the annotations while preserving editor tabs and cursor positions. Edit and save the original Markdown as usual. Git handles review and publication.

The desktop preview supports one local workspace folder, an existing-run picker, sidebar progress, Problems diagnostics, and gutter statuses. Dirty files temporarily hide their statuses. Save to refresh the index and use **qar: Refresh Run** after external result writes or file moves. [Preview setup](development.md#vs-code-preview)

With the cursor on a saved case row, **qar: Quick Pass** records Passed and **qar: Record Result...** offers all four outcomes. Both require an untouched case and an open run, and record the execution source as manual. An explicit reset counts as an existing result. A conflicting write or run closure refreshes the editor and preserves the saved state. Recording leaves the Markdown checkbox as written.

Later editor increments add result replacement, resets, comment editing, writer and execution details, keyboard navigation, and explicit ID assignment.

| Workspace observation | Active run behavior |
| --- | --- |
| Unique member ID, including after a move or wording edit | Show the saved result beside its current row. Keep the original label and path. |
| Unique ID outside the run | Mark **Outside run** and exclude it from execution and progress. |
| Missing or duplicate ID | Show a diagnostic and disable ambiguous actions. Preserve saved annotations. |
| Member absent after a complete workspace scan | List under **Orphaned** with its saved label, original path, and result. Keep it in the progress denominator. |

An orphan is relative to the workspace being viewed. A branch switch can make it visible again. Matching uses the ID alone. qar does not compare text, infer freshness, or establish which wording was executed. Manual label editing is deferred.

## Runs and results

- Keep one current annotation per member. Outcomes are passed, failed, skipped, or blocked. Untouched cases have no record. Resetting to “Not run” retains a revisioned record.
- First write requires absence and creates revision 1. Replacement requires the observed revision and increments it. Explicit replacement replaces all details, including clearing omitted details. Editor comment changes preserve unrelated JSON fields.
- Refresh saved outcomes and progress when another client writes. Preserve drafts on conflicts or uncertain delivery and require review before replacement. Closure disables writes. Recording a result never changes the Markdown checkbox.

### Local attribution

Configure identity once outside the repository. Writes snapshot the latest writer and timestamp, including comment edits and resets. Local attribution is self-declared. Git name and email can seed settings. Reads and exports work without identity.

Execution source records how the current outcome was obtained. An agent performing an interactive check records `agent`. An agent running a deterministic test records `automation`. A human recording a manual outcome uses `manual`. Editing a comment updates the writer while preserving the execution source. Reset clears the source.

## Archives and history

Export a closed run to one versioned JSON file. Users may commit it outside the managed catalog. The archive contains the full execution record, including orphaned members, and can be read without Git history or the original workspace. It preserves labels, not complete instructions. A future static HTML report can display the archived state.

Future case history combines closed runs stored locally or recovered from repository archives. Show each run’s label, original path, date, and outcome to help identify possible ID reuse. Matching IDs alone cannot prove continuity. History uses each run’s final result.
