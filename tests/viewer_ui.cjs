// Optional UI logic checks: node tests/viewer_ui.cjs. No DOM package or runner.
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function test(name, check) { check(); console.log(`Passed: ${name}`); }

function element(extra = {}) {
  const classes = new Set();
  return {
    style: { setProperty(key, value) { this[key] = value; } },
    listeners: {}, attributes: {},
    classList: {
      add(name) { classes.add(name); }, remove(name) { classes.delete(name); },
      toggle(name, enabled) { if (enabled) classes.add(name); else classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, handler) { this.listeners[type] = handler; },
    setAttribute(name, value) { this.attributes[name] = value; },
    getAttribute(name) { return this.attributes[name]; },
    removeAttribute(name) { delete this.attributes[name]; },
    setPointerCapture() {},
    ...extra,
  };
}

function setup() {
  const workspace = element();
  const checkbox = element({ checked: false });
  const handles = Object.fromEntries(['id', 'status', 'comment'].map(name => [name, element({ dataset: { column: name } })]));
  const row = element({ dataset: { for: 'case-1' } });
  const grid = { getBoundingClientRect() { return { top: 20 }; } };
  const anchor = { getBoundingClientRect() { return { top: 130 }; } };
  const document = {
    querySelector(selector) { return { '.document-grid': grid, '.markdown': {}, '.document-workspace': workspace }[selector]; },
    querySelectorAll(selector) { return selector === '.annotation-row' ? [row] : Object.values(handles); },
    getElementById(id) { return id === 'show-ids' ? checkbox : anchor; },
    fonts: { ready: Promise.resolve() },
  };
  const messages = [];
  const parent = { postMessage(message) { messages.push(message); } };
  const window = element({ parent });
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../src/viewer/document.js'), 'utf8'), {
    document, window,
    ResizeObserver: class { observe() {} }, requestAnimationFrame(callback) { callback(); },
  });
  const event = extra => ({ preventDefault() {}, ...extra });
  return { workspace, checkbox, handles, row, event, window, parent, messages };
}

test('ID toggle collapses its column and restores the chosen width', () => {
  const { workspace, checkbox, handles, row, event } = setup();
  assert.equal(workspace.style['--id'], '0px');
  checkbox.checked = true; checkbox.listeners.change();
  handles.id.listeners.keydown(event({ key: 'ArrowRight' }));
  assert.equal(workspace.style['--id'], '58px');
  checkbox.checked = false; checkbox.listeners.change();
  assert.equal(workspace.style['--id'], '0px');
  assert.equal(workspace.classList.contains('hide-ids'), true);
  checkbox.checked = true; checkbox.listeners.change();
  assert.equal(workspace.style['--id'], '58px');
  assert.equal(row.style.top, '110px');
});

test('keyboard resizing respects limits and reports accessible values', () => {
  const { workspace, handles, event } = setup();
  handles.status.listeners.keydown(event({ key: 'End' }));
  handles.status.listeners.keydown(event({ key: 'ArrowRight' }));
  assert.equal(workspace.style['--status'], '220px');
  assert.equal(handles.status.attributes['aria-valuenow'], 220);
  handles.status.listeners.keydown(event({ key: 'Home' }));
  assert.equal(workspace.style['--status'], '72px');
});

test('comment boundary drag resizes in the correct direction and stops on cancellation', () => {
  const { workspace, handles, event } = setup();
  const handle = handles.comment;
  handle.listeners.pointerdown(event({ button: 0, clientX: 500, pointerId: 1 }));
  handle.listeners.pointermove(event({ clientX: 540 }));
  assert.equal(workspace.style['--comment'], '220px');
  handle.listeners.pointercancel();
  handle.listeners.pointermove(event({ clientX: 100 }));
  assert.equal(workspace.style['--comment'], '220px');
  assert.equal(workspace.classList.contains('resizing'), false);
});

test('layout messages accept only the parent and clamp restored dimensions', () => {
  const { workspace, window, parent, messages } = setup();
  const data = { type: 'qar-layout', showIds: false, widths: { id: 48, status: 9999, comment: -10 } };
  window.listeners.message({ source: {}, data });
  assert.equal(workspace.style['--status'], '100px');
  window.listeners.message({ source: parent, data });
  assert.equal(workspace.style['--id'], '0px');
  assert.equal(workspace.style['--status'], '220px');
  assert.equal(workspace.style['--comment'], '120px');
  assert.equal(messages.length, 1, 'Restoring does not echo changes back to the parent');
});

test('shell carries layout across file switches and ignores unrelated windows', () => {
  const sent = [];
  const frame = { postMessage(message) { sent.push(message); } };
  const pane = element({ contentWindow: frame });
  const window = element();
  const links = [0, 1].map(index => element({ dataset: { index: String(index) }, textContent: `file-${index}.md`, href: `file:///document-${index}.html` }));
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../src/viewer/shell.js'), 'utf8'), {
    window, document: { querySelectorAll() { return links; }, getElementById(id) { return id === 'document-pane' ? pane : null; } },
  });
  const data = { type: 'qar-layout-changed', widths: { id: 48, status: 120, comment: 320 }, showIds: false };
  window.listeners.message({ source: {}, data });
  pane.listeners.load();
  assert.equal(sent.length, 0);
  window.listeners.message({ source: frame, data });
  links[1].listeners.click({ preventDefault() {} });
  pane.listeners.load();
  assert.equal(pane.src, links[1].href);
  assert.equal(links[1].getAttribute('aria-current'), 'page');
  assert.equal(links[0].getAttribute('aria-current'), undefined);
  assert.equal(sent[0].showIds, false);
  assert.equal(sent[0].widths.comment, 320);
});
