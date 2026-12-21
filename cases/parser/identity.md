# Recognize and diagnose identity metadata

Save inputs to `cases/a.md` in a fresh [lab checkout](../setup.md). Use `q validate --format json` in draft mode and add `--mode publish` where indicated. Run negative variants separately so one malformed comment cannot hide the next example.

```markdown
- [ ] Assigned <!-- test id=104 -->
- [ ] Explicit placeholder <!-- test -->
- [ ] Implicit placeholder
```

- [ ] Distinguish assigned identity from new cases <!-- test id=29 -->
  - [ ] Draft reports three cases, two unassigned and no errors. Publish reports exactly two `missing_id` diagnostics on lines 2 and 3. Check all source bytes after both calls.

## Invalid identity

```markdown
- [ ] Broken <!-- test id= -->
- [ ] Correct <!-- test id=105 -->
```

- [ ] Count recognizable cases and locate malformed metadata <!-- test id=30 -->
  - [ ] Validate the example with LF, then with CRLF. Each exits 1 with two cases, one `malformed_metadata` on line 1 and no diagnostic for line 2.
  - [ ] Replace the empty value in separate trials with `0`, `01`, `-1`, `TC-104` and `new`. Expect the same diagnostic in both validation modes.

- [ ] Reject misplaced identity comments <!-- test id=31 -->
  - [ ] Move an otherwise valid identity comment onto a nested checkbox, then onto an indented continuation line in a separate trial. Each returns `misplaced_metadata` at the actual comment.

- [ ] Reject duplicate IDs and repeated metadata <!-- test id=32 -->
  - [ ] Give two cases ID 104. Expect `duplicate_id` on the later ID with the first ID as a related location.
  - [ ] Use one case with two identical test comments on its opening line. Expect `multiple_metadata`.

- [ ] Ignore metadata-looking text in examples <!-- test id=33 -->
  - [ ] Save the example below. Draft is valid with one unassigned case. Publish produces only `missing_id`. Compare the source before and after.

````markdown
- [ ] Explain `<!-- test id=104 -->`

```markdown
<!-- test id=bad -->
```
````
