// Uses murmur's page in Safari on the iPhone simulator of a Mac, as a Human would:
// opens the pairing link, pairs and visits every view. Takes a picture of each step.
// Needs Xcode and `safaridriver --enable`.
//
//   node scripts/test-iphone.mjs PROGRAM FOLDER
//
// PROGRAM is the built example `preview` of murmur-web, FOLDER is for the pictures.
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { createInterface } from 'node:readline';

const [program, folder] = process.argv.slice(2);
const DRIVER = 'http://127.0.0.1:4444';
const faults = [];
let session;

const wait = (millis) => new Promise((done) => { setTimeout(done, millis); });

async function call(method, path, body) {
  const response = await fetch(DRIVER + path, { method, body: body && JSON.stringify(body) });
  const { value } = await response.json();
  if (!response.ok) throw new Error(`${path}: ${value.error}: ${value.message}`);
  return value;
}
const run = (script, ...args) => call('POST', `/session/${session}/execute/sync`, { script, args });

async function until(what, script, ...args) {
  for (let left = 60; left > 0; left -= 1) {
    const found = await run(script, ...args);
    if (found) return found;
    await wait(500);
  }
  await picture('fault');
  throw new Error(`${what}: ${await run('return document.body.innerText.slice(0, 600)')}`);
}

let number = 0;
// Of the whole phone, with the bars of Safari.
async function picture(name) {
  number += 1;
  const file = `${folder}/${String(number).padStart(2, '0')}-${name}.png`;
  spawnSync('xcrun', ['simctl', 'io', 'booted', 'screenshot', file]);
}

// What a Human sees at once: something is there, nothing is cut at the side, and a
// finger can hit what it should.
async function look(name) {
  await wait(700);
  await picture(name);
  const seen = await run(`
    const wide = document.documentElement.scrollWidth - innerWidth;
    const small = [...document.querySelectorAll('nav button, .views button')]
      .map((one) => one.getBoundingClientRect())
      .filter((box) => box.width > 0 && (box.height < 43 || box.width < 43)).length;
    return { wide, small, letters: document.body.innerText.trim().length };`);
  if (seen.letters < 20) faults.push(`${name}: the page is blank`);
  if (seen.wide > 1) faults.push(`${name}: ${seen.wide} pixels too wide`);
  if (seen.small > 0) faults.push(`${name}: ${seen.small} places are too small for a finger`);
}

mkdirSync(folder, { recursive: true });
const server = spawn(program, ['0'], { stdio: ['pipe', 'pipe', 'inherit'] });
const driver = spawn('safaridriver', ['-p', '4444'], { stdio: 'inherit' });
try {
  const lines = createInterface({ input: server.stdout })[Symbol.asyncIterator]();
  const link = (await lines.next()).value;
  await wait(2000);
  const wanted = {
    browserName: 'Safari', platformName: 'iOS', 'safari:useSimulator': true, 'safari:deviceType': 'iPhone',
  };
  // Safari can be slow when it opens for the first time.
  let started;
  for (let left = 5; !started; left -= 1) {
    started = await call('POST', '/session', { capabilities: { alwaysMatch: wanted } }).catch((error) => {
      console.log(error.message);
      spawnSync('xcrun', ['simctl', 'io', 'booted', 'screenshot', `${folder}/start-${left}.png`]);
      if (left === 1) throw error;
    });
  }
  session = started.sessionId;
  console.log(`iOS ${started.capabilities['safari:platformVersion'] ?? started.capabilities.browserVersion}`);
  await call('POST', `/session/${session}/url`, { url: link });
  await until('the page opens', 'return document.body.innerText.trim().length > 20');
  await look('open');
  await run(`const pair = [...document.querySelectorAll('button')].find((one) => /pair|continue/i.test(one.innerText));
    if (pair) pair.click();`);
  await until('the views come', "return document.querySelectorAll('.views button, nav button').length > 3");
  await look('first');
  const views = await run("return document.querySelectorAll('.views button, nav button').length");
  for (let index = 0; index < views; index += 1) {
    const name = await run(`const one = document.querySelectorAll('.views button, nav button')[arguments[0]];
      if (!one) return null;
      const name = (one.getAttribute('aria-label') || one.innerText || 'view').trim();
      one.click();
      return name;`, index);
    if (name) await look(name.toLowerCase().replace(/[^a-z]+/g, '-').slice(0, 24));
  }
  console.log(`${views} views, ${number} pictures`);
} catch (error) {
  faults.push(error.message);
} finally {
  if (session) await call('DELETE', `/session/${session}`).catch(() => {});
  driver.kill();
  server.kill();
}
for (const fault of faults) console.error(`FAULT ${fault}`);
process.exit(faults.length > 0 ? 1 : 0);
