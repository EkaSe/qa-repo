# Development and trying qar

Use native Rust/Cargo and Git on PATH. Windows/PowerShell and Linux are supported; WSL and Docker are not required. Check `rustc --version`, `cargo --version`, and `git --version` before relying on local tools/linkers. Ordinary working-file validation does not need Git; committed validation and Git integration tests do.

## Try it

Start with the [README quick start](../README.md#try-it-now); use the [CLI reference](cli.md) for options and output contracts. `cargo doc --no-deps --open` opens the library API; start with `AcceptedCatalog`, `Run`, and `RunError`.

To install the current executable locally:

```powershell
cargo install --locked --path .
qar validate --help
```

## Checks and fixtures

```powershell
cargo test --locked -- --nocapture
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

Focused runs: `cargo test --locked --test runs` or `cargo test --locked --test git`. Parser fixtures are extensible Markdown/expected pairs under `tests/fixtures/checklists/` and `identity/`, and source/ID/expected triples under `editing/`; each directory has a README.txt. Fixtures repeat with CRLF. `tests/runs.rs` covers domain invariants; `tests/git.rs` covers temporary local repositories and a local bare clone, without hosting accounts/network.

CI runs native Windows/Linux tests, catalog validation, and the demo; formatting/Clippy and the three viewer-control scripts run on Linux with Node 24. Node is test-only, with no npm packages or frontend build. Permission-sensitive Unix assertions may skip for privileged users. Windows filesystem symlink assertions may skip without Developer Mode/privileges; junction checks use built-in PowerShell and remain required. Git object-mode link/submodule tests do not need filesystem symlink privileges. Do not infer hosted success from local checks.

To try live updates, open the same run URL in two browser windows and record a result through the UI or the corresponding CLI result command. Both viewers update their current-file annotations and overall bar without reloading Markdown. Local directory updates are detected about once per second. Reload after restarting the helper because its request token changes. Focused checks: `cargo test --locked --test live_viewer`, `node tests/viewer_live_shell.cjs` / `node tests/viewer_live_ui.cjs`.

## Assigning case IDs

After `qar init`, run `qar fix` and review the Markdown diff. See the [allocation contract](cli.md#id-allocation). Automated coverage lives in `tests/allocation.rs`.

## Standalone artifact

Run `cargo build-local` from the repository root with native Rust and Cargo. It builds a release executable in a separate target directory.

| Platform | Executable | Optional packaging |
| --- | --- | --- |
| Windows | `target/standalone/release/qar.exe` | `Compress-Archive -LiteralPath target/standalone/release/qar.exe -DestinationPath target/standalone/qar-local-windows.zip -Force` |
| Linux | `target/standalone/release/qar` | `tar -czf target/standalone/qar-local-linux.tar.gz -C target/standalone/release qar` |

Build on the OS and architecture where the executable will run and copy it onto PATH. SQLite is bundled. Use Git for repository setup, ID allocation and explicit revision validation. The [local testing plan](local-testing.md) covers release and performance verification.

## Standalone runs

Use stable Rust 1.94 or newer when building from source. From a Git checkout with assigned case IDs:

```powershell
qar config identity --from-git
qar run create --name "Smoke"
qar run list --state open
qar run cases RUN --status not_run
qar result record RUN CASE_ID --status passed --execution-source manual
qar run close RUN
qar run export RUN --out smoke.json
```

Replace `RUN` and `CASE_ID` with values returned by the commands. Use `qar init`, `qar validate`, and `qar fix` to prepare a new checkout before creating a run. Saved uncommitted Markdown participates. SQLite stores membership and results locally under `.qar/`. The [CLI reference](cli.md#standalone-execution) covers overwrite, comments and resets.



## Install the VS Code extension

From the repository root, run the installer with PowerShell 7, Rust, and the VS Code Desktop CLI available.

```powershell
pwsh -NoProfile -File ./scripts/install-vscode.ps1
```

The script builds the native qar binary, writes a platform-specific VSIX under `target/vscode/`, installs it with `code --install-extension`, and verifies the installed version. It supports x64 and arm64 on Windows, Linux, and macOS. Use `-PackageOnly` to build the VSIX without installing it. Use `-CodeCommand` for another CLI path or `-VsCodeProfile` for a named VS Code profile.

Reload open VS Code windows after installation. The installed extension uses its bundled qar binary by default. An explicit `qar.executablePath` setting takes precedence.

Install the optional **qar rust** provider separately for navigation to annotated Rust tests:

```powershell
pwsh -NoProfile -File ./scripts/install-vscode.ps1 -QarRust
```

The provider bundles its own discovery helper and requires Git at runtime. Use the same `-PackageOnly`, `-CodeCommand`, and `-VsCodeProfile` options when needed.

## VS Code preview

Build qar with `cargo build --locked` and create a run with `cargo run --locked -- run create --name Smoke`. Open a desktop Extension Development Host from the repository root.

```powershell
code . --extensionDevelopmentPath "$PWD/extensions/qar"
```

In the development host, open trusted local checkout folders. Put qar on PATH or set `qar.executablePath` to the new binary under `target/debug/` (`qar.exe` on Windows). Use **qar: Start Run** or **qar: Select Run**. Open **Testing** to browse the run by file. Bind **qar: Next Outstanding Case** and **qar: Previous Outstanding Case** to shortcuts for navigation.

Configure a writer with `qar config identity --from-git` or set the name and email explicitly. Click **✓ Pass** or **✗ Fail** above an untouched case to record the outcome immediately, or click the native gutter icon to choose an outcome. You can also use **Test: Run Test at Cursor** from inside the checkbox. A saved outcome or reset prevents a first write.

On a case with a saved result, use **qar: Edit Comment...** to edit a single-line comment and **qar: Change Outcome...** to choose a new outcome or reset it. Press Enter to save, submit an empty field to clear the comment, or press Esc to cancel. Use the CLI for multiline or structured comments. If a save conflicts, reopening the comment editor restores your draft. To discard it, submit the current saved text. Drafts are held for the current VS Code session.

Put the cursor anywhere on the case line to see status, comment, execution source, last writer and update time in **Testing → qar case**. Use **Move View** to place it in the Secondary Side Bar. Browse the list and run progress in **Testing → qar**. In an open run, use **Record Status…** on an untouched case or **Change Status…** and **Edit Comment…** on a saved result. The dotted underline under the test identity comment marks the editor hover target and offers **Case actions…**. Under **Recent case history**, choose **Load recent history** to find that ID in up to ten other closed runs in the checkout. Expand a run entry for its final status and comment.

The extension refreshes after CLI writes and indexes unsaved edits in existing Markdown files. A case must also have a unique ID in the saved file before you can record or edit its result. Save all managed files before **qar: Start Run** or **qar: Assign Missing IDs**. Use **qar: Validate Catalog** for Problems diagnostics and **qar: Close Run** to freeze an open run.

For a saved case outside the active run, choose **Include in Run** from its identity comment's lightbulb/Quick Fix menu or the **qar case** view. Use **Exclude from Run** in that view for a current member. Expand **Excluded cases** to restore a removed member and its result before closure. Missing IDs offer **Assign ID to this case** through Quick Fix on the placeholder, or the checkbox when no comment exists. Save managed files before assignment.

A copied case with a duplicate ID offers **Assign a new ID to this copy** on its identity comment. This changes only the selected copy's ID. Including a saved unique case is allowed while unrelated drafts still lack IDs.

The QAR view's overflow menu offers **Bind Current Commit…** and **Close and Export…** for open runs. Close confirmation shows the database path and advisory Git warnings, with an explicit close-anyway choice. To bind, save editor buffers and commit/resolve changes in Git first. After closing, **Export JSON…** opens a Save dialog; cancelling leaves the run saved in `.qar/runs.db`. Use **Select Run** to reopen a closed run read-only and export it later. No action creates Git commits.

Use the QAR header's filter button to browse automated/manual/agent results or cases outside the run. Right-click a listed case to include or exclude it. **qar: Show Extension Log** opens the QAR Output channel. VS Code retains its log files, accessible through **Developer: Open Logs Folder**. Normal logs record activation, writes and failures. Enable Debug logging for command durations. Source text, result details and full command arguments are omitted.

The **Execution sources** row counts the current outcomes recorded by automation, manual testing and agents across the selected run. A comment edit keeps the source, and resetting a result removes it from the count. These numbers measure executions. Measuring coverage would also require the IDs of all mapped tests, including tests absent from the report.

Run `npm --prefix extensions/qar test` for extension checks (including deterministic scheduling tests using fake timers and deferred promises) and `cargo test --locked --test catalog_index` for the index contract. Run `cargo build-local` followed by `npm --prefix extensions/qar run test:execution` for the CLI integration checks, including concurrent edits, closure during a save, and preservation of evidence and execution source. The integration script also accepts an absolute executable path after `--`.

The opt-in Desktop end-to-end test uses Playwright to check live JUnit results, membership changes with unrelated drafts, selected/copied ID assignment, filtered listings, stable annotations while typing, commit binding, visible cancellation of changed-target submissions and closed-run export/cancellation. Run it from a graphical session with Node.js 22 or newer and VS Code Desktop installed. From the repository root, build qar and run the test with the actual VS Code executable (`Code.exe` on Windows).

```text
cargo build --locked
npm --prefix tests/vscode-e2e ci
node tests/vscode-e2e/junit-refresh.js PATH_TO_CODE_EXECUTABLE PATH_TO_QAR
node tests/vscode-e2e/junit-refresh.js PATH_TO_CODE_EXECUTABLE PATH_TO_QAR --empty
node tests/vscode-e2e/junit-refresh.js PATH_TO_CODE_EXECUTABLE PATH_TO_QAR --preflight
```

The test uses a temporary checkout and VS Code profile. On failure it writes a screenshot to `target/vscode-e2e/`. Playwright attaches to the installed VS Code window over loopback and needs no browser download.

The `--empty` scenario checks an unconfigured repository without managed files, then an initialized empty catalog. Opening ordinary Markdown and selecting a run must not create configuration, managed files or a database; starting an explicit empty run must ignore checkbox cases outside the managed directory.

The `--preflight` scenario pauses an editor comment submission after the CLI reads the catalog in a disposable two-folder workspace. It checks that switching the active run or introducing an external duplicate in the same catalog cancels the edit and retains its draft. An external duplicate in the other folder leaves the edit eligible to save.

### Testing settings

These VS Code settings make the gutter open the Run profile, preserve unsaved buffers and keep focus in the editor. They apply to other testing extensions in the workspace.

```json
{
  "testing.gutterEnabled": true,
  "testing.defaultGutterClickAction": "run",
  "testing.saveBeforeTest": false,
  "testing.automaticallyOpenTestResults": "neverOpen"
}
```

## Record automated checks

Linked Rust tests use `#[qar_test::qar_test(ID)]` in place of `#[test]`. The test runner sees the case ID in each generated name. The report annotation command copies it into `qar.case_id` for QAR import.

With [nextest](https://nexte.st/docs/installation/pre-built-binaries/) installed, run the linked tests and produce an annotated report:

```text
cargo nextest run --locked --profile qar --no-fail-fast -E 'test(/^qar_case_/)'
cargo run --locked -p qar-test --bin qar-junit-annotate -- target/nextest/qar/junit.xml target/qar-pilot.xml
```

Run the annotation step after nextest produces a complete report, including when tests failed. Use a fresh annotated output path on each run. Pass the resulting XML to [`qar result import-junit`](cli.md#junit-xml-results) with the UUID of an open run whose pilot cases are untouched. Preview with `--dry-run` before recording.

The [`qar-test` package](../crates/qar-test/README.md) can be used as a path development dependency in another Rust repository. Its exporter accepts and annotates JUnit XML independently of QAR's database.

Set `QAR_EXTENSION_JUNIT` to an absolute, unused XML path before running the extension's `test:execution` command. It reports case 86 from the editor-to-CLI comment check. The report only contains checks the script reached. Import it into the same local run with `qar result import-junit`.

## Repository conventions


Follow [AGENTS.md](../AGENTS.md). Check in Cargo.lock; keep credentials and machine-local files out of Git. Project Markdown uses UTF-8/LF, which does not authorize normalizing connected repositories' documents.
