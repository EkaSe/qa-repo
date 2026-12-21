# Initialize a checkout

Use a fresh [lab checkout](../setup.md) before the shared fixture is committed. Save an assigned case to `cases/a.md` using UTF-8 CRLF. Capture its hash, staged changes and branch name.

- [ ] Initialize from a nested directory without rewriting existing cases <!-- test id=10 -->
  - [ ] From `cases/`, run `q init --format json`. Expect exit 0, `initialization.created: true`, the checkout root and managed directory `cases`.
  - [ ] Confirm root `qar.toml` has version 1 and `managed_directory = "cases"`. The Markdown hash, branch and staged changes stay the same.
  - [ ] Add a TOML comment to the config. Repeat init and expect `created: false` and the exact same config bytes.

- [ ] Apply managed-directory precedence while keeping invalid config visible <!-- test id=11 -->
  - [ ] In another fresh checkout, run `q init --managed-dir "qa/check lists"`. Put an assigned case there and malformed metadata in `cases/a.md`. From the configured directory, `q validate --mode publish` succeeds.
  - [ ] `q validate --managed-dir cases --format json` reports malformed metadata. `q init --managed-dir cases --format json` returns exit 2 and `configuration_conflict`. Compare config bytes.
  - [ ] Change `version` to `99` in the disposable config. Repeat validation using the explicit managed path. Expect exit 2 and `unsupported_configuration_version`.

- [ ] Keep initialization artifacts available when draft validation fails <!-- test id=12 -->
  - [ ] In a fresh checkout, save `- [ ] Draft` in `cases/a.md` and run `q init --format json`. Expect success with one unassigned case and no run or ID created.
  - [ ] In a second fresh checkout, start with `- [ ] Broken <!-- test id= -->`. Init returns exit 1 and `malformed_metadata`. Check that `qar.toml` and the source remain available for correction. Fix the sample and repeat init successfully.
