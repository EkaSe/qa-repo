// Only the trusted parent performs same-origin requests. Sandboxed Markdown
// frames receive no request token and can communicate only with this broker.
const settings = document.querySelector('.workspace').dataset;
const uiBase = settings.uiBase;
const uiToken = settings.uiToken;
const feedback = document.getElementById('viewer-message');
let uiDirty = false;
async function request(path, payload) {
  const response = await fetch(`${uiBase}${path}`, payload === undefined ? {cache:'no-store'} : {
    method:'POST', headers:{'Content-Type':'application/json','X-Qar-Token':uiToken}, body:JSON.stringify(payload),
  });
  let value;
  try { value = await response.json(); } catch { throw {code:'delivery_unknown',message:'Invalid response. Review latest before retrying.'}; }
  if (!response.ok) throw value;
  return value;
}
async function refreshSummary() {
  const state = await request('/state');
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
  if (!['qar-save','qar-review'].includes(data.type) || typeof data.id !== 'string' || !/^[1-9][0-9]*$/.test(data.id)) return;
  const source = event.source;
  try {
    const value = await request(`/case/${data.id}`, data.type === 'qar-save' ? data.payload : undefined);
    if (source === pane.contentWindow) source.postMessage({type:'qar-reply',request:data.request,value}, '*');
    if (data.type === 'qar-save') refreshSummary().catch(() => { feedback.textContent = 'Saved. Overview refresh failed; use Refresh.'; });
  } catch (error) {
    if (source === pane.contentWindow) source.postMessage({type:'qar-reply',request:data.request,error:{code:error.code || 'delivery_unknown',message:error.message || 'Delivery failed. Review latest before retrying.'}}, '*');
    if (error.code === 'run_closed') refreshSummary().catch(() => {});
  }
});
document.getElementById('refresh-run').addEventListener('click', async () => {
  if (uiDirty) { feedback.textContent = 'Save or discard drafts before refreshing. Use Review for conflicts.'; return; }
  try {
    await refreshSummary();
    if (pane) pane.src = pane.src;
    feedback.textContent = 'Refreshed. Reload the workspace after importing a different archive.';
  } catch (error) { feedback.textContent = error.message || 'Refresh failed.'; }
});
window.addEventListener('beforeunload', event => {
  if (uiDirty) { event.preventDefault(); event.returnValue = ''; }
});
