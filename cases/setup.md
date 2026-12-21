# Disposable release lab

Use a regular terminal on Windows or Linux with Git. Keep the candidate and trusted executables at different absolute paths. Record the candidate build or commit, its SHA-256, and OS. Keep the packaged candidate outside the source checkout. Close the lab terminals when done so their environment settings expire.

## Record using the trusted executable

From the real qar checkout, run `qar run create --name "qar release"` with the trusted executable and keep its UUID. Record outcomes against the tracking case ID. Candidate IDs such as 1, 2 and 3 refer to the disposable checkout. Include expected and actual behavior, candidate commands, and evidence references in result details. In PowerShell, use `& 'full path to executable'` to invoke a path containing spaces.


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
export QAR_CONFIG_FILE="$lab/human.toml"
cd "$repo"
git init -b main --template="$lab/template"
git config core.autocrlf false
git config user.name "Release Tester"
git config user.email "human@example.invalid"
```

## Prepare the shared fixture

From `$repo`, run `q init` and `q config identity --from-git`. Create the two fixture files with a UTF-8 editor. To test allocation, remove the ID on Assess the banner and use a placeholder `<!-- test -->` on Sign out. Run draft validation and `q fix`.

Save as `cases/a.md`.

```markdown
# Sign in to Café 🦀

Use the **demo account** in the local test environment.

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

From the disposable checkout, use `q run create --name Smoke --format json`. Save `result.id` as `$run`. To inspect the saved cases and results, run `q run cases "$run" --format json`. Use a new run for scenarios that need an untouched case.

For alternate writers, set `QAR_CONFIG_FILE` in a second terminal to an absolute path under the lab before calling `q config identity`. Use an absent path when checking missing identity. In PowerShell, inspect `$LASTEXITCODE` immediately after a native command. In Linux, inspect `$?`.


## Cleanup

Preserve synthetic evidence needed for the tracking run before deleting the one lab directory you created. If a case uses a linked worktree, remove it from the candidate checkout with `git worktree remove` after restoring its clean state, or discard the entire lab after finishing. Keep the trusted run and its identity outside this cleanup.
