const assert = require("node:assert/strict");
const { execFile, spawn } = require("node:child_process");
const { once } = require("node:events");
const fs = require("node:fs/promises");
const net = require("node:net");
const path = require("node:path");
const { setTimeout: delay } = require("node:timers/promises");
const { promisify } = require("node:util");
const { pathToFileURL } = require("node:url");
const { chromium } = require("playwright-core");
const { prepareExtension, checkPreflight } = require("./preflight");

const execute = promisify(execFile);
const repository = path.resolve(__dirname, "../..");
const fixture = "JUnit refresh fixture";
const mappedCase = "Check successful sign-in";
const otherCase = "Keep the unmapped case outstanding";

async function localPort() {
    const socket = net.createServer();
    socket.listen(0, "127.0.0.1");
    await once(socket, "listening");
    const port = socket.address().port;
    await promisify(socket.close.bind(socket))();
    return port;
}

async function connect(port, code) {
    const address = `http://127.0.0.1:${port}`;
    const deadline = Date.now() + 30_000;
    while (Date.now() < deadline && code.exitCode === null) {
        const reply = await fetch(`${address}/json/version`, { signal: AbortSignal.timeout(1000) }).catch(() => undefined);
        if (reply?.ok) return chromium.connectOverCDP(address);
        await delay(150);
    }
    throw new Error("The isolated VS Code DevTools endpoint did not become ready.");
}

async function pick(page, key, search, item) {
    await page.keyboard.press(key);
    const input = page.locator(".quick-input-widget input");
    await input.fill(search);
    await page.getByRole("option", { name: item }).click();
}

async function goLine(page, line, column = 3) {
    await page.keyboard.press("Control+g");
    await page.locator(".quick-input-widget input").fill(`:${line}:${column}`);
    await page.keyboard.press("Enter");
    await page.locator(".quick-input-widget").waitFor({ state: "hidden" });
}

async function focusQar(page, collapseExplorer = false) {
    await pick(page, "F1", ">Testing: Focus on qar View", /Focus on qar View/i);
    const sidebar = page.locator(".part.sidebar");
    if (collapseExplorer) {
        const explorer = sidebar.locator(".pane-header").filter({ hasText: /^Test Explorer$/i });
        if (await explorer.getAttribute("aria-expanded") === "true") await explorer.click();
    }
    const view = sidebar.locator(".pane-header").filter({
        has: page.locator(".title").getByText("qar", { exact: true }),
    });
    if (await view.getAttribute("aria-expanded") === "false") await view.click();
}

async function focusCaseDetails(page) {
    await pick(page, "F1", ">Testing: Focus on qar case View", /Focus on qar case View/i);
    const sidebar = page.locator(".part.sidebar");
    const pane = sidebar.locator(".pane-header").filter({ hasText: /^qar case$/i });
    if (await pane.getAttribute("aria-expanded") === "false") await pane.click();
    await pane.getByText("qar case", { exact: true }).hover();
    // VS Code can initially allocate the details pane only its minimum height.
    // Give both trees room to render the rows under test.
    const header = await pane.boundingBox();
    const bounds = await sidebar.boundingBox();
    const midpoint = bounds.y + bounds.height / 2;
    if (header.y > midpoint) {
        const sash = await sidebar.locator(".monaco-sash.horizontal").evaluateAll((elements, y) => elements
            .map((element) => element.getBoundingClientRect())
            .filter(({ width, height }) => width && height)
            .map(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))
            .sort((a, b) => Math.abs(a.y - y) - Math.abs(b.y - y))[0], header.y);
        assert.ok(sash && Math.abs(sash.y - header.y) < 10, "expected a resize handle above the case view");
        await page.mouse.move(sash.x, sash.y);
        await page.mouse.down();
        await page.mouse.move(sash.x, midpoint, { steps: 8 });
        await page.mouse.up();
    }
}

async function filter(page, label) {
    await pick(page, "F1", ">qar: Filter Cases", /qar: Filter Cases/);
    await page.getByRole("option", { name: label, exact: true }).click();
}

async function expectGutterIcon(page, checkbox, icon) {
    await page.waitForFunction(({ checkbox, icon }) => {
        const rows = [...document.querySelectorAll(".monaco-editor .view-line")];
        const row = rows.find((element) =>
            element.textContent.replace(/\s/g, " ").includes(checkbox) && element.getBoundingClientRect().width);
        if (!row) return false;
        const { top, bottom } = row.getBoundingClientRect();
        return [...row.closest(".monaco-editor").querySelectorAll(
            `.glyph-margin-widgets .codicon-${icon}, .margin-view-overlays .codicon-${icon}`,
        )]
            .some((glyph) => {
                const bounds = glyph.getBoundingClientRect();
                const middle = bounds.top + bounds.height / 2;
                return bounds.height > 0 && middle >= top && middle < bottom;
            });
    }, { checkbox, icon }, { timeout: 15_000 });
}

