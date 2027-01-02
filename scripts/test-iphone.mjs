// Uses murmur's page in Safari on the iPhone simulator of a Mac, as a Human would:
// opens the address, signs in and visits every view. Takes a picture of each step.
// Needs Xcode and `safaridriver --enable`.
//
//   node scripts/test-iphone.mjs PROGRAM FOLDER
//
// PROGRAM is the built example `preview` of murmur-web, FOLDER is for the pictures.
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { createServer, request as httpRequest } from 'node:http';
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

// Writes and sends a message, and looks if the daemon got it. The driver of the
// simulator cannot type, not even in an empty page, so Safari puts the text in itself.
async function message(server, lines) {
  const text = 'Hello from an iPhone';
  await run('openConversation("nightly@build-box")');
  await until('the field for a message is there', 'return !!document.getElementById("composer")');
  await run('document.getElementById("composer").focus()');
  await wait(700);
  await run('document.execCommand("insertText", false, arguments[0])', text);
  await until('the text is in the field', 'return document.getElementById("composer").value === arguments[0]', text);
  await look('message-written');
  await run('[...document.querySelectorAll(".composer button")].find((one) => one.innerText.trim() === "Send").click()');
  await until('the field is empty after sending', 'return document.getElementById("composer").value === ""');
  await look('message-sent');
  server.stdin.write('asked\n');
  const asked = (await lines.next()).value;
  if (!asked.includes(text)) faults.push('the message did not reach the daemon');
}

// The sheet with the address says whether the phone of the Human is in the tailnet, and the
// line follows the phone without a reload.
async function phones(server) {
  server.stdin.write('phone-away\n');
  await run('withScript(sheets, ({ openOnPhone }) => openOnPhone())');
  await until('the sheet says that the phone is away',
    'return /pocket is not connected to your tailnet/.test(document.body.innerText) && /VPN On Demand/.test(document.body.innerText)');
  await look('phone-away');
  server.stdin.write('phone-here\n');
  await until('the line follows the phone', 'return /pocket is connected to your tailnet/.test(document.body.innerText)');
  await look('phone-here');
}

// What a Human sees when the page cannot start. `port` passes everything on to the
// page, except its script.
function without(script, link) {
  const page = new URL(link);
  return createServer((request, response) => {
    if (request.url.startsWith('/page.js')) {
      // `null` is a server that never answers.
      if (script !== null) response.writeHead(200, { 'content-type': 'text/javascript' }).end(script);
      return;
    }
    const headers = { ...request.headers, host: page.host };
    const ask = httpRequest({ host: page.hostname, port: page.port, path: request.url, method: request.method, headers }, (answer) => {
      // Safari must not keep a part of the real page for the broken one.
      response.writeHead(answer.statusCode, { ...answer.headers, 'cache-control': 'no-store' });
      answer.pipe(response);
    });
    request.pipe(ask);
  });
}

async function blank(link) {
  const said = 'return document.getElementById("main").innerText';
  const listening = (server) => new Promise((done) => { server.listen(0, '127.0.0.1', () => done(server)); });
  const broken = await listening(without('const broken = ?.?;', link));
  await call('POST', `/session/${session}/url`, { url: `http://127.0.0.1:${broken.address().port}/` });
  await until('a fault in the script is told', `return /murmur did not start in this browser/.test(${said.slice(7)})`);
  await look('script-fault');
  broken.close();

  const silent = await listening(without(null, link));
  await call('POST', `/session/${session}/timeouts`, { pageLoad: 3000 });
  await call('POST', `/session/${session}/url`, { url: `http://127.0.0.1:${silent.address().port}/` }).catch(() => {});
  await until('the first bytes say that it loads', `return /murmur is loading/.test(${said.slice(7)})`);
  await picture('script-silent');
  await until('after a while it says what to do',
    'return getComputedStyle(document.getElementById("late")).visibility === "visible"');
  await look('script-silent-late');
  silent.closeAllConnections();
  silent.close();
}

mkdirSync(folder, { recursive: true });
const server = spawn(program, ['0'], { stdio: ['pipe', 'pipe', 'inherit'] });
const driver = spawn('safaridriver', ['-p', '4444'], { stdio: 'inherit' });
try {
  const lines = createInterface({ input: server.stdout })[Symbol.asyncIterator]();
  // The address and the password.
  const [, link, password] = /^(\S+) (.+)$/.exec((await lines.next()).value);
  await wait(2000);
  const wanted = {
    browserName: 'Safari', platformName: 'iOS', 'safari:useSimulator': true, 'safari:deviceType': 'iPhone',
  };
  // Safari can be slow when it opens for the first time.
  let started;
  for (let left = 5; !started; left -= 1) {
    started = await call('POST', '/session', { capabilities: { alwaysMatch: wanted } }).catch(async (error) => {
      console.log(error.message);
      spawnSync('xcrun', ['simctl', 'io', 'booted', 'screenshot', `${folder}/start-${left}.png`]);
      if (left === 1) throw error;
      // The driver sometimes cannot open Safari by itself.
      spawnSync('xcrun', ['simctl', 'launch', 'booted', 'com.apple.mobilesafari'], { timeout: 60000 });
      await wait(10000);
    });
  }
  session = started.sessionId;
  console.log(`iOS ${started.capabilities['safari:platformVersion'] ?? started.capabilities.browserVersion}`);
  await call('POST', `/session/${session}/url`, { url: link });
  await until('the page opens', 'return document.body.innerText.trim().length > 20');
  await look('open');
  await until('the sign-in is there', "return Boolean(document.getElementById('murmur-password'))");
  await run(`const field = document.getElementById('murmur-password');
    field.value = ${JSON.stringify(password)};
    field.dispatchEvent(new Event('input', { bubbles: true }));
    [...document.querySelectorAll('button')].find((one) => one.innerText.trim() === 'Sign in').click();`);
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
  await message(server, lines);
  await phones(server);
  await blank(link);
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
