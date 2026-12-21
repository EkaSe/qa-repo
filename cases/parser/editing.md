# Preserve Markdown when inserting IDs

Use one fresh initialized [lab checkout](../setup.md) per check. Save each sample as `cases/a.md`. Compare exact bytes with an independently prepared expected file outside the managed directory.

```markdown
# Notes

- [ ] Login <!-- test -->
  - [ ] Enter credentials
- [x] Logout
- [ ] Existing <!-- test id=9 -->
```

- [ ] Insert IDs without changing unrelated Markdown <!-- test id=24 -->
  - [ ] Run `q fix --format json`. Login gets `<!-- test id=10 -->` and Logout receives a new comment with ID 11. The prose, nested step, checked state and existing comment stay byte-identical.

- [ ] Preserve Markdown hard breaks and placeholder formatting <!-- test id=25 -->
  - [ ] Prepare three unassigned cases. End the first opening line with two spaces, the second with a literal backslash, and use `<!-- test   -->` on the third.
  - [ ] Run `q fix`. Expect both hard-break markers to stay at line end and the third comment to retain its three spaces before `-->`. Removing only the inserted text reconstructs the original file.

- [ ] Preserve Unicode, CRLF and absent final newline <!-- test id=26 -->
  - [ ] Save the sample with a heading `Café 日本語 🦀`, CRLF and no newline after Existing. Run `q fix` and verify the resulting bytes against a copy with only the two expected insertions.

## Reject invalid input

- [ ] Refuse attempts to bypass assignment with a supplied ID <!-- test id=27 -->
  - [ ] On the sample, run `q fix --id 105`. Expect exit 2 and an unknown-option diagnostic. Compare original bytes and run ordinary fix. Login and Logout get IDs 10 and 11, and Existing remains ID 9.

- [ ] Refuse editing while malformed metadata is present <!-- test id=28 -->
  - [ ] Replace Login's placeholder with `<!-- test id=bad -->` and leave Logout unassigned. Run `q fix`. Expect exit 2 with source diagnostics and no file changes.
  - [ ] Restore the placeholder and run fix. Allocation still starts at 10.