async function check(page, cli, runId, report, source, commit, archive) {
    await page.locator(".monaco-workbench").waitFor();
    await pick(page, process.platform === "darwin" ? "Meta+p" : "Control+p", "checklist.md", /checklist.md/);
    await page.locator(".activitybar [aria-label^='Testing']").first().click();
    await focusQar(page);
    const sidebar = page.locator(".part.sidebar");
    await page.getByText("Select a run", { exact: true }).click();
    await page.getByRole("option", { name: new RegExp(fixture) }).click();
    await focusQar(page, true);
    await focusCaseDetails(page);
    await sidebar.getByText("0/2 executed", { exact: true }).waitFor();
    await sidebar.getByText("Automation 0 · Manual 0 · Agent 0", { exact: true }).waitFor();
    await expectGutterIcon(page, mappedCase, "testing-run-icon");
    await expectGutterIcon(page, otherCase, "testing-run-icon");

    const result = await cli("result", "import-junit", runId, "--report", report);
    assert.equal(result.recorded, 1);
    assert.equal(result.ignored_unmapped, 1);
    assert.deepEqual(result.outcomes, { 17: "failed" });

    await Promise.all([
        sidebar.getByText("1/2 executed", { exact: true }).waitFor({ timeout: 15_000 }),
        sidebar.getByText("Automation 1 · Manual 0 · Agent 0", { exact: true }).waitFor({ timeout: 15_000 }),
        expectGutterIcon(page, mappedCase, "testing-failed-icon"),
    ]);
    await expectGutterIcon(page, otherCase, "testing-run-icon");

    const beforeClear = await cli("run", "cases", runId, "--id", "17");
    await pick(page, "F1", ">Test: Clear All Results", /Test: Clear All Results/);
    await expectGutterIcon(page, mappedCase, "testing-run-icon");
    await pick(page, "F1", ">qar: Refresh Run", /qar: Refresh Run/);
    await expectGutterIcon(page, mappedCase, "testing-failed-icon");
    assert.deepEqual(await cli("run", "cases", runId, "--id", "17"), beforeClear);

    const quickInput = page.locator(".quick-input-widget");
    await sidebar.getByText("Edit Comment…", { exact: true }).click();
    await quickInput.getByText("Comment · Case 17 · Failed · Revision 1", { exact: true }).waitFor();
    await page.keyboard.press("Escape");
    await quickInput.waitFor({ state: "hidden" });
    await sidebar.getByText("Change Status…", { exact: true }).click();
    await quickInput.getByText("Case 17 · Failed · Revision 1", { exact: true }).waitFor();
    await page.keyboard.press("Escape");
    await quickInput.waitFor({ state: "hidden" });

    await sidebar.getByText("Exclude from Run", { exact: true }).click();
    await sidebar.getByText("0/1 executed", { exact: true }).waitFor();
    const excluded = await cli("run", "cases", runId, "--id", "17");
    assert.equal(excluded.cases[0].included, false);
    assert.equal(excluded.cases[0].result.status, "failed");
    await sidebar.getByText("Include in Run", { exact: true }).click();
    await sidebar.getByText("1/2 executed", { exact: true }).waitFor();
    const restored = await cli("run", "cases", runId, "--id", "17");
    assert.deepEqual(restored.cases[0].result, excluded.cases[0].result);
    console.log("Verified external JUnit refresh and UI exclusion/restoration.");

    await goLine(page, 2);
    await sidebar.getByText("Record Status…", { exact: true }).click();
    await quickInput.getByRole("option", { name: "Passed", exact: true }).waitFor();
    await page.keyboard.press("Escape");
    await quickInput.waitFor({ state: "hidden" });
    await pick(page, "F1", ">qar: Record Result", /qar: Record Result/);
    await page.getByRole("option", { name: "Passed", exact: true }).waitFor();
    const original = await fs.readFile(source, "utf8");
    await fs.writeFile(source, original.replace(otherCase, `${otherCase} changed`));
    await page.locator(".monaco-editor .view-line").filter({ hasText: `${otherCase} changed` }).waitFor();
    await page.getByRole("option", { name: "Passed", exact: true }).click();
    await page.getByText("The selected case, run or catalog changed. The result was not saved. Review it and try again.", { exact: true }).waitFor();
    assert.equal((await cli("run", "cases", runId, "--id", "18")).cases[0].result, null);
    await fs.writeFile(source, original);
    await page.waitForFunction(() => ![...document.querySelectorAll(".monaco-editor .view-line")]
        .some((row) => row.textContent.includes("outstanding changed")));

    await fs.appendFile(source, "- [ ] Added during execution\n- [ ] Other draft\n");
    await page.locator(".monaco-editor .view-line").filter({ hasText: "Added during execution" }).waitFor();
    await page.waitForFunction(() => document.querySelectorAll(".monaco-editor .squiggly-error").length === 2);
    await goLine(page, 3);
    await page.keyboard.press(process.platform === "darwin" ? "Meta+k" : "Control+k");
    await page.keyboard.press(process.platform === "darwin" ? "Meta+i" : "Control+i");
    const hoverActions = page.locator(".monaco-hover").getByRole("link", { name: "Case actions…", exact: true });
    await hoverActions.first().waitFor();
    assert.equal(await hoverActions.count(), 1, "a missing-ID row must offer only one QAR hover action");
    await page.keyboard.press("Escape");
    await pick(page, "F1", ">Quick Fix...", /^Quick Fix\.\.\./);
    await page.locator(".action-widget .monaco-list-row").filter({ hasText: "Assign ID to this case" }).click();
    await page.waitForFunction(() => [...document.querySelectorAll(".monaco-editor .view-line")]
        .some((row) => row.textContent.replace(/\s/g, " ").includes(
            "Added during execution <!-- test id=19 -->",
        )));
    assert.match(await fs.readFile(source, "utf8"), /Added during execution <!-- test id=19 -->/);
    assert.match(await fs.readFile(source, "utf8"), /- \[ \] Other draft\n/);
    await goLine(page, 3, 35);
    await pick(page, "F1", ">Quick Fix...", /^Quick Fix\.\.\./);
    await page.locator(".action-widget .monaco-list-row").filter({ hasText: "Include in Run" }).click();
    await sidebar.getByText("1/3 executed", { exact: true }).waitFor();
    const members = await cli("run", "cases", runId);
    assert.equal(members.cases.length, 3);
    assert.equal(members.cases.find((row) => row.label === "Added during execution").included, true);
    assert.equal(await page.locator(".codelens-decoration").getByText("Include in Run", { exact: true }).count(), 0);
    await cli("fix");
    await page.waitForFunction(() => document.querySelectorAll(".monaco-editor .squiggly-error").length === 0);

    await goLine(page, 2, 10);
    await page.locator(".codelens-decoration").first().waitFor();
    await page.evaluate(() => {
        window.qarEditorSamples = [];
        window.qarEditorTimer = setInterval(() => {
            const row = [...document.querySelectorAll(".monaco-editor .view-line")]
                .find((row) => row.textContent.replace(/\s/g, " ").includes("test id=18"));
            window.qarEditorSamples.push({
                lenses: document.querySelectorAll(".monaco-editor .codelens-decoration").length,
                gutters: document.querySelectorAll(".monaco-editor .codicon-testing-run-icon").length,
                top: row?.getBoundingClientRect().top,
            });
        }, 16);
    });
    await page.keyboard.type(" typing ", { delay: 50 });
    await page.waitForTimeout(800);
    const samples = await page.evaluate(() => {
        clearInterval(window.qarEditorTimer);
        return window.qarEditorSamples;
    });
    assert.ok(samples.length > 10);
    assert.ok(samples.every((sample) => sample.lenses > 0), "CodeLens must stay visible while editing instructions");
    assert.ok(samples.every((sample) => sample.gutters > 0), "native gutter indicators must stay visible while editing");
    const tops = samples.map((sample) => sample.top);
    assert.ok(tops.every(Number.isFinite), "the measured case row must remain rendered");
    const changes = samples.filter((sample, index) => !index ||
        JSON.stringify(sample) !== JSON.stringify(samples[index - 1]));
    assert.ok(Math.max(...tops) - Math.min(...tops) <= 1,
        `CodeLens must not shift the instruction row while typing: ${JSON.stringify(changes)}`);
    await pick(page, "F1", ">File: Revert File", /File: Revert File/);

    await filter(page, "Automated results");
    const listing = sidebar.locator("[role='treeitem'][aria-level='2']");
    await listing.getByText(`#17 · ${mappedCase}`, { exact: true }).waitFor();
    await filter(page, "Not included in run");
    await listing.getByText("#20 · Other draft", { exact: true }).waitFor();
    await filter(page, "Manual results");
    await cli("result", "record", runId, "18", "--status", "passed", "--execution-source", "manual");
    await listing.getByText(`#18 · ${otherCase}`, { exact: true }).waitFor();

    await fs.appendFile(source, "- [ ] Copied case <!-- test id=19 -->\n");
    await page.locator(".monaco-editor .view-line").filter({ hasText: "Copied case" }).waitFor();
    await page.waitForFunction(() => document.querySelectorAll(".monaco-editor .squiggly-error").length > 0);
    await goLine(page, 5, 28);
    await pick(page, "F1", ">Quick Fix...", /^Quick Fix\.\.\./);
    await page.locator(".action-widget .monaco-list-row").filter({ hasText: "Assign a new ID to this copy" }).click();
    await page.waitForFunction(() => [...document.querySelectorAll(".monaco-editor .view-line")]
        .some((row) => row.textContent.replace(/\s/g, " ").includes("Copied case <!-- test id=21 -->")));
    const saved = await fs.readFile(source, "utf8");
    assert.match(saved, /Added during execution <!-- test id=19 -->/);
    assert.match(saved, /Copied case <!-- test id=21 -->/);
    assert.equal((await cli("run", "cases", runId, "--id", "19")).cases[0].included, true);

    await pick(page, "F1", ">qar: Close Run", /qar: Close Run/);
    const dialog = page.locator(".monaco-dialog-box[role='dialog']");
    await dialog.getByText(/This run has no bound Git commit/).waitFor();
    const warning = await dialog.innerText();
    assert.match(warning, /uncommitted changes/);
    assert.match(warning, /runs\.db/);
    assert.doesNotMatch(warning, /excluded case\(s\)/);
    await page.keyboard.press("Escape");
    assert.equal((await cli("run", "list")).runs[0].state, "open");

    const hash = await commit();
    await pick(page, "F1", ">qar: Close and Export", /qar: Close and Export/);
    await dialog.getByRole("button", { name: "Bind Commit and Close", exact: true }).click();
    await saveArchive(page, archive, "qar-run-JUnit refresh fixture.json");
    const archiveText = await readExport(archive);
    const exported = JSON.parse(archiveText);
    assert.equal(exported.format_version, 3);
    assert.equal(exported.run.state, "closed");
    assert.equal(exported.run.commit_id, hash);
    assert.equal(exported.run.binding_revision, "1");
    assert.equal(exported.cases.length, 3);

    await pick(page, "F1", ">qar: Export JSON", /qar: Export JSON/);
    await saveArchive(page, `${archive}.copy.json`);
    assert.equal(archiveText, await readExport(`${archive}.copy.json`));
    await pick(page, "F1", ">qar: Export JSON", /qar: Export JSON/);
    await page.locator(".quick-input-widget").getByText("Export closed qar run", { exact: true }).waitFor();
    await page.keyboard.press("Escape");
    await page.locator(".quick-input-widget").waitFor({ state: "hidden" });
    assert.equal((await cli("run", "list")).runs[0].state, "closed");
}

