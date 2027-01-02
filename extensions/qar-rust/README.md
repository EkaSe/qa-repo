# qar rust

Use **Open Automated Test** in the [qar extension](https://github.com/EkaSe/qa-repo) to jump from a checklist case to a Rust test in the same Git checkout.

For example, annotate a test function with `#[qar_test::qar_test(97)]` to link it to case 97.

Save the Rust source before navigating. qar rust finds the fully qualified annotation in tracked and unignored Rust files. It works before the test has run and requires Git. Discovery reads source without building or running the test suite.
