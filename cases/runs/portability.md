# Export and inspect a run

Use the [committed sample fixture](../setup.md#prepare-the-shared-fixture) and create the source candidate run outside the checkout. Use new paths under the lab for the outputs. Seed the source run with a comment and an outcome from a configured writer. The [archive contract](../../docs/cli.md#standalone-runs-and-export) defines the manifest and replacement rules.

## Transfer and offline inspection

- [ ] Export a closed run and open the copy without its original repository or identity. <!-- test id=81 -->
  - [ ] Save an attributed Passed result with a details file and close the candidate run. Run `q local run export "$run" --out "$lab/portable café"`.
  - [ ] Stop any viewers and leave the candidate checkout. Temporarily rename the disposable `repo` directory so its old path is unavailable. Use an absent identity file in a second terminal and run `q local open "$lab/portable café" --no-browser --format json`.
  - [ ] Match UUID, commit, closed timestamp, status, comment, revision, writer and execution source against the original. Compare the exported source blob bytes to the original run. Stop the helper and restore the checkout name.

- [ ] Open a static HTML snapshot with the helper stopped. <!-- test id=82 -->
  - [ ] Run `q local run view "$run" --out "$lab/run café.html"`. Stop the helper and open the file in the browser. Keep its `qar-view-UUID` sibling folder with it.
  - [ ] Switch files. Verify the prose, results, comment/provenance tooltip, counts and read-only state. Only the selected document page loads. No loopback requests are needed. Move the entry and companion together to another lab directory and verify both documents still open.
  - [ ] Run the same view command against the occupied filename. Expect exit 2 and unchanged original output. If testing an open run, change a result and export to a new filename. The original snapshot stays unchanged.

## Destination handling

- [ ] Confirm full replacement against the reviewed destination fingerprint. <!-- test id=83 -->
  - [ ] Export a run into `$lab/slot`. Export it there again and verify the manifest bytes are unchanged. Create two other runs B and C with different IDs. Try exporting B into the occupied slot in a terminal and decline replacement. Verify the original run remains in the slot.
  - [ ] Repeat without an interactive stdin. Expect `confirmation_required` and a fingerprint that can be supplied to `--confirm-replace`. Before using it, replace the slot with C using a fresh interactive confirmation. B's export with the old fingerprint must fail. Confirm the slot still contains C.
  - [ ] Review and confirm B against the now-current destination. Check that the slot equals B's logical bundle, with B's results and source hashes. The original source runs are still readable.

- [ ] Refuse an export destination that contains unrelated files. <!-- test id=84 -->
  - [ ] Create `$lab/occupied` with a file `keep.txt` containing recognizable text. Try to export there. Expect exit 2 and an error identifying the unsuitable destination. Check `keep.txt` and the source run for changes and confirm no run manifest was published there.