async function readExport(file) {
    for (let attempt = 0; attempt < 100; attempt++) {
        try { return await fs.readFile(file, "utf8"); }
        catch (error) { if (error.code !== "ENOENT") throw error; }
        await delay(100);
    }
    throw new Error(`The UI did not export ${file}`);
}

async function saveArchive(page, destination, suggestedFilename) {
    await page.locator(".quick-input-widget").getByText("Export closed qar run", { exact: true }).waitFor();
    const input = page.locator(".quick-input-widget input");
    await input.waitFor();
    if (suggestedFilename) assert.equal(path.basename(await input.inputValue()), suggestedFilename);
    if (destination !== undefined) {
        await input.fill(destination);
        // The simple file picker resolves a typed path asynchronously before acceptance.
        await page.waitForTimeout(300);
    }
    await page.locator(".quick-input-widget").getByRole("button", { name: "OK", exact: true }).click();
    await page.locator(".quick-input-widget").waitFor({ state: "hidden" });
}

async function checkEmptyRepository(page, cli, checkout) {
    await page.locator(".monaco-workbench").waitFor();
    await pick(page, "Control+p", "README.md", /README.md/);
    await page.locator(".monaco-editor .view-line").filter({ hasText: "Unmanaged case" }).waitFor();
    await page.locator(".activitybar [aria-label^='Testing']").first().click();
    await focusQar(page);
    await page.getByText("Select a run", { exact: true }).click();
    await page.getByText("No qar runs yet. Use qar: Start Run.", { exact: true }).waitFor();
    assert.deepEqual((await cli("run", "list")).runs, []);
    for (const relative of ["qar.toml", ".qar/runs.db", "cases"]) {
        await assert.rejects(fs.stat(path.join(checkout, relative)), { code: "ENOENT" });
    }
    assert.equal(await page.locator(".monaco-editor .codelens-decoration").count(), 0);

    await cli("init");
    await pick(page, "Control+Shift+p", ">qar: Start Run", /qar: Start Run/);
    await page.locator(".quick-input-widget").getByText("Start qar Run", { exact: true }).waitFor();
    await page.locator(".quick-input-widget input").fill("Empty catalog");
    await page.keyboard.press("Enter");
    const sidebar = page.locator(".part.sidebar");
    await sidebar.getByText("0/0 executed", { exact: true }).waitFor();
    assert.equal(await page.locator(".monaco-editor .codelens-decoration").count(), 0);
    assert.equal(await page.locator(".monaco-editor .codicon-testing-run-icon").count(), 0);
    const runs = (await cli("run", "list")).runs;
    assert.equal(runs.length, 1);
    assert.equal(runs[0].case_count, 0);
    assert.deepEqual((await cli("run", "cases", runs[0].id)).cases, []);
    assert.equal((await fs.readFile(path.join(checkout, "README.md"), "utf8")),
        "# Ordinary repository\n\n- [ ] Unmanaged case <!-- test id=17 -->\n");
    console.log("Verified an unconfigured repository stays untouched and an empty catalog ignores outside Markdown.");
}

