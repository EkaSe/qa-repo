const links = [...document.querySelectorAll('.file-link')];
const pane = document.getElementById('document-pane');
let layout = null;
function restoreLayout() {
  if (pane && layout) pane.contentWindow.postMessage({ type: 'qar-layout', ...layout }, '*');
}
if (pane) pane.addEventListener('load', restoreLayout);
window.addEventListener('message', event => {
  // The sandboxed frame has an opaque origin; bind messages to that exact window.
  if (!pane || event.source !== pane.contentWindow || !event.data) return;
  if (event.data.type === 'qar-layout-ready') restoreLayout();
  if (event.data.type === 'qar-layout-changed') {
    layout = { widths: event.data.widths, showIds: event.data.showIds };
  }
});
function select(link) {
  for (const item of links) item.removeAttribute('aria-current');
  link.setAttribute('aria-current', 'page');
  pane.title = link.textContent;
}
if (links.length) select(links.find(link => link.dataset.index === '0'));
for (const link of links) {
  link.addEventListener('click', event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    if (typeof uiDirty !== 'undefined' && uiDirty) {
      document.getElementById('viewer-message').textContent = 'Save or discard drafts before switching files.';
      return;
    }
    if (link.getAttribute('aria-current') === 'page') return;
    select(link);
    if (typeof onFileSelected === 'function') onFileSelected();
    // Navigate one frame instead of keeping hidden documents in memory.
    pane.src = link.href;
  });
}
