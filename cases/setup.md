# Disposable release lab

Use a regular terminal on Windows or Linux with Git and a browser. Keep the candidate and trusted executables at different absolute paths. Record the candidate build or commit, its SHA-256, OS and browser version. Keep the packaged candidate outside the source checkout. Close the lab terminals when done so their environment settings expire.

## Record using the trusted executable

From the real qar checkout, choose a committed catalog revision containing the cases you want to execute. Substitute absolute values for `TRUSTED`, `CHECKOUT`, `CATALOG_COMMIT` and `TRACKING_RUN`. Store the tracking run outside the checkout and candidate lab. Configure the trusted writer with its own `QAR_CONFIG_FILE` or existing personal configuration.

```text
TRUSTED validate --repo-root CHECKOUT --revision CATALOG_COMMIT --mode publish
TRUSTED local start --repo-root CHECKOUT --revision CATALOG_COMMIT --out TRACKING_RUN --name "qar release"
```

In PowerShell, invoke an absolute executable path with `& 'full path to executable'`. Quote paths containing spaces on either shell. Stop the trusted viewer with Ctrl+C and use `TRUSTED local open TRACKING_RUN` to resume. Record the observed outcome on the tracking case ID. Include candidate commands, expected and actual behavior, and evidence references in the result details. Fixture IDs such as 1, 2 and 3 refer to the candidate run. For CLI recording, specify the execution method with `--execution-source`.

## Create an isolated candidate checkout

Set `$bin` to the unpacked candidate executable. The helper `q` invokes that exact path. Use the same variable values in a second lab terminal when needed. Run each block in a fresh shell with no inherited Git checkout overrides.

### Windows PowerShell

```powershell
$bin = 'C:\path to candidate\qar.exe'
function q { & $bin @args }
$lab = Join-Path ([IO.Path]::GetTempPath()) "qar QA café $([guid]::NewGuid())"
New-Item -ItemType Directory -Path "$lab/template", "$lab/repo", "$lab/evidence" | Out-Null
$repo = "$lab/repo"
New-Item -ItemType File -Path "$lab/gitconfig" | Out-Null
$env:GIT_CONFIG_GLOBAL = "$lab/gitconfig"
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:QAR_CONFIG_FILE = "$lab/human.toml"
$env:QAR_LOCAL_LISTEN_ADDR = '127.0.0.1:0'
Set-Location -LiteralPath "$repo"
git init -b main "--template=$lab/template"
git config core.autocrlf false
git config user.name "Release Tester"
git config user.email "human@example.invalid"
```

### Linux shell

```bash
bin='/path to candidate/qar'
q() { "$bin" "$@"; }
lab=$(mktemp -d "${TMPDIR:-/tmp}/qar QA café.XXXXXX")
repo="$lab/repo"
mkdir -p "$lab/template" "$repo" "$lab/evidence"
touch "$lab/gitconfig"
export GIT_CONFIG_GLOBAL="$lab/gitconfig" GIT_CONFIG_NOSYSTEM=1
export QAR_CONFIG_FILE="$lab/human.toml" QAR_LOCAL_LISTEN_ADDR=127.0.0.1:0
cd "$repo"
git init -b main --template="$lab/template"
git config core.autocrlf false
git config user.name "Release Tester"
git config user.email "human@example.invalid"
```

## Prepare the shared fixture

From `$repo`, run `q init` and `q config identity --from-git`. Add the following section to the generated `qar.toml`. Create the two fixture files below with a UTF-8 editor. To test allocation, start with the ID on Assess the banner removed and use a placeholder `<!-- test -->` on Sign out. Run draft validation, then `q fix`.

```toml

[local]
default_branch = "main"
```

Save as `cases/a.md`.

```markdown
# Sign in to Café 🦀

Use the **demo account** in the local test environment. Keep the heading, this paragraph and the cleanup in the viewer.

- [ ] Sign in with valid credentials <!-- test id=1 -->
  - [ ] Fill the username and password.
  - [ ] Submit and check the account name.
- [x] Assess the banner <!-- test id=2 -->

Literal <em>HTML</em>, [relative instructions](notes/help.md), and ![sample badge](https://example.invalid/badge.png).

Cleanup: return to the sign-in screen.
```

Save as `cases/notes/b café.md`.

```markdown
# Sign-out

Use the signed-in demo account.

- [ ] Sign out <!-- test id=3 -->
  - [ ] Confirm the sign-in screen is visible.
```

```text
q validate --mode publish
git add qar.toml cases
git commit -m "Add release lab fixture"
git rev-parse HEAD
```

Keep the commit hash as `$base` when a case calls for an older revision. The baseline has two documents and three cases. Source checkboxes are sample input for exercising qar. No real demo application or account is needed.

## Start each run from a known state

Choose a new absolute run directory under `$lab` and assign it to `$run` in the shell. These commands create an empty open run and start its viewer in the foreground. In a separate terminal, use the same `q`, `$repo`, `$run`, and isolated identity for CLI calls.

```text
q local run create --repo-root "$repo" --out "$run"
q local open "$run" --no-browser --format json
```

Open the startup record's `url` manually. Open that URL again for window B. Use Ctrl+C in the helper terminal and the new startup URL when restarting. A named `local start` can create and open a run in one command. Its startup record supplies the path if you use default storage.

Use `q local run show "$run" --format json` to inspect saved state. Find results by `case_id` in `manifest.results`. Find Markdown by looking up the document hash in `sources`. Compare parsed JSON for result state and compare the actual blob files for exact bytes. In PowerShell, inspect `$LASTEXITCODE` immediately after a native command. In Linux, inspect `$?`.

For alternate writers, set `QAR_CONFIG_FILE` in a second candidate terminal to a new absolute file under `$lab` before calling `q config identity`. Start viewers with the intended profile and leave it set for that process. Use a path that does not exist when testing missing identity.

## Cleanup

Stop candidate helpers and close their windows. Preserve synthetic evidence needed for the tracking run before deleting the one lab directory you created. If a case uses a linked worktree, remove it from the candidate checkout with `git worktree remove` after restoring its clean state, or discard the entire lab after finishing. Keep the trusted run and its identity outside this cleanup.
