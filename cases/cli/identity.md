# Configure a local writer

Use the synthetic Git user and absolute `QAR_CONFIG_FILE` from the [lab setup](../setup.md). For missing/invalid identity checks, first create a fresh candidate run.

- [ ] Copy Git identity once and preserve explicit qar settings. <!-- test id=54 -->
  - [ ] In the candidate checkout with an absent identity file, run `q config identity --from-git --format json`. Read back with `q config identity --format json`. Expect Release Tester, human@example.invalid and kind human.
  - [ ] Run `q config identity --name "QA Agent" --email "agent@example.invalid" --kind agent`. Repeat `--from-git` and verify the explicit values survive. Inspect the lab user file and verify root `qar.toml` is unchanged.

- [ ] Reject result writes when identity is missing or invalid. <!-- test id=55 -->
  - [ ] In a second terminal point `QAR_CONFIG_FILE` to an absent absolute path. Try `q local result record "$run" 1 --status passed --execution-source manual`. Expect exit 2 and instructions to configure identity. Open the run from that terminal and try Pass in the browser. The save is rejected with a setup instruction and no saved result.
  - [ ] Make that identity file malformed TOML. Both `q config identity --from-git` and the CLI result command fail. Verify the file's bytes are unchanged and `local run show` still succeeds with an empty result list. Restore the normal candidate identity for further writes.
