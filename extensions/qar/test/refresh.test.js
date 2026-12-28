const assert = require("node:assert/strict");
const { createRefreshScheduler } = require("../refresh");
const tests = [];
function test(name, check) { tests.push({ name, check }); }

function deferred() {
    let resolve;
    const promise = new Promise((accept) => { resolve = accept; });
    return { promise, resolve };
}

function fakeClock() {
    let now = 0;
    let next = 0;
    const callbacks = new Map();
    return {
        setTimeout(callback, delay) {
            const id = ++next;
            callbacks.set(id, { callback, at: now + delay });
            return id;
        },
        clearTimeout(id) { callbacks.delete(id); },
        advance(milliseconds) {
            const until = now + milliseconds;
            while (true) {
                const entry = [...callbacks].sort((a, b) => a[1].at - b[1].at)[0];
                if (!entry || entry[1].at > until) break;
                now = entry[1].at;
                callbacks.delete(entry[0]);
                entry[1].callback();
            }
            now = until;
        },
        get size() { return callbacks.size; },
    };
}

function fixture(run = async () => false) {
    const calls = [];
    const errors = [];
    const clock = fakeClock();
    const scheduler = createRefreshScheduler({
        timers: clock,
        run(request) { calls.push(request); return run(request, calls.length); },
        onError(error) { errors.push(error); },
    });
    return { scheduler, calls, errors, clock };
}

test("events remain dormant until an explicit refresh starts the workspace", async () => {
    const { scheduler, calls, clock } = fixture();
    scheduler.schedule(true);
    clock.advance(1000);
    assert.equal(calls.length, 0);
    assert.equal(scheduler.active, false);
    await scheduler.refresh(true);
    assert.equal(calls.length, 1);
    assert.equal(calls[0].source, true);
    assert.equal(scheduler.pending, undefined);
    scheduler.dispose();
});

test("a debounced burst retains source invalidation across result-only events", async () => {
    const { scheduler, calls, clock } = fixture();
    await scheduler.refresh();
    calls.length = 0;
    scheduler.schedule(true);
    clock.advance(70);
    scheduler.schedule(false);
    clock.advance(139);
    assert.equal(calls.length, 0);
    clock.advance(1);
    await scheduler.pending;
    assert.equal(calls.length, 1);
    assert.equal(calls[0].source, true);
    scheduler.dispose();
});

test("requests during a read serialize into one follow-up with the strongest invalidation", async () => {
    const started = deferred();
    const finish = deferred();
    let running = 0;
    let maximum = 0;
    const { scheduler, calls } = fixture(async (_request, number) => {
        maximum = Math.max(maximum, ++running);
        if (number === 1) { started.resolve(); await finish.promise; }
        running--;
    });
    const pending = scheduler.refresh();
    await started.promise;
    assert.equal(scheduler.refresh(true), pending);
    assert.equal(scheduler.refresh(false), pending);
    finish.resolve();
    await pending;
    assert.deepEqual(calls.map((call) => call.source), [false, true]);
    assert.equal(maximum, 1);
    scheduler.dispose();
});

test("an immediate refresh consumes a pending debounce without a redundant later read", async () => {
    const { scheduler, calls, clock } = fixture();
    await scheduler.refresh();
    scheduler.schedule(true);
    await scheduler.refresh(false);
    clock.advance(1000);
    await scheduler.pending;
    assert.deepEqual(calls.map((call) => call.source), [false, true]);
    assert.equal(clock.size, 0);
    scheduler.dispose();
});

test("a source failure retries on the next request without starting a retry loop", async () => {
    const { scheduler, calls } = fixture(async (_request, number) => number === 1);
    await scheduler.refresh(true);
    assert.equal(calls.length, 1);
    assert.equal(scheduler.pending, undefined);
    await scheduler.refresh(false);
    assert.deepEqual(calls.map((call) => call.source), [true, true]);
    scheduler.dispose();
});

