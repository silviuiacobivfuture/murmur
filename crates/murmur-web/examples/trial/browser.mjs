// Goes through the trial with a real browser, which trusts the certificate as a
// phone would. Nothing is installed: browser, its settings and the trial live in a
// temporary folder. Run it in a network of its own, so that no push service is
// reached and no address is taken:
//
//   cargo build -p murmur-web --example trial
//   unshare -Urn sh -c 'ip link set lo up; ip addr add 100.64.0.1/32 dev lo; exec \
//     node crates/murmur-web/examples/trial/browser.mjs target/debug/examples/trial'
//
// BROWSER names another Chromium than `chromium`. Needs `certutil` of NSS.

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const [trialProgram] = process.argv.slice(2);
const ADDRESS = '100.64.0.1';
const START = `http://${ADDRESS}:47811/`;
const APP = `https://${ADDRESS}:47812`;
const OUTSIDE = `https://${ADDRESS}:47813/`;
const PHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1';
const home = fs.mkdtempSync(path.join(os.tmpdir(), 'murmur-trial-'));
const children = [];
const sleep = (ms) => new Promise((ok) => { setTimeout(ok, ms); });

async function until(what, look) {
  for (let i = 0; i < 100; i += 1) {
    const found = await look();
    if (found) return found;
    await sleep(150);
  }
  throw new Error(`never happened: ${what}\n${said}`);
}

let said = '';
const trial = spawn(path.resolve(trialProgram), [ADDRESS, path.join(home, 'trial')], { stdio: ['pipe', 'pipe', 'inherit'] });
children.push(trial);
trial.stdout.on('data', (text) => { said += text; });
const type = (line) => trial.stdin.write(`${line}\n`);

/// A browser with one page, and a function that sends it commands.
async function browse(name) {
  const profile = path.join(home, name);
  const program = process.env.BROWSER || 'chromium';
  const browser = spawn(program, ['--headless=new', '--no-sandbox', '--disable-gpu', '--no-first-run', '--remote-debugging-port=0', `--user-data-dir=${profile}`, `--user-agent=${PHONE}`, 'about:blank'], {
    // Its own list of authorities is in this home folder.
    env: { PATH: process.env.PATH, HOME: home, DBUS_SESSION_BUS_ADDRESS: 'unix:path=/nonexistent' }, stdio: 'ignore',
  });
  children.push(browser);
  const file = path.join(profile, 'DevToolsActivePort');
  const [port, address] = await until('the browser runs', () => fs.existsSync(file) && fs.readFileSync(file, 'utf8').includes('/') && fs.readFileSync(file, 'utf8').split('\n'));
  const socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  const waiting = new Map();
  const events = [];
  let last = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (!message.id) events.push(message);
    else if (message.error) waiting.get(message.id)[1](new Error(JSON.stringify(message.error)));
    else waiting.get(message.id)[0](message.result);
  };
  let session;
  const send = (method, params = {}, to = session) => new Promise((ok, no) => {
    last += 1;
    waiting.set(last, [ok, no]);
    socket.send(JSON.stringify({ id: last, method, params, sessionId: to }));
  });
  const { targetInfos } = await send('Target.getTargets');
  const { targetId } = targetInfos.find(({ type: kind }) => kind === 'page');
  ({ sessionId: session } = await send('Target.attachToTarget', { targetId, flatten: true }));
  await send('Page.enable');
  const run = async (code) => {
    const { result, exceptionDetails } = await send('Runtime.evaluate', { expression: code, awaitPromise: true, returnByValue: true, userGesture: true });
    if (exceptionDetails) throw new Error(JSON.stringify(exceptionDetails));
    return result.value;
  };
  const row = (words, state) => until(`${state}: ${words}`, () => run(`[...document.querySelectorAll('#checks li')].some((one) => one.textContent.startsWith(${JSON.stringify(state + words)}))`).catch(() => false));
  return { send, run, row, events, end: () => browser.kill() };
}

async function lastStep({ send, run }) {
  await send('Page.navigate', { url: START });
  await until('the steps', () => run("document.getElementById('where')?.textContent.startsWith('Step 1 of 4')"));
  for (let i = 0; i < 3; i += 1) await run("document.getElementById('next').click()");
}

