// One serial refresh queue per workspace. The worker checks signal before applying reads.
// Returning true from the worker retains source invalidation for the next request.
function createRefreshScheduler({ run, onError, delay = 140, timers = globalThis }) {
    let active = false;
    let disposed = false;
    let queued = false;
    let needsSource = false;
    let timer;
    let controller;
    let pending;

    function clearTimer() {
        if (timer !== undefined) timers.clearTimeout(timer);
        timer = undefined;
    }

    function refresh(source = false) {
        if (disposed) return Promise.resolve();
        active = true;
        needsSource ||= source;
        queued = true;
        // An immediate request also consumes any debounced invalidation.
        clearTimer();
        if (!pending) {
            pending = Promise.resolve().then(async () => {
                while (queued && !disposed) {
                    queued = false;
                    const source = needsSource;
                    needsSource = false;
                    const request = new AbortController();
                    controller = request;
                    try {
                        const retrySource = await run({ source, signal: request.signal });
                        if (!request.signal.aborted) needsSource ||= !!retrySource;
                    } catch (error) {
                        if (!request.signal.aborted) {
                            needsSource ||= source;
                            onError(error);
                        }
                    } finally {
                        if (controller === request) controller = undefined;
                    }
                }
            }).finally(() => {
                pending = undefined;
                // A request can arrive after the loop exits but before this cleanup runs.
                if (queued && !disposed) return refresh();
            });
        }
        return pending;
    }

    function schedule(source = false) {
        if (!active || disposed) return;
        needsSource ||= source;
        clearTimer();
        timer = timers.setTimeout(() => {
            timer = undefined;
            void refresh();
        }, delay);
    }

    function cancel() {
        clearTimer();
        queued = false;
        needsSource = false;
        controller?.abort();
    }

    return {
        refresh,
        schedule,
        cancel,
        get active() { return active && !disposed; },
        get pending() { return pending; },
        dispose() {
            disposed = true;
            cancel();
        },
    };
}

module.exports = { createRefreshScheduler };
