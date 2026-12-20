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

Build on the OS and architecture where the executable will run. Copy the executable to a directory on PATH. The viewer assets are embedded. Git is used for repository discovery, ID allocation and run creation. The interactive viewer opens in a browser and uses a foreground loopback helper. Existing portable run directories can be opened by path without their source checkout.

A clean checkout can start with `qar init`, `qar fix` and `qar validate --mode publish`. Review and commit the catalog and configuration. Configure authorship with `qar config identity --from-git` or provide your name and email explicitly. Then use `qar local start --branch main --name "Smoke"` with your branch name. Use `qar local list` and `qar local open PATH` for saved runs. A repository that explicitly sets online allocation requires `qar fix --offline` or a change to its allocation setting.

Use `cargo test --locked` for the standalone suite. The [local testing plan](local-testing.md) covers release smoke, UI, manual and performance work.

## Standalone runs

After installing qar and configuring identity, set [local] default_branch = "main" in root qar.toml, then use qar local start --name "Smoke test". Each start resolves and validates the current local branch tip and always creates a new run. Override per call with --branch NAME or --revision REV (not both); creation never fetches or silently chooses HEAD. Only committed catalog content is used; relevant working changes are reported. Browser launch is automatic; stop its foreground helper with Ctrl+C. qar local list shows saved runs and qar local open offers a selection. qar local open PATH resumes without the original repository. Use --no-browser --format json for headless helpers. Defaults live in ignored .qar/runs/; export elsewhere deliberately before committing archives to Git.

Use stable Rust 1.94 or newer. Native file locks coordinate CLI-only execution:

```powershell
cargo run --locked -- config identity --from-git
cargo run --locked -- local run create --repo-root . --branch main --out runs/my-run
cargo run --locked -- local result record runs/my-run 1 --status passed --execution-source manual
cargo run --locked -- local run show runs/my-run
cargo run --locked -- local run close runs/my-run
cargo run --locked -- local run export runs/my-run --out exports/my-run
```

Commit case IDs/source changes before creation; current worktree drafts are excluded. Saved directories can be executed/read without the original repository. Manually add an export to Git if desired; qar never commits/pushes it. Keep archives outside `cases/`. Generated `.gitignore` excludes locks/temp files. Test with `cargo test --locked --test portable_directory`; see [transfer contracts](cli.md#standalone-runs-and-export).

To view a local run, use `qar local run view runs/my-run --out run.html`. Open the entry file and keep its generated sibling `qar-view-UUID/` folder alongside it. Choose files in the sidebar; only the selected document page loads. Regenerate under a new filename for updated results. `cargo run --locked --example viewer_demo` writes `target/viewer-demo.html` plus companion pages (supply a different output argument if it exists). Focused checks: `cargo test --locked --test viewer`; optional framework-free control checks: `node tests/viewer_ui.cjs`.

For an interactive directory run, execute `cargo run --locked -- local run serve runs/my-run` and open the printed URL. For a synthetic demo without setup, use `cargo run --locked --example viewer_demo -- --serve`; the example prints its generated run directory and UI URL. Stop with Ctrl+C; the run data remains under ignored `target/`. Pass/fail shortcuts and the other-status dropdown save immediately; comments save on blur. Use the small ✕ to discard a draft and Review to resolve conflicts. Native HTTP checks: `cargo test --locked --test live_viewer`; UI state checks: `node tests/viewer_live_ui.cjs`.

## Repository conventions


Follow [AGENTS.md](../AGENTS.md). Check in Cargo.lock; keep credentials and machine-local files out of Git. Project Markdown uses UTF-8/LF, which does not authorize normalizing connected repositories' documents.
