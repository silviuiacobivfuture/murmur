// Tries one thing after the other, shows what works, and reports it.
'use strict';

const byId = (id) => document.getElementById(id);
const { outside, key } = document.body.dataset;
const isApple = 'standalone' in navigator && navigator.maxTouchPoints > 1;
const CHECKS = {
  secure: 'The page is secure',
  limit: 'A certificate outside the limit is refused',
  worker: 'The background part of the page runs',
  installed: 'The page was opened from the Home Screen',
  code: 'The app got its one-time code',
  permission: 'Notifications are allowed',
  subscription: 'The phone has an address for notifications',
  offline: 'The app opened while the machine was off',
  push: 'A notification arrived',
  key: 'The app kept its own key after it was closed',
};
const found = {};

function draw() {
  byId('checks').replaceChildren(...Object.entries(CHECKS).map(([what, words]) => {
    const line = document.createElement('li');
    const state = document.createElement('b');
    const one = found[what];
    line.className = one ? (one.ok ? 'ok' : 'bad') : '';
    state.textContent = one ? (one.ok ? 'Works' : 'Failed') : 'Not yet';
    line.append(state, one?.detail ? `${words}: ${one.detail}` : words);
    return line;
  }));
}

/// Shows it at once. While the machine is off, it is reported later.
function note(what, ok, detail = '') {
  found[what] = { ok, detail };
  draw();
  report(what, ok, detail).then(() => { found[what].told = true; }, () => {});
}

const attempt = async (what, work) => {
  try {
    const detail = await work();
    if (detail !== null) note(what, true, detail);
  } catch (error) {
    note(what, false, error.message || String(error));
  }
};

async function takeCode() {
  if (localStorage.getItem('code')) return '';
  const code = new URLSearchParams(location.search).get('code');
  if (!code) throw new Error('the app was opened without one');
  ({ who } = await tell('/code', { code }));
  localStorage.setItem('who', who);
  localStorage.setItem('code', 'used');
  return '';
}

async function tryLimit() {
  let opened = true;
  try {
    await fetch(`${outside}/`, { mode: 'no-cors', cache: 'no-store' });
  } catch {
    opened = false;
  }
  if (opened) throw new Error('the phone accepted it');
  // A failure says nothing if the phone never got there.
  const { tried } = await fetch('/tried').then((answer) => answer.json(), () => ({ tried: null }));
  if (tried === null) return null;
  if (!tried) throw new Error('the phone did not reach that port');
  return '';
}

const bytes = (text) => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (one) => one.charCodeAt(0));

async function subscribe() {
  const worker = await navigator.serviceWorker.ready;
  if (!worker.pushManager) throw new Error('this browser gives no push here');
  const subscription = await worker.pushManager.getSubscription()
    || await worker.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(key) });
  const { endpoint, keys } = subscription.toJSON();
  await tell('/subscribe', { subscription: { endpoint, keys } });
  byId('say').textContent = 'Lock the phone now. A notification comes in about 20 seconds.';
  byId('turn-on').hidden = true;
  return new URL(endpoint).host;
}

byId('turn-on').addEventListener('click', async () => {
  byId('turn-on').disabled = true;
  await attempt('permission', async () => {
    if (!('Notification' in window)) throw new Error('this browser has no notifications here');
    // Has to be the first thing after the tap.
    const answer = await Notification.requestPermission();
    if (answer !== 'granted') throw new Error(`the answer was "${answer}"`);
    return '';
  });
  if (found.permission.ok) await attempt('subscription', subscribe);
  byId('turn-on').disabled = false;
});

// The key that signs for this phone. No script can read it, only use it.
function shelf(work) {
  return new Promise((ok, no) => {
    const open = indexedDB.open('trial', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('keys');
    open.onerror = () => no(open.error);
    open.onsuccess = () => {
      const change = open.result.transaction('keys', 'readwrite');
      const asked = work(change.objectStore('keys'));
      change.oncomplete = () => ok(asked.result);
      change.onerror = () => no(change.error);
      change.onabort = () => no(change.error);
    };
  });
}

async function tryKey() {
  const way = { name: 'ECDSA', namedCurve: 'P-256', hash: 'SHA-256' };
  const pair = await shelf((keys) => keys.get('own'));
  if (!pair) {
    if (localStorage.getItem('key')) throw new Error('it is gone');
    const made = await crypto.subtle.generateKey(way, false, ['sign', 'verify']);
    await shelf((keys) => keys.put(made, 'own'));
    localStorage.setItem('key', 'made');
    // Only the next start can show that it stays.
    return null;
  }
  const words = new TextEncoder().encode('murmur trial');
  const signed = await crypto.subtle.sign(way, pair.privateKey, words);
  if (!await crypto.subtle.verify(way, pair.publicKey, signed, words)) throw new Error('its signature is wrong');
  if (await crypto.subtle.exportKey('pkcs8', pair.privateKey).then(() => true, () => false)) throw new Error('a script can copy it');
  return '';
}

// What the background part noticed while no page was open.
async function readMarks() {
  if (!('caches' in window)) return;
  const marks = await caches.open('marks');
  for (const what of ['offline', 'push']) {
    const mark = await marks.match(`/mark/${what}`);
    if (mark && !found[what]) note(what, true, (await mark.json()).detail);
  }
}

async function start() {
  draw();
  const app = isApp();
  byId('add').hidden = app;
  byId('allow').hidden = !app;
  for (const list of document.querySelectorAll('#add ol')) list.hidden = (list.dataset.for === 'iphone') !== isApple;
  if (app) {
    // First, since it says who this is.
    await attempt('code', async () => ((/Android/).test(navigator.userAgent) ? null : takeCode()));
    note('installed', true);
  }
  await attempt('secure', async () => {
    if (!isSecureContext) throw new Error('the browser does not trust it');
    return '';
  });
  await attempt('worker', async () => {
    if (!('serviceWorker' in navigator)) throw new Error('this browser has none here');
    await navigator.serviceWorker.register('/sw.js');
    await navigator.serviceWorker.ready;
    return '';
  });
  await attempt('limit', tryLimit);
  if (app) await attempt('key', tryKey);
  await readMarks();
  if (app && 'Notification' in window && Notification.permission === 'granted') {
    note('permission', true);
    await attempt('subscription', subscribe);
  }
}

start();
setInterval(() => {
  readMarks();
  for (const [what, { ok, detail, told }] of Object.entries(found)) if (!told) note(what, ok, detail);
}, 3000);
