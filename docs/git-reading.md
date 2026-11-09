# Local Git catalog reads

The installed Git CLI is the approved first backend. No Rust Git dependency is added. Git is required only for Git-backed operations; working-file validation still works without it.

```powershell
cargo run --locked -- validate --revision HEAD
cargo run --locked -- validate --revision main --mode publish --format json
```

The library API is `read_git_catalog(repository, managed_directory, revision)`. It returns `GitCatalog { commit_id, catalog }`. Semantic problems remain ordinary catalog diagnostics; repository/process/object failures return `GitReadError`. The caller applies `catalog.validate(ValidationMode::Publish)` when ID completeness is required. Neither the API nor CLI accepts a catalog into server state or enforces reservation/history policy.

## Reading sequence

1. Validate the managed relative path and revision argument.
2. Verify the local repository and reject configured partial/promisor clones.
3. Resolve the revision once to a full commit ID using `rev-parse --verify` and commit peeling. Branches, tags, and commit expressions are supported; option-like revisions are rejected.
4. Walk managed path components through `ls-tree --full-tree -z`, then recursively enumerate only that managed tree. Subsequent reads use object IDs, never the moving branch name.
5. Read lowercase `.md` regular blobs with `cat-file blob`, then reuse source-independent catalog parsing and validation.

Git is invoked directly with argument arrays, without a shell. NUL-delimited tree records preserve spaces, tabs, and newlines in filenames. Tree paths are repository-relative even when the supplied repository location is a subdirectory. Bare repositories are supported. Git replacement objects are disabled, and common environment overrides for repository/object locations are removed from child processes. Git configuration is otherwise trusted local configuration.

No checkout, index mutation, ref update, fetch, push, or source file write is performed. Uncommitted and staged content is ignored. Blob bytes are preserved without checkout filters or line-ending conversion; diagnostic offsets refer to those committed bytes. The working-file loader and Git loader can therefore report different offsets for visually identical LF/CRLF content.

## Scope and limits

- The managed path must exist as a tree in the commit. Missing paths are load failures, not empty catalogs. An existing tree containing no Markdown is valid.
- Symlinks and submodules anywhere inside the managed tree are rejected, including non-Markdown entries. Managed path ancestors must also be trees. Unrelated repository content is not case-validated.
- Both regular and executable blobs are supported. Markdown source and all names within the managed tree must be UTF-8. Backslash, colon, and ambiguous path components are rejected so Git names cannot become different native path structures on Windows. This is not a complete cross-platform filename policy.
- `--revision` currently requires full-directory validation and cannot be combined with `--file`. Existing working-file selection remains available; Git subset support can reuse the same identity-context rules later.
- Git must be on PATH. Missing Git reports `git_not_found`; other stable codes distinguish process I/O, repository, revision, managed path, unsupported entries, UTF-8, unexpected output, partial clones, and failed commands. CLI operational errors exit 2, semantic diagnostics exit 1, and valid catalogs exit 0.
- JSON schema 2 gains additive Git provenance: `validation_context.source` is `git_commit`, with `validation_context.commit_id`. Working-file report shape stays unchanged. Human output includes the resolved commit. Load failures may occur before provenance can be returned.
- One process is used per tree listing and Markdown blob. Batching, caching, resource limits, subprocess timeouts, and cancellation are deferred. This is a small trusted-local reader, not a hardened service for arbitrary repositories.
- Complete local repositories are required. Partial/promisor clones are rejected before object reads because older Git versions can fetch missing objects implicitly. Ordinary shallow repositories can read locally available commits; unavailable revisions fail. Concurrent pruning can make an object read fail, but never returns a partial catalog.

Tests use temporary repositories and local-only commands. They verify committed bytes, dirty index/worktree preservation, exact old revisions after renames, tags, nested and Unicode paths, bare repositories, rejected links/submodules, invalid UTF-8, semantic diagnostics, CLI provenance/errors, and missing Git. Git integration tests require Git to be installed; Windows/Linux CI runs them.

Reference commands: [rev-parse](https://git-scm.com/docs/git-rev-parse), [ls-tree](https://git-scm.com/docs/git-ls-tree), and [cat-file](https://git-scm.com/docs/git-cat-file).