async function checkCatalogBrowsing(page, scratch, cli, runId) {
    const sidebar = page.locator(".part.sidebar");
    const position = page.locator('[id="status.editor.selection"]');
    await page.locator(".monaco-workbench").waitFor();
    await page.locator(".activitybar [aria-label^='Testing']").first().click();
    const pane = sidebar.locator(".pane-header").filter({ hasText: /^qar$/i });
    await pane.waitFor();
    assert.equal((await pane.locator(".title").textContent()).trim(), "qar");
    assert.equal(await pane.getAttribute("aria-expanded"), "false");
    await focusQar(page, true);
    await focusCaseDetails(page);
    const list = sidebar.locator(".pane").filter({
        has: page.locator(".pane-header").filter({ hasText: /^qar$/i }),
    });
    const details = sidebar.locator(".pane").filter({
        has: page.locator(".pane-header").filter({ hasText: /^qar case$/i }),
    });
    await details.getByText("Place the cursor on a case checkbox row with a unique ID.").waitFor();
    const otherRow = sidebar.getByText("#17 · Other folder case", { exact: true });
    await otherRow.waitFor();
    await sidebar.getByText("#17 · Check successful sign-in", { exact: true }).click();
    await position.getByText(/Ln 1,/).waitFor();
    await otherRow.waitFor({ state: "hidden" });
    const signIn = page.locator(".monaco-editor .view-line").filter({ hasText: mappedCase }).first();
    await signIn.getByText("<!-- test id=17 -->", { exact: true }).hover();
    await page.locator(".monaco-hover").getByText("Case #17", { exact: true }).waitFor({ state: "attached" });
    await page.keyboard.press("Escape");
    const signedInCase = list.getByText("#17 · Check successful sign-in", { exact: true });
    const selectedCase = details.getByText("Selected case #17", { exact: true });
    const listedCase = sidebar.getByRole("treeitem").filter({ hasText: "#17 · Check successful sign-in" });
    await listedCase.locator(".codicon-gear").waitFor();
    const toggleList = () => sidebar.getByRole("treeitem").filter({ hasText: "All cases" })
        .locator(".monaco-tl-twistie").click();
    await selectedCase.waitFor();
    assert.equal(await list.getByText("Selected case #17", { exact: true }).count(), 0);
    assert.equal(await details.getByText("All cases", { exact: true }).count(), 0);
    await toggleList();
    await signedInCase.waitFor({ state: "hidden" });
    await selectedCase.waitFor();
    await toggleList();
    await signedInCase.waitFor();
    const toggleFilters = async (...types) => {
        await pick(page, "F1", ">qar: Filter Cases", /qar: Filter Cases/);
        await page.locator(".quick-input-widget").getByText("Hide catalog case types", { exact: true }).waitFor();
        for (const type of types) {
            await page.locator(".quick-input-list .monaco-list-row").filter({ hasText: type })
                .locator(".monaco-custom-toggle").click();
        }
        await page.locator(".quick-input-widget").getByRole("button", { name: "OK", exact: true }).click();
    };
    await toggleFilters("Automated");
    await signedInCase.waitFor({ state: "hidden" });
    await sidebar.getByText("Hiding: Automated", { exact: true }).waitFor();
    await selectedCase.waitFor();
    await sidebar.getByText(`#18 · ${otherCase}`, { exact: true }).waitFor();
    await toggleFilters("Automated");
    await signedInCase.waitFor();
    await sidebar.getByText("Load recent history", { exact: true }).click();
    const expand = async (label) => {
        const row = sidebar.getByRole("treeitem").filter({ hasText: label });
        if (await row.getAttribute("aria-expanded") !== "true") await row.locator(".monaco-tl-twistie").click();
    };
    await expand("Previous catalog run");
    await sidebar.getByText("Comment: Saved before deactivation", { exact: true }).waitFor();
    await expand("Execution attributes");
    await sidebar.getByText("Automated: On", { exact: true }).click();
    await sidebar.getByText("Automated: Off", { exact: true }).waitFor();
    assert.equal((await cli("case", "attributes")).cases["17"].automated, false);
    await sidebar.getByText("Select a run", { exact: true }).click();
    await page.getByRole("option", { name: new RegExp(fixture) }).click();
    await sidebar.getByText("0/2 executed", { exact: true }).waitFor();
    await pick(page, "F1", ">qar: Deactivate Run", /qar: Deactivate Run/);
    await sidebar.getByText("Select a run", { exact: true }).waitFor();
    await sidebar.getByText("#17 · Check successful sign-in", { exact: true }).click();
    await position.getByText(/Ln 1,/).waitFor();
    await sidebar.getByText("Load recent history", { exact: true }).click();
    await sidebar.getByText("Previous catalog run", { exact: true }).waitFor();
    await sidebar.getByText("Unassigned · Draft without ID", { exact: true }).click();
    await position.getByText(/Ln 3,/).waitFor();
    await sidebar.getByText("#19 · Second duplicate", { exact: true }).click();
    await position.getByText(/Ln 5,/).waitFor();
    assert.equal(await sidebar.getByText("0/2 executed", { exact: true }).count(), 0);
    await page.locator(".monaco-editor .codelens-decoration").filter({ hasText: /✓ Pass|✗ Fail/ })
        .first().waitFor({ state: "hidden" });
    await cli("result", "record", runId, "17", "--status", "passed", "--execution-source", "automation");
    await cli("result", "set-status", runId, "17", "--expected-revision", "1",
        "--status", "passed", "--execution-source", "agent");
    await sidebar.getByText("#17 · Check successful sign-in", { exact: true }).click();
    await position.getByText(/Ln 1,/).waitFor();
    await expand("Execution attributes");
    await sidebar.getByText("Agent-executed: On", { exact: true }).waitFor();
    await sidebar.getByText("Automated: Off", { exact: true }).waitFor();
    await listedCase.locator(".codicon-hubot").waitFor();
    await toggleFilters("Agent-executed", "Manual");
    await signedInCase.waitFor({ state: "hidden" });
    await sidebar.getByText(`#18 · ${otherCase}`, { exact: true }).waitFor({ state: "hidden" });
    await sidebar.getByText("Unassigned · Draft without ID", { exact: true }).waitFor();
    await toggleFilters("Agent-executed", "Manual");
    await signedInCase.waitFor();

    const checklist = path.join(scratch, "checkout", "cases", "checklist.md");
    const original = await fs.readFile(checklist, "utf8");
    const quickFix = async (label) => {
        await pick(page, "F1", ">Quick Fix...", /^Quick Fix\.\.\./);
        await page.locator(".action-widget .monaco-list-row").filter({ hasText: label }).click();
    };
    // Missing-ID allocation requires the catalog's duplicate-ID diagnostics to be resolved.
    await page.locator(".monaco-editor .view-line").filter({ hasText: "Second duplicate" })
        .getByText("<!-- test id=19 -->", { exact: true }).click();
    await position.getByText(/Ln 5,/).waitFor();
    await quickFix("Assign a new ID to this copy");
    await sidebar.getByText("#20 · Second duplicate", { exact: true }).waitFor();
    await page.locator(".monaco-editor .view-line").filter({ hasText: "Second duplicate" })
        .getByText("<!-- test id=20 -->", { exact: true }).waitFor();
    await page.waitForFunction(() => document.querySelectorAll(".monaco-editor .squiggly-error").length === 1);
    const repaired = original.replace("Second duplicate <!-- test id=19 -->", "Second duplicate <!-- test id=20 -->");
    assert.equal(await fs.readFile(checklist, "utf8"), repaired);
    await sidebar.getByText("Unassigned · Draft without ID", { exact: true }).click();
    await position.getByText(/Ln 3,/).waitFor();
    await page.keyboard.press("ArrowLeft");
    await position.getByText(/Ln 3, Col 3$/).waitFor();
    await quickFix("Assign ID to this case");
    await sidebar.getByText("#21 · Draft without ID", { exact: true }).waitFor();
    assert.equal(await fs.readFile(checklist, "utf8"),
        repaired.replace("Draft without ID\n", "Draft without ID <!-- test id=21 -->\n"));

    await toggleFilters("Manual");
    await sidebar.getByText("#21 · Draft without ID", { exact: true }).waitFor({ state: "hidden" });
    await pick(page, process.platform === "darwin" ? "Meta+p" : "Control+p", "other-notes.md", /other-notes.md/);
    await otherRow.click();
    await page.locator(".monaco-editor .view-line").filter({ hasText: "Other folder case" }).waitFor();
    await position.getByText(/Ln 4,/).waitFor();
    assert.equal(await sidebar.getByText("#17 · Check successful sign-in", { exact: true }).count(), 0);
    await sidebar.getByText("Load recent history", { exact: true }).click();
    await sidebar.getByText("No matching case in the recent closed runs", { exact: true }).waitFor();
    await assert.rejects(fs.stat(path.join(scratch, "other", ".qar", "runs.db")), { code: "ENOENT" });

    await pick(page, "F1", ">View: Move View", /^View: Move View$/);
    await page.getByRole("option", { name: /^qar case\b/i }).click();
    await page.getByRole("option", { name: /^New Secondary Side Bar Entry$/i }).click();
    const secondary = page.locator(".part.auxiliarybar");
    await secondary.getByText("Selected case #17", { exact: true }).waitFor();
    await page.locator(".monaco-editor .view-line").getByText("Some instructions.", { exact: true }).click();
    await secondary.getByText("Place the cursor on a case checkbox row with a unique ID.").waitFor();
    await otherRow.click();
    await secondary.getByText("Selected case #17", { exact: true }).waitFor();
    console.log("Verified split panes, Secondary Side Bar placement, and no-run case tools across folders.");
}

