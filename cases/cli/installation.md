# Packaged executable

Use the unpacked candidate for your native OS and architecture. Follow the [lab setup](../setup.md) for paths and evidence. Test outside the source checkout from a path containing spaces and Unicode. Use a profile with Rust, Cargo and Node absent from PATH when available.

- [ ] Run the unpacked executable with its embedded viewer assets. <!-- test id=56 -->
  - [ ] Run `q --help` and `q validate --help`. Both return exit 0 and print usage.
  - [ ] From the committed lab fixture, run `q validate --mode publish --format json`. It exits 0 with three assigned cases.
  - [ ] Open a fresh candidate run. Its loopback viewer displays the fixture prose and status controls. Record the executable hash and any prerequisite isolation you could not exercise.

- [ ] Diagnose absent Git when a command needs a commit. <!-- test id=57 -->
  - [ ] In a child shell, remove Git from PATH while keeping the absolute candidate path. Confirm Git cannot be resolved.
  - [ ] Run `q validate --format json` from the committed fixture. The working-file check still succeeds.
  - [ ] Run `q validate --revision HEAD --format json`. Expect exit 2, `git_not_found` and a null summary. Close the child shell.
