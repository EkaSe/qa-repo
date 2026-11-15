const grid = document.querySelector('.document-grid');
const article = document.querySelector('.markdown');
const rows = [...document.querySelectorAll('.annotation-row')];
let scheduled = false;
function align() {
  scheduled = false;
  const top = grid.getBoundingClientRect().top;
  for (const row of rows) {
    const anchor = document.getElementById(row.dataset.for);
    if (anchor) {
      row.style.top = `${anchor.getBoundingClientRect().top - top}px`;
      row.style.visibility = 'visible';
    }
  }
}
function schedule() {
  if (!scheduled) { scheduled = true; requestAnimationFrame(align); }
}
new ResizeObserver(schedule).observe(article);
window.addEventListener('resize', schedule);
document.fonts.ready.then(schedule);
schedule();

const workspace = document.querySelector('.document-workspace');
const showIds = document.getElementById('show-ids');
const widths = { id: 48, status: 100, comment: 260 };
const limits = { id: [32, 160], status: [72, 220], comment: [120, 700] };
const handles = [...document.querySelectorAll('.resize-handle')];
function applyWidths(notify = true) {
  workspace.classList.toggle('hide-ids', !showIds.checked);
  for (const [name, width] of Object.entries(widths)) {
    workspace.style.setProperty(`--${name}`, `${name === 'id' && !showIds.checked ? 0 : width}px`);
  }
  workspace.style.minWidth = `${(showIds.checked ? widths.id : 0) + widths.status + widths.comment + 280}px`;
  for (const handle of handles) handle.setAttribute('aria-valuenow', widths[handle.dataset.column]);
  schedule();
  if (notify !== false && window.parent && window.parent !== window) {
    window.parent.postMessage({ type: 'qar-layout-changed', widths: { ...widths }, showIds: showIds.checked }, '*');
  }
}
showIds.addEventListener('change', applyWidths);
for (const handle of handles) {
  const name = handle.dataset.column;
  const [minimum, maximum] = limits[name];
  handle.setAttribute('aria-valuemin', minimum);
  handle.setAttribute('aria-valuemax', maximum);
  handle.title = 'Drag to resize. Use arrow keys for small adjustments; Home/End for limits.';
  const resize = value => {
    widths[name] = Math.max(minimum, Math.min(maximum, value));
    applyWidths();
  };
  handle.addEventListener('keydown', event => {
    const next = { ArrowLeft: widths[name] - 10, ArrowRight: widths[name] + 10, Home: minimum, End: maximum }[event.key];
    if (next !== undefined) { event.preventDefault(); resize(next); }
  });
  let drag = null;
  handle.addEventListener('pointerdown', event => {
    if (event.button !== 0) return;
    event.preventDefault();
    drag = { x: event.clientX, width: widths[name] };
    handle.setPointerCapture(event.pointerId);
    workspace.classList.add('resizing');
  });
  handle.addEventListener('pointermove', event => {
    if (drag) resize(drag.width + (event.clientX - drag.x) * (name === 'comment' ? -1 : 1));
  });
  const stop = () => { drag = null; workspace.classList.remove('resizing'); };
  handle.addEventListener('pointerup', stop);
  handle.addEventListener('pointercancel', stop);
  handle.addEventListener('lostpointercapture', stop);
}
window.addEventListener('message', event => {
  const data = event.data;
  if (event.source !== window.parent || !data || data.type !== 'qar-layout' || !data.widths || typeof data.showIds !== 'boolean') return;
  for (const name of Object.keys(widths)) {
    if (!Number.isFinite(data.widths[name])) return;
  }
  for (const name of Object.keys(widths)) {
    widths[name] = Math.max(limits[name][0], Math.min(limits[name][1], data.widths[name]));
  }
  showIds.checked = data.showIds;
  applyWidths(false);
});
applyWidths(false);
if (window.parent && window.parent !== window) window.parent.postMessage({ type: 'qar-layout-ready' }, '*');