async function commitFixture(checkout, env, message, paths) {
    const options = { cwd: checkout, env, windowsHide: true };
    await execute("git", ["add", "--", ...paths], options);
    await execute("git", ["-c", "user.name=UI fixture", "-c", "user.email=fixture@example.invalid",
        "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", message], options);
}

async function checkSharedHistory(page, checkout, reader, env, runId) {
    const sidebar = page.locator(".part.sidebar");
    const quickOpen = process.platform === "darwin" ? "Meta+p" : "Control+p";
    await page.locator(".monaco-workbench").waitFor();
    await pick(page, quickOpen, "author-notes.md", /author-notes.md/);
    await focusQar(page, true);
    await focusCaseDetails(page);
    await sidebar.getByText("Select a run", { exact: true }).click();
    await page.getByRole("option", { name: new RegExp(fixture) }).click();
    await sidebar.getByText("1/2 executed", { exact: true }).waitFor();
    const filename = `qar-run-${fixture}.json`;
    const archive = path.join("history", filename);
    await pick(page, "F1", ">qar: Export JSON", /qar: Export JSON/);
    await saveArchive(page, undefined, filename);
    assert.equal(JSON.parse(await readExport(path.join(checkout, archive))).run.id, runId);

    await pick(page, quickOpen, "reader-notes.md", /reader-notes.md/);
    await sidebar.getByText(`#17 · ${mappedCase}`, { exact: true }).click();
    await sidebar.getByText("Load recent history", { exact: true }).click();
    await sidebar.getByText("No matching case in the recent closed runs", { exact: true }).waitFor();
    await commitFixture(checkout, env, "Share closed run", [archive]);
    await execute("git", ["-c", "protocol.file.allow=always", "pull", "--ff-only", "--quiet"],
        { cwd: reader, env, windowsHide: true });
    await sidebar.getByText("Refresh history", { exact: true }).click();
    const shared = sidebar.getByRole("treeitem").filter({ hasText: fixture });
    await shared.getByText(/Failed.*Shared/).waitFor();
    await shared.locator(".monaco-tl-twistie").click();
    await shared.hover();
    await page.mouse.wheel(0, 250);
    await sidebar.getByText("Comment: Shared through Git", { exact: true }).waitFor();
    await assert.rejects(fs.stat(path.join(reader, ".qar", "runs.db")), { code: "ENOENT" });
    console.log("Verified default export to the shared directory and history in a second checkout after a Git update.");
}

