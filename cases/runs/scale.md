# Exercise a large catalog

Use a separate lab with the initialized config and the default branch setup from [the shared fixture](../setup.md#prepare-the-shared-fixture). Generate 5,000 assigned cases in 100 Markdown files with 50 cases each. Use unique sequential IDs, a heading per file, one prose paragraph and a nested step per case. Commit the generated inputs. Keep measurements and generated output in the lab. For a dense-file variant, put all 5,000 cases in one document. Use this same shape for any comparison.

- [ ] Keep large-catalog navigation and edits usable and scoped. <!-- test id=93 -->
  - [ ] Validate in publish mode, create a run and open two viewers. Check 5,000 cases and 100 documents in the bundle for the split variant. Navigate early, middle and late files. Check scroll and annotation alignment in the dense-file variant.
  - [ ] Record in B on a different file while A stays on its current document. Expect only the selected source to load during navigation and live updates to carry active-file results and aggregate counts. Compare both clients with the final saved state.
  - [ ] Record time to first usable page, file switches, write-to-visible latency, and obvious stalls or layout problems. Record workload, OS, browser and executable hash. Follow the [performance plan](../../docs/local-testing.md#performance-baseline) for repeat sampling and soak. Numerical release thresholds await a baseline.
