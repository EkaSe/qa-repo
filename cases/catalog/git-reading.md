# Local committed catalog reads

Use a temporary local Git repository with a `cases/` directory. Git must be on PATH. Do not edit this live catalog to create invalid examples. See the [catalog instructions](../README.md) and [Git reader limits](../../docs/architecture.md#immutable-git-reads).

- [ ] Read committed content while working files contain different text <!-- test id=1 -->
  - [ ] Commit a Markdown case with a numeric identity and record the commit ID
  - [ ] Change and stage the file, then change it again without staging
  - [ ] Run `qar validate --repo-root <temporary-repository> --revision HEAD --format json`
  - [ ] Verify the report identifies the recorded commit and validates committed content
  - [ ] Verify staged changes, unstaged changes, and branch HEAD remain unchanged

- [ ] Read an older revision after a document is moved <!-- test id=2 -->
  - [ ] Commit a case, then rename its document and commit again
  - [ ] Call `qar::read_git_catalog` for each commit
  - [ ] Verify each catalog contains that commit's path and source, preserving the same numeric case identity

- [ ] Reject unsupported managed entries without loading a partial catalog <!-- test id=3 -->
  - [ ] In a temporary repository, commit a symlink or submodule inside the managed directory
  - [ ] Run validation with `--revision HEAD --format json`
  - [ ] Verify exit code 2 and `unsupported_git_entry`, including when the entry does not have a Markdown extension