async function checkRustNavigation(page, checkout, hasProvider) {
    const sidebar = page.locator(".part.sidebar");
    const position = page.locator('[id="status.editor.selection"]');
    await page.locator(".monaco-workbench").waitFor();
    await focusQar(page, true);
    await focusCaseDetails(page);
    const select = (label) => sidebar.getByText(label, { exact: true }).click();
    const open = () => select("Open Automated Test");
    const navigation = sidebar.getByText("Open Automated Test", { exact: true });
    const hint = (caseId, visible) => page.waitForFunction(({ caseId, visible }) => {
        const row = [...document.querySelectorAll(".monaco-editor .view-line")].find((line) =>
            line.textContent.includes(`id=${caseId}`));
        if (!row) return false;
        const arrow = [...row.querySelectorAll("span")].some((span) =>
            ["::before", "::after"].some((pseudo) => getComputedStyle(span, pseudo).content.includes("↗")));
        return arrow === visible;
    }, { caseId, visible });
    const goToDefinition = async (caseId) => {
        await page.locator(".monaco-editor .view-line")
            .getByText(`<!-- test id=${caseId} -->`, { exact: true }).click();
        await page.keyboard.press("F12");
    };
    await select("#17 · Single Rust link");
    await sidebar.getByText("Selected case #17", { exact: true }).waitFor();
    if (!hasProvider) {
        assert.equal(await navigation.count(), 0);
        await hint(17, false);
        await pick(page, "F1", ">qar: Open Automated Test", /qar: Open Automated Test/);
        await page.getByText("Install a qar discovery extension, such as qar rust, to open linked automated tests.",
            { exact: true }).waitFor();
        console.log("Verified that the base qar action prompts for an optional provider.");
        return;
    }
    await navigation.waitFor();
    await hint(17, true);
    await hint(18, true);
    assert.equal(await page.locator(".monaco-editor .codelens-decoration").count(), 0);
    await goToDefinition(17);
    await page.locator(".monaco-editor .view-line").filter({ hasText: "fn single_target" }).waitFor();
    await position.getByText(/Ln 2,/).waitFor();
    await select("#18 · Multiple Rust links");
    await goToDefinition(18);
    const definitions = page.locator(".peekview-widget");
    await definitions.getByText(/fn first_target/).first().waitFor();
    await definitions.getByText(/fn second_target/).first().waitFor();
    await page.keyboard.press("Escape");
    await definitions.waitFor({ state: "hidden" });
    await open();
    await page.getByRole("option", { name: /first_target/ }).waitFor();
    await page.getByRole("option", { name: /second_target/ }).click();
    await page.locator(".monaco-editor .view-line").filter({ hasText: "fn second_target" }).waitFor();
    await position.getByText(/Ln 6,/).waitFor();
    await select("#19 · Missing Rust link");
    await sidebar.getByText("Selected case #19", { exact: true }).waitFor();
    await navigation.waitFor({ state: "hidden" });
    await hint(19, false);
    const late = path.join(checkout, "late.rs");
    await fs.writeFile(late, "#[qar_test::qar_test(19)]\nfn linked_later() {}\n");
    await navigation.waitFor();
    await hint(19, true);
    await goToDefinition(19);
    await page.locator(".monaco-editor .view-line").filter({ hasText: "fn linked_later" }).waitFor();
    await fs.unlink(late);
    await select("#19 · Missing Rust link");
    await navigation.waitFor({ state: "hidden" });
    await hint(19, false);
    await assert.rejects(fs.stat(path.join(checkout, ".qar", "runs.db")), { code: "ENOENT" });
    console.log("Verified Go to Definition, multiple targets, sidebar navigation, and inline hints after source changes.");
}

