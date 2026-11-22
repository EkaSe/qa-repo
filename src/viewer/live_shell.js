// Only the trusted parent performs same-origin requests. Sandboxed Markdown
// frames receive no request token and can communicate only with this broker.
const settings = document.querySelector('.workspace').dataset;
const uiBase = settings.uiBase;
const uiToken = settings.uiToken;
const feedback = document.getElementById('viewer-message');
let uiDirty = false;
let liveEpoch = 0, saving = 0, documentReady = false;
let livePending = false, liveReading = false, liveTimer = null;
async function request(path, payload) {
  const controller = payload === undefined ? new AbortController() : null;
  const deadline = controller ? setTimeout(() => controller.abort(), 10000) : null;
  try {
  const response = await fetch(`${uiBase}${path}`, payload === undefined ? {cache:'no-store',signal:controller.signal} : {
    method:'POST', headers:{'Content-Type':'application/json','X-Qar-Token':uiToken}, body:JSON.stringify(payload),
  });
  let value;
  try { value = await response.json(); } catch { throw {code:'delivery_unknown',message:'Invalid response. Review latest before retrying.'}; }
  if (!response.ok) throw value;
  return value;
  } finally { if (deadline !== null) clearTimeout(deadline); }
}
function showSummary(state) {
  const [passed,failed,skipped,blocked,notRun] = state.counts;
  const summary = `Passed ${passed} · Failed ${failed} · Skipped ${skipped} · Blocked ${blocked} · Not run ${notRun}`;
  const bar = document.querySelector('.result-bar');
  bar.title = summary; bar.setAttribute('aria-label', summary);
  bar.querySelector('.bar-passed').style.flexGrow = passed;
  bar.querySelector('.bar-failed').style.flexGrow = failed;
  bar.querySelector('.bar-other').style.flexGrow = skipped + blocked + notRun;
  document.querySelector('.state').textContent = state.closed ? 'Closed' : 'Open';
  if (pane) pane.contentWindow.postMessage({type:'qar-run-state',closed:state.closed}, '*');
}
window.addEventListener('message', async event => {
  if (!pane || event.source !== pane.contentWindow || !event.data) return;
  const data = event.data;
  if (data.type === 'qar-dirty') { uiDirty = data.dirty === true; return; }
  if (data.type === 'qar-live-ready') { documentReady = true; queueLive(); return; }
  if (data.type === 'qar-sync') { queueLive(); return; }
  if (!['qar-save','qar-review'].includes(data.type) || typeof data.id !== 'string' || !/^[1-9][0-9]*$/.test(data.id)) return;
  const source = event.source;
  ++liveEpoch; ++saving;
  try {
    const value = await request(`/case/${data.id}`, data.type === 'qar-save' ? data.payload : undefined);
    if (source === pane.contentWindow) source.postMessage({type:'qar-reply',request:data.request,value}, '*');
    queueLive();
  } catch (error) {
    if (source === pane.contentWindow) source.postMessage({type:'qar-reply',request:data.request,error:{code:error.code || 'delivery_unknown',message:error.message || 'Delivery failed. Review latest before retrying.'}}, '*');
    queueLive();
  } finally { --saving; ++liveEpoch; queueLive(); }
});
document.getElementById('refresh-run').addEventListener('click', () => {
  if (uiDirty) { feedback.textContent = 'Save or discard drafts before refreshing. Use Review for conflicts.'; return; }
  queueLive();
});
window.addEventListener('beforeunload', event => {
  if (uiDirty) { event.preventDefault(); event.returnValue = ''; }
});

function onFileSelected() { ++liveEpoch; documentReady = false; }
function selectedIndex() { return links.find(link => link.getAttribute('aria-current') === 'page')?.dataset.index ?? null; }
function queueLive() {
  if (liveStopped) return;
  livePending = true;
  if (liveTimer === null && !liveReading && saving === 0 && (!pane || documentReady)) {
    liveTimer = setTimeout(() => { liveTimer = null; readLive(); }, 200);
  }
}
async function readLive() {
  if (liveStopped || liveReading || saving || (pane && !documentReady)) return;
  liveReading = true; livePending = false;
  const index = selectedIndex(), epoch = liveEpoch, source = pane?.contentWindow;
  try {
    const value = await request(`/updates${index === null ? '' : `?document=${index}`}`);
    // A save or navigation overtook this read. Never apply its old response.
    if (liveStopped || epoch !== liveEpoch || index !== selectedIndex() || source !== pane?.contentWindow) { livePending = true; return; }
    showSummary(value);
    if (source) source.postMessage({type:'qar-live',state:value}, '*');
  } catch (error) {
    feedback.textContent = error.message || 'Live refresh failed. Use Refresh to retry.';
    if (error.code === 'local_busy') setTimeout(queueLive, 500);
  } finally {
    liveReading = false;
    if (livePending) queueLive();
  }
}
if (pane) pane.addEventListener('load', () => { ++liveEpoch; documentReady = true; queueLive(); });

let socket = null, reconnectTimer = null, reconnectDelay = 500, liveStopped = false;
function connectLive() {
  if (liveStopped) return;
  const url = new URL(`${uiBase}/events`, window.location.href);
  url.protocol = 'ws:'; // The current service is numeric loopback HTTP only.
  const current = new WebSocket(url.href, ['qar-live', uiToken]);
  socket = current;
  current.onopen = () => { if (liveStopped || socket !== current) return; reconnectDelay = 500; feedback.textContent = 'Live updates connected'; queueLive(); };
  current.onmessage = event => {
    if (socket !== current) return;
    try { if (JSON.parse(event.data).type === 'resync') queueLive(); } catch { current.close(); }
  };
  current.onclose = () => {
    if (liveStopped || socket !== current) return;
    feedback.textContent = 'Live updates disconnected; reconnecting. Reload after a service restart.';
    reconnectTimer = setTimeout(connectLive, reconnectDelay);
    reconnectDelay = Math.min(reconnectDelay * 2, 10000);
  };
  current.onerror = () => current.close();
}
window.addEventListener('pagehide', () => {
  liveStopped = true; ++liveEpoch; clearTimeout(reconnectTimer); clearTimeout(liveTimer); liveTimer = null; socket?.close();
});
window.addEventListener('pageshow', event => {
  if (event.persisted) { liveStopped = false; connectLive(); queueLive(); }
});
connectLive();
