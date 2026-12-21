# Read and navigate the annotated checklist

Open a fresh [shared fixture run](../setup.md#start-each-run-from-a-known-state). The sample has two files and a checked source item. Use your browser's Network and accessibility tools when helpful.

- [ ] Navigate the file tree and load only the active Markdown document. <!-- test id=94 -->
  - [ ] Open the workspace while recording requests. Expect a file list with `a.md` and the nested `b café.md`. Select each file and collapse/expand `notes`.
  - [ ] The active frame contains the selected document only. Selecting `b café.md` requests its document page and displays Sign-out without the Café heading. An inactive document's body is absent from the initial workspace response.

- [ ] Preserve readable Markdown context and align annotations with cases. <!-- test id=95 -->
  - [ ] In `a.md`, verify the heading, bold text, ordinary prose, nested steps and cleanup appear in order. There are two result rows, including one for the prechecked Assess the banner case, and each starts Not run.
  - [ ] Verify raw HTML displays as literal text, the relative link does not navigate away and the image shows alt text without fetching the image. Identity comments remain hidden.
  - [ ] Save a status on case 1. Verify the annotation aligns with Sign in after wrapping or scrolling.

- [ ] Keep column controls usable by pointer and keyboard. <!-- test id=96 -->
  - [ ] Verify IDs start hidden. Open Column options and enable Show IDs. Focus a separator and use arrow keys and Home/End. Drag a separator with the pointer. Expect visible width changes within usable bounds.
  - [ ] Switch files and back. IDs remain visible and widths persist in the workspace. Hover or focus saved metadata and check the matching annotation cells highlight.
  - [ ] At narrow viewport and enlarged text, reach file links, pass/fail, other statuses, comment and column options by Tab. Check visible focus, accessible control names and alignment. Record viewport, zoom, browser and a screenshot of any clipped or unreachable control.