async function main() {
    const [codePath, binaryPath, mode, rustDiscover] = process.argv.slice(2);
    const modes = ["--empty", "--preflight", "--catalog", "--shared-history", "--rust-navigation"];
    if (!codePath || !binaryPath || (mode !== undefined && !modes.includes(mode)) ||
        (rustDiscover && mode !== "--rust-navigation")) {
        throw new Error("Usage: node tests/vscode-e2e/junit-refresh.js PATH_TO_CODE_EXECUTABLE PATH_TO_QAR [--empty|--preflight|--catalog|--shared-history|--rust-navigation [PATH_TO_RUST_DISCOVER]]");
    }
    const [code, binary] = await Promise.all([fs.realpath(codePath), fs.realpath(binaryPath)]);
    const output = path.join(await fs.realpath(repository), "target", "vscode-e2e");
    await fs.mkdir(output, { recursive: true });
    if (await fs.realpath(output) !== output) throw new Error("The test output must stay inside the repository target directory.");
    const scratch = await fs.mkdtemp(path.join(output, "junit-refresh-"));
    const checkout = path.join(scratch, "checkout");
    const profile = path.join(scratch, "profile");
    const report = path.join(scratch, "junit.xml");
    const env = { ...process.env, QAR_CONFIG_FILE: path.join(scratch, "identity.toml") };
    delete env.ELECTRON_RUN_AS_NODE;
    delete env.VSCODE_DEV;
    for (const name of Object.keys(env)) {
        if (name.toUpperCase().startsWith("GIT_")) delete env[name];
    }
    let processHandle;
    let browser;
    let page;
    let diagnostics = "";
    try {
        await Promise.all([
            fs.mkdir(mode === "--empty" ? checkout : path.join(checkout, "cases"), { recursive: true }),
            fs.mkdir(path.join(profile, "User"), { recursive: true }),
        ]);
        await execute("git", ["init", "--quiet", "--template=", checkout], { env, windowsHide: true });
        await Promise.all([
            fs.writeFile(mode === "--empty" ? path.join(checkout, "README.md") : path.join(checkout, "cases", "checklist.md"),
                mode === "--empty" ? "# Ordinary repository\n\n- [ ] Unmanaged case <!-- test id=17 -->\n" :
                `- [ ] ${mappedCase} <!-- test id=17 -->\n- [ ] ${otherCase} <!-- test id=18 -->\n`),
            fs.writeFile(report, `<testsuite name="Import">
  <testcase name="Linked"><properties><property name="qar.case_id" value="17"/></properties><failure>Expected a successful sign-in</failure></testcase>
  <testcase name="Unlinked"><failure>This test has no QAR case ID</failure></testcase>
</testsuite>\n`),
            fs.writeFile(path.join(profile, "User", "settings.json"), JSON.stringify({
                "qar.executablePath": binary,
                "security.workspace.trust.enabled": false,
                "testing.automaticallyOpenTestResults": "neverOpen",
                "testing.gutterEnabled": true,
                "workbench.enableExperiments": false,
                "workbench.reduceMotion": "on",
                "workbench.startupEditor": "none",
                "workbench.list.openMode": "singleClick",
                "window.dialogStyle": "custom",
                "files.simpleDialog.enable": true,
                "chat.disableAIFeatures": true,
                "telemetry.telemetryLevel": "off",
                "update.mode": "none",
            })),
        ]);
        const cli = async (...args) => {
            const { stdout } = await execute(binary, [...args, "--format", "json"], {
                cwd: checkout, env, windowsHide: true,
            });
            return JSON.parse(stdout).result;
        };
        let run;
        let replacement;
        let extension = path.join(repository, "extensions", "qar");
        const reader = path.join(scratch, "reader");
        let workspaceArg = `--folder-uri=${pathToFileURL(checkout).href}`;
        if (mode !== "--empty" && mode !== "--rust-navigation") {
            await cli("init");
            await cli("config", "identity", "--name", "JUnit UI fixture", "--email", "fixture@example.invalid", "--kind", "automation");
            run = await cli("run", "create", "--name", fixture);
        }
        if (mode === "--preflight") {
            replacement = await cli("run", "create", "--name", "Replacement run");
            await cli("result", "record", run.id, "17", "--status", "passed", "--execution-source", "automation");
            const other = path.join(scratch, "other");
            const options = { cwd: other, env, windowsHide: true };
            await fs.mkdir(path.join(other, "cases"), { recursive: true });
            await fs.writeFile(path.join(other, "cases", "secondary.md"), "- [ ] Other folder case <!-- test id=17 -->\n");
            await execute("git", ["init", "--quiet", "--template="], options);
            await execute(binary, ["init"], options);
            await execute(binary, ["run", "create", "--name", "Other folder run"], options);
            workspaceArg = path.join(scratch, "preflight.code-workspace");
            await fs.writeFile(workspaceArg, JSON.stringify({ folders: [{ path: "checkout" }, { path: "other" }] }));
            extension = await prepareExtension(extension, scratch);
        }
        if (mode === "--catalog") {
            const previous = await cli("run", "create", "--name", "Previous catalog run");
            await cli("result", "record", previous.id, "17", "--status", "passed", "--execution-source", "automation");
            await cli("result", "comment", previous.id, "17", "--expected-revision", "1",
                "--comment", "Saved before deactivation");
            await cli("run", "close", previous.id);
            const other = path.join(scratch, "other");
            await fs.mkdir(path.join(other, "cases"), { recursive: true });
            await execute("git", ["init", "--quiet", "--template=", other], { env, windowsHide: true });
            await fs.writeFile(path.join(other, "cases", "checklist.md"),
                "# Other checklist\n\nSome instructions.\n- [ ] Other folder case <!-- test id=17 -->\n");
            await fs.writeFile(path.join(other, "other-notes.md"), "# Outside the catalog\n");
            await fs.appendFile(path.join(checkout, "cases", "checklist.md"),
                "- [ ] Draft without ID\n- [ ] First duplicate <!-- test id=19 -->\n- [ ] Second duplicate <!-- test id=19 -->\n");
            workspaceArg = path.join(scratch, "catalog.code-workspace");
            await fs.writeFile(workspaceArg, JSON.stringify({ folders: [{ path: "checkout" }, { path: "other" }] }));
        }
        if (mode === "--shared-history") {
            await fs.appendFile(path.join(checkout, "qar.toml"), '\narchive_directory = "history"\n');
            await fs.mkdir(path.join(checkout, "history"));
            await fs.writeFile(path.join(checkout, "history", ".gitkeep"), "");
            await commitFixture(checkout, env, "Set up shared history", ["qar.toml", "cases", "history/.gitkeep"]);
            await execute("git", ["-c", "protocol.file.allow=always", "clone", "--quiet", checkout, reader],
                { env, windowsHide: true });
            await fs.writeFile(path.join(checkout, "author-notes.md"), "# Author checkout\n");
            await fs.writeFile(path.join(reader, "reader-notes.md"), "# Reader checkout\n");
            await cli("result", "record", run.id, "17", "--status", "failed", "--execution-source", "manual");
            await cli("result", "comment", run.id, "17", "--expected-revision", "1", "--comment", "Shared through Git");
            await cli("run", "close", run.id);
            workspaceArg = path.join(scratch, "shared-history.code-workspace");
            await fs.writeFile(workspaceArg, JSON.stringify({ folders: [{ path: "checkout" }, { path: "reader" }] }));
        }
        if (mode === "--rust-navigation") {
            await fs.writeFile(path.join(checkout, "cases", "checklist.md"),
                "- [ ] Single Rust link <!-- test id=17 -->\n- [ ] Multiple Rust links <!-- test id=18 -->\n- [ ] Missing Rust link <!-- test id=19 -->\n");
            await fs.writeFile(path.join(checkout, "linked.rs"),
                "#[qar_test::qar_test(17)]\nfn single_target() {}\n#[qar_test::qar_test(18)]\nfn first_target() {}\n#[qar_test::qar_test(18)]\nfn second_target() {}\n// #[qar_test::qar_test(19)] fn example() {}\n");
            await fs.writeFile(path.join(checkout, ".gitignore"), "ignored.rs\n");
            await fs.writeFile(path.join(checkout, "ignored.rs"), "#[qar_test::qar_test(19)]\nfn ignored() {}\n");
            if (rustDiscover) {
                const source = path.join(repository, "extensions", "qar-rust");
                const { publisher, name, version } = JSON.parse(await fs.readFile(path.join(source, "package.json"), "utf8"));
                const provider = path.join(scratch, "extensions", `${publisher.toLowerCase()}.${name}-${version}`);
                await fs.cp(source, provider, { recursive: true });
                await fs.mkdir(path.join(provider, "bin"), { recursive: true });
                const binaryName = process.platform === "win32" ? "qar-rust-discover.exe" : "qar-rust-discover";
                await fs.copyFile(rustDiscover, path.join(provider, "bin", binaryName));
            }
        }
        const port = await localPort();
        processHandle = spawn(code, [
            "--user-data-dir", profile,
            "--extensions-dir", path.join(scratch, "extensions"),
            ...(rustDiscover ? [] : ["--disable-extensions"]), "--disable-gpu", "--skip-welcome", "--skip-release-notes",
            "--remote-debugging-address=127.0.0.1", `--remote-debugging-port=${port}`,
            `--extensionDevelopmentPath=${extension}`,
            workspaceArg,
        ], { env, windowsHide: true });
        for (const stream of [processHandle.stdout, processHandle.stderr]) {
            stream.on("data", (chunk) => { diagnostics = (diagnostics + chunk).slice(-6000); });
        }
        await once(processHandle, "spawn");
        browser = await connect(port, processHandle);
        const context = browser.contexts()[0];
        page = context.pages()[0] ?? await context.waitForEvent("page", { timeout: 15_000 });
        page.on("console", (message) => {
            if (message.type() === "error") diagnostics = (diagnostics + "\n" + message.text()).slice(-12000);
        });
        page.on("pageerror", (error) => { diagnostics = (diagnostics + "\n" + error.stack).slice(-12000); });
        page.setDefaultTimeout(15_000);
        if (mode === "--empty") {
            await checkEmptyRepository(page, cli, checkout);
            return;
        }
        if (mode === "--preflight") {
            await checkPreflight(page, pick, async (page, collapseExplorer) => {
                await focusQar(page, collapseExplorer);
                await focusCaseDetails(page);
            }, cli, scratch, run.id, replacement.id);
            return;
        }
        if (mode === "--catalog") {
            await checkCatalogBrowsing(page, scratch, cli, run.id);
            return;
        }
        if (mode === "--shared-history") {
            await checkSharedHistory(page, checkout, reader, env, run.id);
            return;
        }
        if (mode === "--rust-navigation") {
            await checkRustNavigation(page, checkout, !!rustDiscover);
            return;
        }
        const commit = async () => {
            const options = { cwd: checkout, env, windowsHide: true };
            await execute("git", ["add", "."], options);
            await execute("git", ["-c", "user.name=UI fixture", "-c", "user.email=fixture@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "Saved checklist"], options);
            return (await execute("git", ["rev-parse", "HEAD"], options)).stdout.trim();
        };
        await check(page, cli, run.id, report, path.join(checkout, "cases", "checklist.md"),
            commit, path.join(scratch, "closed-run.json"));
        console.log("Verified live results, membership, copied-case IDs, stable annotations, commit binding and closed-run UI export.");
    } catch (error) {
        if (page) {
            const screenshot = path.join(output, `${mode?.slice(2) ?? "junit-refresh"}-failure.png`);
            await page.screenshot({ path: screenshot, timeout: 2500 }).catch(() => {});
            console.error(`Failure screenshot, if available: ${screenshot}`);
        }
        if (diagnostics) console.error(diagnostics);
        throw error;
    } finally {
        if (browser?.isConnected()) {
            const session = await browser.newBrowserCDPSession().catch(() => undefined);
            await session?.send("Browser.close").catch(() => {});
            await browser.close().catch(() => {});
        }
        if (processHandle?.pid && processHandle.exitCode === null) {
            await Promise.race([once(processHandle, "exit"), delay(4000)]);
            if (processHandle.exitCode === null) processHandle.kill();
        }
        const resolved = await fs.realpath(scratch);
        if (path.dirname(resolved) !== output || !path.basename(resolved).startsWith("junit-refresh-")) {
            throw new Error("Unexpected VS Code test scratch directory.");
        }
        await fs.rm(resolved, { recursive: true, force: true, maxRetries: 8, retryDelay: 200 });
    }
}

main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
