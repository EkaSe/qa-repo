const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { setTimeout: delay } = require("node:timers/promises");

async function exists(file) {
    return fs.stat(file).then(() => true, (error) => {
        if (error.code === "ENOENT") return false;
        throw error;
    });
}

async function waitForFile(file) {
    const deadline = Date.now() + 10_000;
    do {
        if (await exists(file)) return;
        await delay(25);
    } while (Date.now() < deadline);
    throw new Error(`Timed out waiting for ${path.basename(file)}`);
}

// Installed only in the scratch extension. Keep real CLI reads and writes, but
// pause one preflight after qar has captured its saved catalog.
function gateCatalogRead(invoke, scratch) {
    return async (binary, root, args, signal, ...rest) => {
        const indexRead = args[0] === "catalog" && args[1] === "index" && args.length === 2;
        const arm = path.join(scratch, "arm");
        const gated = indexRead && !signal && path.basename(root) === "checkout" && await exists(arm);
        if (gated) await fs.unlink(arm);
        const result = await invoke(binary, root, args, signal, ...rest);
        if (gated) {
            await fs.writeFile(path.join(scratch, "ready"), "");
            const release = path.join(scratch, "release");
            await waitForFile(release);
            await fs.unlink(release);
        }
        if (indexRead && signal && result.files.some((file) => file.path === "duplicate.md")) {
            await fs.writeFile(path.join(scratch, `refreshed-${path.basename(root)}`), "");
        }
        return result;
    };
}

async function prepareExtension(source, scratch) {
    const extension = path.join(scratch, "preflight-extension");
    // Copy only the files needed by the Development Host.
    await fs.mkdir(extension);
    for (const entry of await fs.readdir(source, { withFileTypes: true })) {
        if (!entry.isFile() && entry.name !== "icons") continue;
        await fs.cp(path.join(source, entry.name), path.join(extension, entry.name), { recursive: true });
    }
    const cli = path.join(extension, "cli.js");
    await fs.rename(cli, path.join(extension, "real-cli.js"));
    await fs.writeFile(cli,
        `const cli = require("./real-cli");\n` +
        `const { gateCatalogRead } = require(${JSON.stringify(__filename)});\n` +
        `module.exports = { ...cli, invoke: gateCatalogRead(cli.invoke, ${JSON.stringify(scratch)}) };\n`);
    return extension;
}

async function checkPreflight(page, pick, focusQar, cli, scratch, run, replacement) {
    await page.locator(".monaco-workbench").waitFor();
    const sidebar = page.locator(".part.sidebar");
    const input = page.locator(".quick-input-widget input");
    const quickOpen = process.platform === "darwin" ? "Meta+p" : "Control+p";
    const read = async (id) => (await cli("run", "cases", id, "--id", "17")).cases[0].result;
    const open = (file) => pick(page, quickOpen, file, new RegExp(file));
    const select = async (name, initial = false) => {
        if (initial) {
            await sidebar.getByText("Select a run", { exact: true }).click();
        } else {
            await pick(page, "F1", ">qar: Select Run", /qar: Select Run/);
        }
        await page.getByRole("option", { name: new RegExp(name) }).click();
    };
    const ready = path.join(scratch, "ready");
    const release = () => fs.writeFile(path.join(scratch, "release"), "");
    const cancelMessage = () => page.getByRole("dialog", { name: /Warning: The selected case, run or catalog changed/ });
    const edit = async (revision) => {
        await sidebar.getByText("Edit Comment…", { exact: true }).click();
        await page.getByText(`Comment · Case 17 · Passed · Revision ${revision}`, { exact: true }).waitFor();
    };
    const pauseEdit = async (text) => {
        await input.fill(text);
        await fs.writeFile(path.join(scratch, "arm"), "");
        await page.keyboard.press("Enter");
        await waitForFile(ready);
        await fs.unlink(ready);
    };
    const addDuplicate = async (root) => {
        await fs.writeFile(path.join(scratch, root, "cases", "duplicate.md"),
            "- [ ] External duplicate <!-- test id=17 -->\n");
        await waitForFile(path.join(scratch, `refreshed-${root}`));
    };

    await open("secondary.md");
    await page.locator(".activitybar [aria-label^='Testing']").first().click();
    await focusQar(page, true);
    await select("Other folder run", true);
    await sidebar.getByText("0/1 executed", { exact: true }).waitFor();
    await open("checklist.md");
    await select("JUnit refresh fixture", true);
    await sidebar.getByText("1/2 executed", { exact: true }).waitFor();

    const original = await read(run);
    await edit(1);
    await pauseEdit("Draft for switched run");
    await select("Replacement run");
    await sidebar.getByText("0/2 executed", { exact: true }).waitFor();
    await release();
    await cancelMessage().waitFor();
    assert.deepEqual(await read(run), original);
    assert.equal(await read(replacement), null);
    await pick(page, "F1", ">Notifications: Clear All Notifications", /Clear All Notifications/);
    await cancelMessage().waitFor({ state: "hidden" });
    console.log("Switching the active run cancelled the pending edit without writing to either run.");

    await select("JUnit refresh fixture");
    await sidebar.getByText("1/2 executed", { exact: true }).waitFor();
    await edit(1);
    assert.equal(await input.inputValue(), "Draft for switched run");
    await pauseEdit("Saved despite other folder change");
    await addDuplicate("other");
    await release();
    await sidebar.getByText("Comment: Saved despite other folder change", { exact: true }).waitFor();
    const saved = await read(run);
    assert.equal(saved.revision, "2");
    assert.equal(saved.details.comment, "Saved despite other folder change");
    console.log("An external catalog change in the other folder did not cancel the edit.");

    await edit(2);
    await pauseEdit("Draft after external duplicate");
    await addDuplicate("checkout");
    await release();
    // The duplicate also hides the case sidebar, so observe submission through
    // its warning or the actual database revision.
    const deadline = Date.now() + 10_000;
    while (Date.now() < deadline && !await cancelMessage().isVisible()) {
        assert.deepEqual(await read(run), saved, "catalog became ambiguous during preflight but the edit was saved");
        await delay(25);
    }
    assert.ok(await cancelMessage().isVisible(), "expected a cancellation warning after the external duplicate");
    assert.deepEqual(await read(run), saved);
    await fs.unlink(path.join(scratch, "checkout", "cases", "duplicate.md"));
    await edit(2);
    assert.equal(await input.inputValue(), "Draft after external duplicate");
    await page.keyboard.press("Escape");
    console.log("An external duplicate in the same folder cancelled the edit and preserved revision 2.");
}

module.exports = { gateCatalogRead, prepareExtension, checkPreflight };