try {
  await until('the trial runs', () => said.includes('Press Enter'));

  // Without trust it says so, and offers nothing.
  const stranger = await browse('stranger');
  await lastStep(stranger);
  await until('the missing trust is noticed', () => stranger.run("document.getElementById('state').textContent.includes('does not trust')"));
  assert.equal(await stranger.run("document.getElementById('open').hidden"), true);
  stranger.end();

  const file = path.join(home, 'ca.crt');
  fs.writeFileSync(file, Buffer.from(await (await fetch(`${START}murmur-trial.crt`)).arrayBuffer()));
  const store = path.join(home, '.pki/nssdb');
  fs.mkdirSync(store, { recursive: true });
  execFileSync('certutil', ['-d', `sql:${store}`, '-N', '--empty-password']);
  execFileSync('certutil', ['-d', `sql:${store}`, '-A', '-t', 'C,,', '-n', 'trial', '-i', file]);

  const phone = await browse('phone');
  const { send, run, row } = phone;
  await lastStep(phone);
  const link = await until('the trust is noticed', () => run("document.getElementById('open').href"));
  const opened = await send('Page.navigate', { url: link });
  assert.equal(opened.errorText, undefined);
  await row('The page is secure', 'Works');
  await row('The background part of the page runs', 'Works');
  await row('A certificate outside the limit is refused', 'Works');
  const { installabilityErrors } = await send('Page.getInstallabilityErrors');
  // A window without a profile of its own cannot install anything.
  assert.deepEqual(installabilityErrors.filter(({ errorId }) => errorId !== 'in-incognito'), []);
  console.log('ok: trusted, secure, installable, worker, limit');

  // From the Home Screen, with the code of the manifest.
  const { start_url: start } = await run("fetch(document.querySelector('link[rel=manifest]').href).then((answer) => answer.json())");
  assert.match(start, /^\/app\?code=[0-9a-f]{32}$/);
  await run('localStorage.clear()');
  // As on an iPhone.
  await send('Page.addScriptToEvaluateOnNewDocument', { source: "Object.defineProperty(navigator, 'standalone', { value: true })" });
  await send('Page.navigate', { url: APP + start });
  await row('The app got its one-time code', 'Works');
  await row('The page was opened from the Home Screen', 'Works');
  await send('Page.navigate', { url: 'about:blank' });
  await send('Page.navigate', { url: APP + start });
  await row('The app got its one-time code', 'Works');
  await row('The app kept its own key after it was closed', 'Works');
  console.log('ok: opened as an app, code used once, own key kept');

  // No push service can be reached here, so this has to fail, and say why.
  await send('Browser.grantPermissions', { origin: APP, permissions: ['notifications'] }, undefined);
  await run("document.getElementById('turn-on').click()");
  await row('Notifications are allowed', 'Works');
  await row('The phone has an address for notifications', 'Failed');

  // What arrives is shown.
  await send('ServiceWorker.enable');
  const registration = await until('the registration', () => phone.events.filter(({ method }) => method === 'ServiceWorker.workerRegistrationUpdated').flatMap(({ params }) => params.registrations).find((one) => one.scopeURL.startsWith(APP)));
  const data = JSON.stringify({ title: 'murmur', body: 'murmur trial: it works', id: Date.now() });
  await send('ServiceWorker.deliverPushMessage', { origin: APP, registrationId: registration.registrationId, data });
  await row('A notification arrived', 'Works');
  const shown = await run("navigator.serviceWorker.ready.then((one) => one.getNotifications()).then((all) => all.map(({ body }) => body))");
  assert.deepEqual(shown, ['murmur trial: it works']);
  console.log('ok: a notification is shown and noted');

  // The machine goes away, and the app opens all the same.
  type('off');
  await until('off', () => said.includes('Off.'));
  await send('Page.navigate', { url: 'about:blank' });
  await send('Network.enable');
  const alone = await send('Page.navigate', { url: `${APP}/app` });
  assert.equal(alone.errorText, undefined);
  await row('The app opened while the machine was off', 'Works');
  type('on');
  await until('it is reported later', () => said.includes('The app opened while the machine was off'));
  console.log('ok: opens without its machine, and reports it later');

  const refused = await send('Page.navigate', { url: OUTSIDE });
  assert.match(refused.errorText, /ERR_CERT/);
  assert.ok(!said.includes('opened the port that it has to refuse'));
  console.log(`ok: the port outside the limit is refused (${refused.errorText})`);
  type('results');
  await until('the results', () => said.includes('not tried') || said.split('A notification arrived').length > 2);
  await sleep(300);
  console.log(`\nWhat the trial said:\n${said}`);
} finally {
  for (const child of children) child.kill();
  await sleep(500);
  fs.rmSync(home, { recursive: true, force: true, maxRetries: 5 });
}
process.exit(0);