test("unexpected worker failure is reported and does not wedge subsequent requests", async () => {
    const failure = new Error("read failed");
    const { scheduler, calls, errors } = fixture(async (_request, number) => {
        if (number === 1) throw failure;
    });
    await scheduler.refresh(true);
    assert.deepEqual(errors, [failure]);
    await scheduler.refresh();
    assert.deepEqual(calls.map((call) => call.source), [true, true]);
    scheduler.dispose();
});

test("cancelling a selection aborts its read and prevents its retry flag leaking to a new run", async () => {
    const started = deferred();
    const finish = deferred();
    const { scheduler, calls, errors } = fixture(async ({ signal }, number) => {
        if (number !== 1) return false;
        started.resolve();
        await finish.promise;
        assert.equal(signal.aborted, true);
        return true;
    });
    const pending = scheduler.refresh(true);
    await started.promise;
    scheduler.refresh(true);
    scheduler.cancel();
    scheduler.refresh(false);
    finish.resolve();
    await pending;
    assert.deepEqual(calls.map((call) => call.source), [true, false]);
    assert.deepEqual(errors, []);
    scheduler.dispose();
});

test("disposal clears timers, aborts reads and ignores queued or later work", async () => {
    const started = deferred();
    const finish = deferred();
    const { scheduler, calls, clock, errors } = fixture(async ({ signal }) => {
        started.resolve();
        await finish.promise;
        assert.equal(signal.aborted, true);
        throw new Error("late aborted response");
    });
    const pending = scheduler.refresh();
    await started.promise;
    scheduler.refresh(true);
    scheduler.schedule(true);
    assert.equal(clock.size, 1);
    scheduler.dispose();
    scheduler.dispose();
    clock.advance(1000);
    await scheduler.refresh(true);
    finish.resolve();
    await pending;
    assert.equal(calls.length, 1);
    assert.equal(clock.size, 0);
    assert.equal(scheduler.active, false);
    assert.deepEqual(errors, []);
});

test("disposal before the worker starts prevents any reads", async () => {
    const { scheduler, calls } = fixture();
    const pending = scheduler.refresh(true);
    scheduler.dispose();
    await pending;
    assert.equal(calls.length, 0);
});

test("debounced source changes during a read queue a serial follow-up", async () => {
    const started = deferred();
    const finish = deferred();
    const { scheduler, calls, clock } = fixture(async (_request, number) => {
        if (number === 1) { started.resolve(); await finish.promise; }
    });
    const pending = scheduler.refresh();
    await started.promise;
    scheduler.schedule(true);
    scheduler.schedule(false);
    clock.advance(140);
    assert.equal(calls.length, 1);
    finish.resolve();
    await pending;
    assert.deepEqual(calls.map((call) => call.source), [false, true]);
    scheduler.dispose();
});

test("independent workspace queues never wait for or cancel one another", async () => {
    const started = deferred();
    const finish = deferred();
    const first = fixture(async () => { started.resolve(); await finish.promise; });
    const second = fixture();
    const pending = first.scheduler.refresh();
    await started.promise;
    await second.scheduler.refresh(true);
    assert.equal(second.calls.length, 1);
    assert.ok(first.scheduler.pending);
    second.scheduler.dispose();
    assert.equal(first.calls[0].signal.aborted, false);
    finish.resolve();
    await pending;
    first.scheduler.dispose();
});

test("a refresh requested as a completed worker settles is not lost", async () => {
    let scheduler;
    const instance = fixture(async (_request, number) => {
        if (number === 1) queueMicrotask(() => queueMicrotask(() => scheduler.refresh(true)));
    });
    scheduler = instance.scheduler;
    await scheduler.refresh();
    if (scheduler.pending) await scheduler.pending;
    assert.deepEqual(instance.calls.map((call) => call.source), [false, true]);
    scheduler.dispose();
});

(async () => {
    for (const { name, check } of tests) {
        try { await check(); }
        catch (error) { throw new Error(`${name}: ${error.stack}`); }
    }
    console.log(`qar refresh scheduling checks passed (${tests.length})`);
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
