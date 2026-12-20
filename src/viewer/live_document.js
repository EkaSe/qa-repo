const pending = new Map();
let requestNumber = 0;
// getRandomValues also works in sandboxed opaque-origin frames.
const requestPrefix = [...crypto.getRandomValues(new Uint8Array(16))].map(value => value.toString(16).padStart(2,'0')).join('');
let runClosed = false;
let sourceReplaced = false;
const editors = [...document.querySelectorAll('.result-editor')].map(row => {
  const find = selector => row.querySelector(selector);
  return {row,id:row.dataset.id,saved:JSON.parse(row.dataset.result),status:find('.edit-status'),comment:find('.edit-comment'),pass:find('.pass-result'),fail:find('.fail-result'),review:find('.review-result'),panel:find('.review-panel'),message:find('.editor-message'),busy:false,uncertain:false};
});
function comment(result) {
  const details = result?.details;
  if (typeof details === 'string') return details;
  if (details && !Array.isArray(details) && typeof details === 'object') return typeof details.comment === 'string' ? details.comment : '';
  return details == null ? '' : JSON.stringify(details);
}
function editableDetails(result) {
  const details = result?.details;
  return details == null || typeof details === 'string' || (typeof details === 'object' && !Array.isArray(details) && (details.comment === undefined || typeof details.comment === 'string'));
}
function dirty(editor) { return editor.busy || editor.draftStatus !== (editor.saved?.status || '') || editor.comment.value !== comment(editor.saved); }
function notifyDrafts() { window.parent.postMessage({type:'qar-dirty',dirty:editors.some(dirty)}, '*'); }
function enable(editor) {
  const unsafe = editor.saved && !Number.isSafeInteger(editor.saved.revision);
  const disabled = runClosed || sourceReplaced || editor.busy || unsafe;
  editor.status.disabled = !!disabled; editor.comment.disabled = !!disabled || !editableDetails(editor.saved);
  editor.pass.disabled = !!disabled; editor.fail.disabled = !!disabled;
  editor.review.disabled = editor.busy;
  if (editor.discard) editor.discard.disabled = editor.busy;

  const notRun = !editor.draftStatus || editor.draftStatus === 'not_run';
  editor.row.dataset.status = notRun ? 'not-run' : editor.draftStatus;
  editor.status.value = notRun ? '' : editor.draftStatus;
  const author = editor.saved?.attribution;
  const authorSource = author?.source === 'service_authenticated' ? 'service actor attribution' : author?.source === 'imported' ? 'imported claim' : 'self-declared';
  const attribution = author ? `Last updated by ${author.writer.name} <${author.writer.email}> · ${author.writer.kind} · ${author.updated_at} · ${authorSource}` : 'Author unknown';
  const execution = editor.saved?.execution_source;
  const source = execution ? `\nExecution source: ${execution}` : '';
  editor.status.title = `${editor.draftStatus ? 'Change status' : 'Other statuses'}\n${attribution}${source}`;
  editor.status.setAttribute('aria-label',`Status for case ${editor.id}: ${editor.draftStatus || 'Not run'}`);
  for (const option of editor.status.options) {
    if (['passed','failed'].includes(option.value)) option.hidden = notRun;
  }
  editor.pass.setAttribute('aria-pressed',String(editor.draftStatus === 'passed'));
  editor.fail.setAttribute('aria-pressed',String(editor.draftStatus === 'failed'));
  if (unsafe) editor.message.textContent = 'Revision too large for browser editing; use the CLI.';
}
function apply(editor, result) {
  editor.saved = result; editor.draftStatus = result?.status || ''; editor.comment.value = comment(result);
  editor.comment.title = result?.details == null ? '' : JSON.stringify(result.details);
  editor.uncertain = false; editor.review.hidden = true; editor.panel.hidden = true;
  enable(editor); notifyDrafts();
}
function call(type, editor, payload) {
  const request = `${requestPrefix}:${++requestNumber}`;
  return new Promise((resolve,reject) => {
    const timeout = setTimeout(() => { pending.delete(request); reject({code:'delivery_unknown',message:'No response. Review latest before retrying.'}); },65000);
    pending.set(request,{resolve,reject,timeout});
    window.parent.postMessage({type,request,id:editor.id,payload}, '*');
  });
}
function details(editor, base) {
  if (!editableDetails(base)) return base?.details ?? null;
  if (typeof base?.details === 'string') return editor.comment.value;
  if (base?.details && typeof base.details === 'object') return {...base.details,comment:editor.comment.value};
  return editor.comment.value ? {comment:editor.comment.value} : null;
}
async function save(editor, base = editor.saved, reviewed = false) {
  if (runClosed || sourceReplaced || editor.busy || (editor.uncertain && !reviewed)) return;
  if (!editor.draftStatus) { editor.message.textContent = 'Choose a status first.'; return; }
  if (base && !Number.isSafeInteger(base.revision)) { editor.message.textContent = 'Use the CLI for this revision.'; return; }
  editor.busy = true; editor.message.textContent = 'Saving…'; enable(editor); notifyDrafts();
  try {
    const status = editor.draftStatus === editor.saved?.status && base ? base.status : editor.draftStatus;
    const value = await call('qar-save',editor,{status,details:details(editor,base),expected_revision:base?.revision ?? null});
    apply(editor,value); editor.message.textContent = 'Saved';
  } catch (error) {
    editor.uncertain = true; editor.review.hidden = false;
    if (error.code === 'run_closed') runClosed = true;
    editor.message.textContent = `${error.message || 'Save failed.'} Draft kept. Review latest.`;
  } finally { editor.busy = false; for (const item of editors) enable(item); notifyDrafts(); window.parent.postMessage({type:'qar-sync'}, '*'); }
}
for (const editor of editors) {
  apply(editor,editor.saved);
  const commit = () => {
    if (!dirty(editor)) return;
    if (editor.uncertain) { editor.message.textContent = 'Draft kept. Review latest before replacing.'; return; }
    save(editor);
  };
  const choose = status => { editor.draftStatus = status; enable(editor); notifyDrafts(); commit(); };
  editor.status.addEventListener('change',() => {
    const status = editor.status.value;
    if (['passed','failed','skipped','blocked','not_run'].includes(status)) choose(status);
  });
  editor.comment.addEventListener('input',notifyDrafts);
  editor.pass.addEventListener('click',() => choose('passed'));
  editor.fail.addEventListener('click',() => choose('failed'));
  const pendingAction = target => [editor.pass,editor.fail,editor.status,editor.discard,editor.review].includes(target);
  // Status/discard controls finish the interaction themselves. Moving elsewhere
  // commits the comment once; the busy guard coalesces blur/focusout events.
  editor.comment.addEventListener('blur',event => { if (!pendingAction(event.relatedTarget)) commit(); });
  editor.row.addEventListener('focusout',event => { if (!editor.row.contains(event.relatedTarget)) commit(); });
  editor.review.addEventListener('click',async () => {
    try {
      const latest = await call('qar-review',editor);
      runClosed = latest.closed;
      editor.panel.querySelector('pre').textContent = latest.result ? JSON.stringify(latest.result,null,2) : 'Not run';
      editor.panel.hidden = false;
      editor.panel.querySelector('.use-latest').onclick = () => { apply(editor,latest.result); editor.message.textContent = runClosed ? 'Run closed.' : 'Latest result loaded.'; };
      const replace = editor.panel.querySelector('.replace-draft');
      replace.disabled = runClosed || (latest.result && !Number.isSafeInteger(latest.result.revision));
      replace.onclick = () => { editor.panel.hidden = true; save(editor,latest.result,true); };
      for (const item of editors) enable(item);
    } catch (error) { editor.message.textContent = error.message || 'Cannot load latest result.'; }
  });
  // Explicitly discard the draft using the most recently observed saved value.
  const discard = document.createElement('button'); discard.type = 'button'; discard.textContent = '✕'; discard.title = 'Discard unsaved changes'; discard.setAttribute('aria-label',`Discard draft for case ${editor.id}`);
  discard.addEventListener('pointerdown',event => event.preventDefault());
  discard.className = 'discard-draft'; discard.onclick = () => { apply(editor,editor.saved); editor.message.textContent = ''; };
  editor.discard = discard; enable(editor);
  editor.row.querySelector('.live-comment').append(discard);
}
window.addEventListener('message',event => {
  if (event.source !== window.parent || !event.data) return;
  const data = event.data;
  if (data.type === 'qar-run-state') { runClosed = data.closed === true; for (const editor of editors) enable(editor); }
  if (data.type === 'qar-live') {
    const state = data.state;
    if (!state || !Array.isArray(state.results)) return;
    const hash = document.querySelector('.document-workspace')?.dataset.sourceHash;
    if (hash && hash !== state.document_hash) {
      sourceReplaced = true;
      for (const editor of editors) { editor.message.textContent = 'Local source was replaced. Draft kept; reload the workspace.'; enable(editor); }
      return;
    }
    runClosed = state.closed === true;
    const current = new Map(state.results.map(result => [result.case_id, result]));
    for (const editor of editors) {
      const latest = current.get(editor.id) ?? null;
      if (!editor.busy && JSON.stringify(latest) !== JSON.stringify(editor.saved)) {
        if (dirty(editor) || editor.uncertain) {
          editor.uncertain = true; editor.review.hidden = false; editor.panel.hidden = true;
          editor.message.textContent = 'Updated elsewhere. Draft kept. Review latest.';
        } else { apply(editor, latest); editor.message.textContent = 'Updated elsewhere'; }
      }
      enable(editor);
    }
    notifyDrafts();
  }
  if (data.type === 'qar-reply') {
    const promise = pending.get(data.request); if (!promise) return;
    pending.delete(data.request); clearTimeout(promise.timeout);
    if (data.error) promise.reject(data.error); else promise.resolve(data.value);
  }
});
window.parent.postMessage({type:'qar-live-ready'}, '*');
