# Follow live results in two viewers

Use a fresh [shared fixture run](../setup.md#start-each-run-from-a-known-state) per check. Open the same helper URL in windows A and B. Use a third terminal for CLI writes. Start with both windows showing `a.md` unless stated otherwise. Allow manifest polling and synchronization before checking a result. Use the Network panel for request scope. The [viewer contract](../../docs/cli.md#interactive-viewer) describes update payloads.

## Concurrent execution

- [ ] Observe a CLI result in both viewers without pressing Refresh. <!-- test id=74 -->
  - [ ] Run `q local result record "$run" 1 --status passed --execution-source automation`. Both viewers update case 1 and report one passed and two Not run. No new Markdown page request occurs.

- [ ] Update overall counts from a write to an inactive document. <!-- test id=75 -->
  - [ ] Keep A on `a.md`. In B, select `b café.md` and fail case 3. A reports one failed and two Not run. A's update response carries the counts and active-document results only. It has no case 3 details or Markdown body. Opening `b café.md` in A shows its saved failure.

- [ ] Review a conflicting comment draft before replacing the current result. <!-- test id=76 -->
  - [ ] Pass case 1 in A and type a comment without leaving its field. In the CLI terminal prepare `$lab/cli-details.json` with `{"comment":"From the CLI"}`. Have a second tester or a delayed command run `q local result overwrite "$run" 1 --expected-revision 1 --status failed --execution-source automation --details-file "$lab/cli-details.json"`. Keep A's draft in focus until it observes the update.
  - [ ] A retains its exact draft, exposes Review and still updates clean rows. B shows the saved revision 2 outcome. In A, Review shows the latest stored JSON. Choose Replace with my draft. Expect revision 3 with Failed, A's comment, and automation as execution source.
  - [ ] Repeat the conflict on a fresh run and choose Use latest. The saved record stays at revision 2 and A displays its comment and status.

## Reconnect and close

- [ ] Resynchronize after a dropped connection without reloading Markdown. <!-- test id=77 -->
  - [ ] In A use browser network simulation to disconnect and confirm the viewer reports reconnecting or the WebSocket closes. Choose a browser tool that actually interrupts the connection. Keep B attached.
  - [ ] Write case 1 and case 3 through the CLI and confirm B updates. Restore A's network access. Verify A resynchronizes its current file and full counts without manual reload. Observe `/updates` for A's document index and no repeated result POSTs.

- [ ] Close through the CLI while two viewers are open. <!-- test id=78 -->
  - [ ] Record a result on case 1. Type a draft on untouched case 2 in A and leave the status unset. Run `q local run close "$run"`.
  - [ ] Both viewers show Closed and disable result input. Case 1 and A's unsaved text remain visible. Attempt a CLI write on case 2 and verify rejection with the same closed manifest.

- [ ] Stop the foreground helper with viewers connected. <!-- test id=79 -->
  - [ ] Save one result, leave both viewers attached and press Ctrl+C in the helper terminal. Confirm the process returns to its prompt and the previous address stops serving.
  - [ ] Open the same directory again. Visit the new startup URL. Confirm the original saved result and open state.
