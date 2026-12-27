# Package and install the native editor extension

Use the [installer prerequisites](../../docs/development.md#install-the-vs-code-extension) and the [isolated lab](../setup.md#open-the-lab-in-vs-code). Run the build from the candidate source checkout and the editor checks from the sample checkout.

- [ ] Package the matching native executable in a VSIX. <!-- test id=100 -->
  - [ ] Run `pwsh -NoProfile -File ./scripts/install-vscode.ps1 -PackageOnly` from the candidate source. Expect a VSIX under `target/vscode/` with the extension version and target platform in its filename.
  - [ ] Open the VSIX as a ZIP and inspect `extension.vsixmanifest`, `extension/package.json` and the bundled `extension/bin/qar.exe` on Windows or `extension/bin/qar` on Linux. Check the target matches the native OS and architecture and compare the included executable's digest with the target-specific build output.

- [ ] Use the bundled executable by default and honor an explicit override. <!-- test id=101 -->
  - [ ] Install the VSIX in the lab using its separate data and extensions directories. With those same flags, run `code --list-extensions --show-versions` and check for the packaged qar version.
  - [ ] Open the fixture in that profile with `qar.executablePath` empty. Start a run and record a result with **qar: Quick Pass**. Read it with the candidate CLI. On a shell without qar on PATH, this also verifies the installed package can run its bundled binary directly.
  - [ ] Point `qar.executablePath` to a nonexistent absolute path under the lab and refresh. Expect an error that the configured executable is unavailable. Clear the override and confirm refresh restores the same saved result.

- [ ] Keep repositories without managed cases usable and untouched. <!-- test id=134 -->
  - [ ] Open a fresh Git checkout in an isolated VS Code profile. Add an ordinary `README.md` containing a checkbox with an assigned case ID outside any managed directory. Do not initialize QAR yet.
  - [ ] Open Testing and the QAR view, then choose **Select Run**. Expect the no-runs message and no QAR gutter statuses or result lenses on the README. Confirm no `qar.toml`, `cases/` or `.qar/runs.db` was created.
  - [ ] Run `qar init` and leave the managed directory empty. Use **Start Run** explicitly. Expect `0/0 executed`, no members and no annotations on the README; its bytes remain unchanged.
