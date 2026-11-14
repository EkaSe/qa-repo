# Offline repository initialization

Use a temporary Git checkout; never modify this live repository to manufacture invalid config. Build qar first, then invoke its binary from the temporary checkout. See [CLI configuration](../../docs/cli.md#initialization-and-configuration). These checks need no service, remote, or permanent case-ID assignment.

- [ ] Initialize from a nested directory without rewriting existing cases <!-- test id=10 -->
  - [ ] Prepare a checklist with prose and CRLF source under the checkout's `cases/`
  - [ ] Run `qar init` from a nested directory
  - [ ] Verify root `qar.toml` is created and draft diagnostics/counts are shown
  - [ ] Verify original Markdown bytes and Git index/refs remain unchanged
  - [ ] Repeat initialization and verify existing config is preserved exactly

- [ ] Apply managed-directory precedence while keeping invalid config visible <!-- test id=11 -->
  - [ ] Configure a custom managed directory and run `qar validate` from a nested directory
  - [ ] Verify it reads configured files and that explicit `--managed-dir` takes precedence
  - [ ] Give config an unsupported version or unsafe path and verify an error rather than fallback
  - [ ] Verify `qar init` with a conflicting existing managed path does not overwrite config

- [ ] Distinguish local setup from publication readiness <!-- test id=12 -->
  - [ ] Initialize a checkout with unassigned cases and verify draft validation succeeds without adding IDs
  - [ ] Verify setup does not connect a service or establish an accepted catalog
  - [ ] Introduce invalid metadata in the temporary catalog and verify diagnostics while config remains in place
