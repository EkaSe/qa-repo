# qar-test

Link ordinary Rust tests to QAR case IDs and write those IDs into a nextest JUnit report. This package works independently of the QAR CLI. It contains a test annotation and a report annotation command.

```rust
#[qar_test::qar_test(97)]
fn archive_export_is_deterministic() {
    // Test body
}
```

Use the attribute in place of `#[test]` on a regular synchronous test function. The harness sees an ordinary test named `qar_case_97_archive_export_is_deterministic`. Filters that require an exact Rust test name should use the generated name.

Add the crate as a development dependency. From this checkout, build the executable with `cargo build -p qar-test --bin qar-junit-annotate`. For another checkout, use a local path dependency or install the tool with `cargo install --path /path/to/qa-repo/crates/qar-test`.

Enable the JUnit output in your nextest profile, then run `qar-junit-annotate INPUT.xml OUTPUT.xml`. Use a new output path. The command inserts `qar.case_id` properties for explicitly annotated tests that occur in the report. It rejects conflicting or duplicate IDs and preserves test names and outcomes.
