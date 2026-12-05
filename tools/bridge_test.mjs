// Runs the injected init script in node against a fake WebView2 `window`, to check the page
// half of the IPC protocol (invoke/emit/listen/postMessage, origin gating, init scripts).
//   BRIDGE_OUT=/tmp/x cargo test -p gui-core dump_bridge -- --ignored   (writes open.js, pinned.js)
//   node tools/bridge_test.mjs /tmp/x
import vm from 'node:vm';
import fs from 'node:fs';
import assert from 'node:assert/strict';

const dir = process.argv[2];
const S = '\u001f';

function page(file, { origin = 'null', top = true } = {}) {
  const sent = [];
  const handlers = [];
  const errors = [];
  const win = {
    chrome: { webview: { postMessage: (m) => sent.push(m), addEventListener: (t, h) => t === 'message' && handlers.push(h) } },
    location: { origin },
    console: { error: (...a) => errors.push(a.join(' ')) },
    addEventListener: (t, h, c) => (win.listeners[t] ||= []).push(h),
    listeners: {},
  };
  win.window = win;
  win.top = top ? win : {};
  win.addEventListener = win.addEventListener.bind(win);
  const ctx = vm.createContext(win);
  vm.runInContext(fs.readFileSync(`${dir}/${file}`, 'utf8'), ctx);
  const deliver = (data) => handlers.forEach((h) => h({ data }));
  return { win, sent, deliver, errors, ctx };
}

// --- invoke round trip
{
  const p = page('open.js');
  assert.equal(typeof p.win.ipc.invoke, 'function');
  const done = p.win.ipc.invoke('add', { a: 2, b: 40 });
  assert.equal(p.sent.length, 1);
  assert.deepEqual(p.sent[0].split(S), ['i', '1', 'add', '{"a":2,"b":40}']);
  p.deliver(['r', '1', '1', '{"sum":42}'].join(S));
  assert.equal(JSON.stringify(await done), '{"sum":42}'); // (other realm: compare as JSON)

  const bad = p.win.ipc.invoke('nope');
  assert.equal(p.sent[1].split(S)[3], 'null', 'no args -> null');
  p.deliver(['r', '2', '0', 'unknown command'].join(S));
  await assert.rejects(bad, (e) => e === 'unknown command');
  p.deliver(['r', '99', '1', '1'].join(S)); // unknown id: ignored
}

// --- emit / listen / unlisten, payload containing the separator-free JSON
{
  const p = page('open.js');
  p.win.ipc.emit('clicked', { at: 1 });
  assert.deepEqual(p.sent[0].split(S), ['e', 'clicked', '{"at":1}']);
  const got = [];
  const off = p.win.ipc.listen('tick', (v) => got.push(v));
  p.deliver(['e', 'tick', '5'].join(S));
  p.deliver(['e', 'tick', '{"n":[1,2]}'].join(S));
  p.deliver(['e', 'other', '1'].join(S));
  off();
  p.deliver(['e', 'tick', '6'].join(S));
  assert.equal(JSON.stringify(got), '[5,{"n":[1,2]}]');
  // a throwing listener doesn't break the others
  const ok = [];
  p.win.ipc.listen('x', () => { throw new Error('bad listener'); });
  p.win.ipc.listen('x', (v) => ok.push(v));
  p.deliver(['e', 'x', '1'].join(S));
  assert.equal(JSON.stringify(ok), '[1]');
}

// --- raw messages keep text containing the separator
{
  const p = page('open.js');
  p.win.ipc.postMessage('hello');
  p.win.ipc.postMessage({ k: 1 });
  assert.deepEqual(p.sent, [`m${S}hello`, `m${S}{"k":1}`]);
  let seen;
  p.win.ipc.onmessage = (t) => (seen = t);
  p.deliver(`m${S}a${S}b`);
  assert.equal(seen, `a${S}b`);
  p.deliver(42); // non-string messages are ignored
}

// --- init scripts: each isolated, run after the bridge
{
  const p = page('open.js');
  assert.equal(p.win.APP, 'x');
  assert.equal(p.win.SECOND, 2, 'a failing script does not stop the next');
  assert.ok(p.errors.some((e) => e.includes('initialization script failed')));
  assert.equal(p.win.listeners.contextmenu.length, 1, 'context menu hook installed');
}

// --- origin gating
{
  const sub = page('open.js', { top: false });
  assert.equal(sub.win.ipc, undefined, 'no allow-list: iframes never get the bridge');
  const evil = page('pinned.js', { origin: 'https://evil.example' });
  assert.equal(evil.win.ipc, undefined);
  const ok = page('pinned.js', { origin: 'https://app.example' });
  assert.equal(typeof ok.win.ipc.invoke, 'function');
  const okFrame = page('pinned.js', { origin: 'https://app.example', top: false });
  assert.equal(typeof okFrame.win.ipc.invoke, 'function', 'a listed origin may be a frame');
}

console.log('bridge ok');
