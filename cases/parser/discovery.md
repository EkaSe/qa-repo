# Checklist discovery

## Scope and preparation

These checks exercise the current `parse_checklist(&str)` library API. They do not test ID parsing, title extraction, filesystem discovery, or publication. Follow the [catalog instructions](../README.md) for running or extending Rust integration tests.

Use each fenced block below as a separate input document. Expected item counts refer to that block alone, not this entire test document. Indexes start at zero.

## Cases and checkbox state

Input:

```markdown
# Authentication

- [ ] Login
  - [ ] Enter credentials
  - [x] Submit
- [X] Logout
```

- [ ] Discover cases and their immediate checkbox steps <!-- test id=19 -->
  - [ ] Parse the Authentication input above.
  - [ ] Verify that four items are returned in source order.
  - [ ] Verify parent values are `None`, `Some(0)`, `Some(0)`, and `None`.

  Expected: Login and Logout are cases; Enter credentials and Submit belong to Login. Checked state does not exclude items or create execution results.

- [ ] Treat checked and unchecked boxes equally for discovery <!-- test id=20 -->
  - [ ] Parse `- [ ] Login`, `- [x] Login`, and `- [X] Login` separately.
  - [ ] Verify that each input yields one item with no parent.

  Expected: all three inputs identify a case. The API does not expose an execution status.

## Ordinary lists and deeper nesting

Input:

```markdown
- Feature group
  - [ ] Login
    - Instructions
      - [ ] Enter credentials
        - [ ] Confirm input
    - [ ] Submit
- [ ] Logout
```

- [ ] Find the nearest checkbox ancestor through ordinary list wrappers <!-- test id=21 -->
  - [ ] Parse the Feature group input above.
  - [ ] Verify five checkbox items are returned; ordinary list items are not returned.
  - [ ] Verify parent values are `None`, `Some(0)`, `Some(1)`, `Some(0)`, and `None`.

  Expected: deeper relationships are retained. This verifies extraction structure, not a finalized model for executing nested steps.

## Examples and unrelated content

Input:

````markdown
# Notes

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
  - [ ] Parse the Notes input above.
  - [ ] Verify exactly one item is returned, for Actual case.

  Expected: examples, ordinary notes, and headings do not become cases.

<!-- Maintainer note: this comment is documentation, not case identity metadata. -->

- [ ] Return no cases for an empty document or plain documentation <!-- test id=23 -->
  - [ ] Parse an empty string.
  - [ ] Parse a heading followed by prose and an ordinary bullet list without checkboxes.
  - [ ] Verify both results are empty vectors.

  Expected: absence of cases is not a parsing failure.
