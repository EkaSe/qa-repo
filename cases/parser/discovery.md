# Discover Markdown cases and steps

Save each supplied example as the only Markdown file in the [lab catalog](../setup.md). Use `q validate --format json` for counts, then `q fix` and `q run create` where a check needs a run. Inspect membership with `q run cases "$run" --format json`.

## Checkbox hierarchy

```markdown
# Authentication

- [ ] Login
  - [ ] Enter credentials
  - [x] Submit
- [X] Logout
```

- [ ] Discover cases and their immediate checkbox steps <!-- test id=19 -->
  - [ ] Validate Authentication. Expect two cases. After allocation, create a run and confirm its members are Login and Logout. Both step lines remain unchanged in the Markdown.

- [ ] Treat checked and unchecked boxes equally for discovery <!-- test id=20 -->
  - [ ] Validate separate versions of a one-case document using `[ ]`, `[x]` and `[X]` on the opening line. Each counts as one case and requires one ID in publish mode.
  - [ ] Give the checked version an ID and create a run. Its result is null and the progress counts one Not Run case.

```markdown
- Feature group
  - [ ] Login
    - Instructions
      - [ ] Enter credentials
        - [ ] Confirm input
    - [ ] Submit
- [ ] Logout
```

- [ ] Keep steps under their checkbox ancestor through ordinary list wrappers <!-- test id=21 -->
  - [ ] Validate the Feature group input and create a run after allocation. Expect two members. The ordinary lists and deeper steps retain their nesting in the Markdown and do not add members.

## Prose and examples

````markdown
Inline `- [ ] example` is documentation.

```markdown
- [ ] Fenced example
```

    - [ ] Indented code example

<!--
- [ ] Comment example
-->

- Ordinary note
- [ ] Actual case
````

- [ ] Ignore checkbox-looking text in code and HTML comments <!-- test id=22 -->
  - [ ] Validate and fix the example. Expect one case and one assignment on Actual case. Compare the examples byte for byte.

- [ ] Accept an empty document or plain documentation <!-- test id=23 -->
  - [ ] Validate an empty file in publish mode. Repeat with a heading, prose and a plain bullet list. Both reports show one file, zero cases and zero diagnostics.
